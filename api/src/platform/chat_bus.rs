//! 聊天实时总线（specs/014-team-chat）：事件分发、在线状态与发送限流。
//!
//! 配置 `YUANCE_VALKEY_URL` 时使用 Valkey：
//! - 发布订阅频道 `yuance:rt`，本进程订阅后转发到进程内广播（为将来多实例保留同一路径）；
//! - 在线状态 `yuance:presence:{user_id}`（心跳 TTL）；
//! - 发送限流 `yuance:rl:chat:{user_id}:{conversation_id}:{秒}`。
//!
//! 未配置或 Valkey 不可用时自动降级为进程内实现，聊天仍可收发；状态在就绪检查中可见。
//! Valkey 只保存可丢失的临时数据，持久数据全部在 SQLite。

use std::{
    collections::{BTreeSet, HashMap},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures::StreamExt;
use redis::{AsyncCommands, aio::ConnectionManager};
use serde::{Deserialize, Serialize};

use crate::platform::{
    error::{AppError, AppResult},
    realtime,
};

const CHANNEL: &str = "yuance:rt";
/// 在线状态有效期：SSE 每 20 秒心跳续期，断开后最迟约 1 分钟显示离线。
const PRESENCE_TTL: Duration = Duration::from_secs(60);
/// 每人每会话每秒最多发送条数。
pub const SEND_RATE_PER_SECOND: u64 = 5;
const VALKEY_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Serialize, Deserialize)]
struct WireEvent {
    user_ids: Vec<i64>,
    payload: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValkeyStatus {
    /// 未配置，使用进程内实现。
    Disabled,
    Connected,
    /// 已配置但当前不可用，已降级为进程内实现。
    Unavailable,
}

impl ValkeyStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Connected => "connected",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Default)]
struct LocalState {
    presence: HashMap<i64, Instant>,
    rate: HashMap<(i64, i64), (u64, u64)>,
}

/// 聊天总线；克隆开销小，可放入 `AppState`。
#[derive(Clone)]
pub struct ChatBus {
    valkey: Option<ConnectionManager>,
    configured: bool,
    /// Valkey 订阅是否正常（由订阅任务维护）；为假时发布走本地。
    subscriber_healthy: Arc<AtomicBool>,
    local: Arc<Mutex<LocalState>>,
}

impl std::fmt::Debug for ChatBus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ChatBus")
            .field("configured", &self.configured)
            .finish()
    }
}

impl Default for ChatBus {
    fn default() -> Self {
        Self::local()
    }
}

/// 读取并校验 `YUANCE_VALKEY_URL`（为空表示不使用 Valkey）。
pub fn valkey_url_from_env() -> AppResult<Option<String>> {
    let value = std::env::var("YUANCE_VALKEY_URL").unwrap_or_default();
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if !(value.starts_with("redis://") || value.starts_with("rediss://")) {
        return Err(AppError::Config(
            "YUANCE_VALKEY_URL 必须以 redis:// 或 rediss:// 开头".to_string(),
        ));
    }
    Ok(Some(value.to_string()))
}

fn now_epoch_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

impl ChatBus {
    /// 纯进程内实现（测试与未配置 Valkey 时）。
    pub fn local() -> Self {
        Self {
            valkey: None,
            configured: false,
            subscriber_healthy: Arc::new(AtomicBool::new(false)),
            local: Arc::new(Mutex::new(LocalState::default())),
        }
    }

