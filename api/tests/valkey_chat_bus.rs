//! Valkey 聊天总线适配器测试：仅在设置 `YUANCE_TEST_VALKEY_URL` 时运行（`make dev-valkey` 启动本机实例）。

use std::time::Duration;

use yuance_api::platform::{
    chat_bus::{ChatBus, SEND_RATE_PER_SECOND, ValkeyStatus},
    realtime,
};

fn valkey_url() -> Option<String> {
    std::env::var("YUANCE_TEST_VALKEY_URL")
        .ok()
        .filter(|url| !url.trim().is_empty())
}

#[tokio::test]
async fn valkey_bus_publishes_tracks_presence_and_limits() {
    let Some(url) = valkey_url() else {
        eprintln!("YUANCE_TEST_VALKEY_URL 未设置，跳过 Valkey 适配器测试");
        return;
    };
    let bus = ChatBus::connect(Some(url.clone())).await;
    for _ in 0..30 {
        if bus.status() == ValkeyStatus::Connected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(bus.status(), ValkeyStatus::Connected);

    let mut receiver = realtime::subscribe_chat_realtime();
    bus.publish(
        vec![101, 102],
        serde_json::json!({"type": "message", "seq": 1}),
    )
    .await;
    let event = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("event via Valkey")
        .expect("event");
    assert_eq!(event.user_ids, vec![101, 102]);

    let user_id = 900_000 + i64::from(std::process::id() % 1000);
    assert!(!bus.online_users(&[user_id]).await.contains(&user_id));
    bus.touch_presence(user_id).await;
    assert!(bus.online_users(&[user_id]).await.contains(&user_id));

    let mut limited = 0;
    for _ in 0..(SEND_RATE_PER_SECOND + 3) {
        if bus.check_send_rate(user_id, 1).await.is_err() {
            limited += 1;
        }
    }
    assert!(limited >= 1, "Valkey rate limit should trigger");
    // 限流计数必须真的落在 Valkey（而非静默退回进程内计数），且带不超过 2 秒的过期时间。
    let mut connection = redis::Client::open(url)
        .unwrap()
        .get_multiplexed_async_connection()
        .await
        .unwrap();
    let keys: Vec<String> = redis::cmd("KEYS")
        .arg(format!("yuance:rl:chat:{user_id}:1:*"))
        .query_async(&mut connection)
        .await
        .unwrap();
    assert!(!keys.is_empty(), "rate limit key should exist in Valkey");
    let mut total = 0;
    for key in &keys {
        let count: u64 = redis::cmd("GET")
            .arg(key)
            .query_async(&mut connection)
            .await
            .unwrap();
        let ttl: i64 = redis::cmd("TTL")
            .arg(key)
            .query_async(&mut connection)
            .await
            .unwrap();
        assert!((1..=2).contains(&ttl), "ttl={ttl}");
        total += count;
    }
    assert_eq!(total, SEND_RATE_PER_SECOND + 3);
}

#[tokio::test]
async fn unreachable_valkey_degrades_to_in_process() {
    let bus = ChatBus::connect(Some("redis://127.0.0.1:1/0".to_string())).await;
    assert_eq!(bus.status(), ValkeyStatus::Unavailable);
    let mut receiver = realtime::subscribe_chat_realtime();
    bus.publish(vec![55], serde_json::json!({"type": "message"}))
        .await;
    let event = tokio::time::timeout(Duration::from_secs(2), receiver.recv())
        .await
        .expect("local fallback event")
        .expect("event");
    assert_eq!(event.user_ids, vec![55]);
    assert!(bus.check_send_rate(55, 1).await.is_ok());
}

#[tokio::test]
async fn malformed_valkey_url_degrades_instead_of_failing() {
    let bus = ChatBus::connect(Some("yuance-valkey:6379".to_string())).await;
    assert_eq!(bus.status(), ValkeyStatus::Unavailable);
    assert!(bus.check_send_rate(77, 1).await.is_ok());
}