    /// 连接 Valkey 并启动订阅任务；连接失败时记录告警并降级（不阻止服务启动）。
    pub async fn connect(url: Option<String>) -> Self {
        let Some(url) = url else {
            return Self::local();
        };
        let mut bus = Self::local();
        bus.configured = true;
        let client = match redis::Client::open(url.as_str()) {
            Ok(client) => client,
            Err(error) => {
                tracing::warn!(%error, "invalid Valkey url, chat bus falls back to in-process");
                return bus;
            }
        };
        let config = redis::aio::ConnectionManagerConfig::new()
            .set_connection_timeout(Some(Duration::from_secs(2)))
            .set_response_timeout(Some(VALKEY_TIMEOUT));
        match tokio::time::timeout(
            Duration::from_secs(3),
            ConnectionManager::new_with_config(client.clone(), config),
        )
        .await
        {
            Ok(Ok(manager)) => bus.valkey = Some(manager),
            Ok(Err(error)) => {
                tracing::warn!(%error, "Valkey unavailable at startup, chat bus falls back to in-process");
            }
            Err(_) => {
                tracing::warn!(
                    "Valkey connection timed out at startup, chat bus falls back to in-process"
                );
            }
        }
        spawn_subscriber(client, bus.subscriber_healthy.clone());
        if bus.valkey.is_some() {
            // 订阅在后台任务中建立；启动阶段短暂等待，使启动日志与 readyz 反映真实状态。
            for _ in 0..20 {
                if bus.subscriber_healthy.load(Ordering::Relaxed) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        bus
    }

    pub fn status(&self) -> ValkeyStatus {
        if !self.configured {
            ValkeyStatus::Disabled
        } else if self.valkey.is_some() && self.subscriber_healthy.load(Ordering::Relaxed) {
            ValkeyStatus::Connected
        } else {
            ValkeyStatus::Unavailable
        }
    }

    /// 向一组用户发布聊天事件。Valkey 订阅正常时经 Valkey 发布，否则直接投递到本进程。
    pub async fn publish(&self, user_ids: Vec<i64>, payload: serde_json::Value) {
        let user_ids: Vec<i64> = user_ids
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if user_ids.is_empty() {
            return;
        }
        let payload = payload.to_string();
        if let Some(manager) = self.valkey.clone()
            && self.subscriber_healthy.load(Ordering::Relaxed)
        {
            let wire = serde_json::to_string(&WireEvent {
                user_ids: user_ids.clone(),
                payload: payload.clone(),
            })
            .unwrap_or_default();
            let mut manager = manager;
            let published: Result<Result<i64, _>, _> =
                tokio::time::timeout(VALKEY_TIMEOUT, manager.publish(CHANNEL, wire)).await;
            if matches!(published, Ok(Ok(receivers)) if receivers > 0) {
                return;
            }
            tracing::warn!(
                "Valkey publish failed or had no subscriber, delivering chat event locally"
            );
        }
        realtime::deliver_chat_local(user_ids, payload);
    }

    /// 在线心跳（SSE 连接建立时与每次心跳调用）。
    pub async fn touch_presence(&self, user_id: i64) {
        if let Ok(mut local) = self.local.lock() {
            local.presence.insert(user_id, Instant::now());
        }
        if let Some(mut manager) = self.valkey.clone() {
            let key = format!("yuance:presence:{user_id}");
            let _: Result<Result<(), _>, _> = tokio::time::timeout(
                VALKEY_TIMEOUT,
                manager.set_ex(key, 1, PRESENCE_TTL.as_secs()),
            )
            .await;
        }
    }

    /// 查询一组用户中在线的用户。Valkey 可用时以 Valkey 为准，否则用进程内记录。
    pub async fn online_users(&self, user_ids: &[i64]) -> BTreeSet<i64> {
        if user_ids.is_empty() {
            return BTreeSet::new();
        }
        if let Some(mut manager) = self.valkey.clone() {
            let keys: Vec<String> = user_ids
                .iter()
                .map(|user_id| format!("yuance:presence:{user_id}"))
                .collect();
            if let Ok(Ok(values)) =
                tokio::time::timeout(VALKEY_TIMEOUT, manager.mget::<_, Vec<Option<i64>>>(keys))
                    .await
            {
                return user_ids
                    .iter()
                    .zip(values)
                    .filter_map(|(user_id, value)| value.map(|_| *user_id))
                    .collect();
            }
        }
        let Ok(local) = self.local.lock() else {
            return BTreeSet::new();
        };
        user_ids
            .iter()
            .filter(|user_id| {
                local
                    .presence
                    .get(user_id)
                    .is_some_and(|seen| seen.elapsed() < PRESENCE_TTL)
            })
            .copied()
            .collect()
    }

    /// 发送限流：每人每会话每秒最多 `SEND_RATE_PER_SECOND` 条；超限返回 429。
    pub async fn check_send_rate(&self, user_id: i64, conversation_id: i64) -> AppResult<()> {
        let second = now_epoch_seconds();
        if let Some(mut manager) = self.valkey.clone() {
            let key = format!("yuance:rl:chat:{user_id}:{conversation_id}:{second}");
            let counted: Result<Result<u64, _>, _> = tokio::time::timeout(VALKEY_TIMEOUT, async {
                let count: u64 = manager.incr(&key, 1).await?;
                if count == 1 {
                    let _: () = manager.expire(&key, 2).await?;
                }
                Ok::<u64, redis::RedisError>(count)
            })
            .await;
            if let Ok(Ok(count)) = counted {
                return rate_result(count);
            }
        }
        let count = {
            let Ok(mut local) = self.local.lock() else {
                return Ok(());
            };
            if local.rate.len() > 10_000 {
                local.rate.retain(|_, (slot, _)| *slot + 1 >= second);
            }
            let entry = local
                .rate
                .entry((user_id, conversation_id))
                .or_insert((second, 0));
            if entry.0 != second {
                *entry = (second, 0);
            }
            entry.1 += 1;
            entry.1
        };
        rate_result(count)
    }
}

fn rate_result(count: u64) -> AppResult<()> {
    if count > SEND_RATE_PER_SECOND {
        return Err(AppError::TooManyRequests(
            "发送太频繁，请稍后再试".to_string(),
        ));
    }
    Ok(())
}

/// 订阅 `yuance:rt` 并转发到本进程；断开后指数退避重连，期间发布走本地。
fn spawn_subscriber(client: redis::Client, healthy: Arc<AtomicBool>) {
    tokio::spawn(async move {
        let mut backoff = Duration::from_millis(500);
        loop {
            match client.get_async_pubsub().await {
                Ok(mut pubsub) => match pubsub.subscribe(CHANNEL).await {
                    Ok(()) => {
                        healthy.store(true, Ordering::Relaxed);
                        backoff = Duration::from_millis(500);
                        let mut stream = pubsub.on_message();
                        loop {
                            tokio::select! {
                                _ = realtime::wait_for_shutdown() => {
                                    healthy.store(false, Ordering::Relaxed);
                                    return;
                                }
                                message = stream.next() => {
                                    let Some(message) = message else { break };
                                    let Ok(raw) = message.get_payload::<String>() else { continue };
                                    if let Ok(event) = serde_json::from_str::<WireEvent>(&raw) {
                                        realtime::deliver_chat_local(event.user_ids, event.payload);
                                    }
                                }
                            }
                        }
                        tracing::warn!("Valkey subscription ended, reconnecting");
                    }
                    Err(error) => tracing::warn!(%error, "Valkey subscribe failed"),
                },
                Err(error) => tracing::warn!(%error, "Valkey pubsub connection failed"),
            }
            healthy.store(false, Ordering::Relaxed);
            tokio::select! {
                _ = realtime::wait_for_shutdown() => return,
                _ = tokio::time::sleep(backoff) => {}
            }
            backoff = (backoff * 2).min(Duration::from_secs(15));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn local_bus_rate_limits_and_tracks_presence() {
        let bus = ChatBus::local();
        assert_eq!(bus.status(), ValkeyStatus::Disabled);
        let mut limited = 0;
        for _ in 0..(SEND_RATE_PER_SECOND + 3) {
            if bus.check_send_rate(1, 9).await.is_err() {
                limited += 1;
            }
        }
        // 同一秒内超过上限的被拒绝（跨秒边界时可能少拒绝）。
        assert!(limited >= 1, "expected rate limiting");
        assert!(
            bus.check_send_rate(2, 9).await.is_ok(),
            "other users unaffected"
        );

        assert!(bus.online_users(&[7]).await.is_empty());
        bus.touch_presence(7).await;
        assert_eq!(bus.online_users(&[7, 8]).await, BTreeSet::from([7]));
    }

    #[tokio::test]
    async fn local_bus_delivers_events_to_subscribers() {
        let bus = ChatBus::local();
        let mut receiver = realtime::subscribe_chat_realtime();
        bus.publish(vec![3, 3, 4], serde_json::json!({"type": "message"}))
            .await;
        let event = receiver.recv().await.expect("event");
        assert_eq!(event.user_ids, vec![3, 4]);
        assert!(event.payload.contains("message"));
    }

    #[test]
    fn rate_limit_boundary() {
        assert!(rate_result(SEND_RATE_PER_SECOND).is_ok());
        assert!(rate_result(SEND_RATE_PER_SECOND + 1).is_err());
    }
}
