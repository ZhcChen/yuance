//! 团队聊天领域（specs/014-team-chat）：私聊与群聊会话、成员、消息、已读与群管理。
//!
//! - 私聊两人唯一：`direct_key = 小ID:大ID`，数据库唯一索引保证并发下不重复。
//! - 消息序号在 `BEGIN IMMEDIATE` 事务内由 `chat_conversations.last_seq` 自增分配，会话内严格递增无空洞。
//! - 同一发送者在同一会话内重复提交相同 `client_msg_id` 只产生一条消息。
//! - 成员只能看到 `seq > visible_from_seq` 的消息；重新入群从入群时刻开始可见。

use std::collections::BTreeSet;

use serde::Serialize;
use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::platform::error::{AppError, AppResult};

pub const KIND_DIRECT: &str = "direct";
pub const KIND_GROUP: &str = "group";
pub const ROLE_OWNER: &str = "owner";
pub const ROLE_MEMBER: &str = "member";
pub const ATTACHMENT_TARGET_TYPE: &str = "chat";

/// 群成员上限（含群主）。
pub const GROUP_MEMBER_LIMIT: usize = 200;
/// 文本消息最大字符数。
pub const MESSAGE_BODY_MAX_CHARS: usize = 5000;
/// 群名最大字符数。
pub const GROUP_NAME_MAX_CHARS: usize = 60;
/// 撤回时限（秒）。
pub const RECALL_WINDOW_SECONDS: i64 = 120;
/// 单次读取消息上限。
pub const MESSAGE_PAGE_LIMIT: i64 = 100;
/// 客户端消息 ID 最大长度。
const CLIENT_MSG_ID_MAX_LEN: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChatUserRef {
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMember {
    pub user: ChatUserRef,
    pub role: String,
    pub last_read_seq: i64,
    pub visible_from_seq: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: i64,
    pub conversation_id: i64,
    pub seq: i64,
    pub sender: Option<ChatUserRef>,
    pub kind: String,
    /// 撤回后为空。
    pub body: String,
    pub mentions: Vec<i64>,
    /// 撤回后为空。
    pub attachment_id: Option<i64>,
    pub recalled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatConversationSummary {
    pub id: i64,
    pub kind: String,
    /// 群聊为群名；私聊为对方显示名。
    pub title: String,
    pub owner_user_id: Option<i64>,
    pub status: String,
    pub last_seq: i64,
    pub last_message_at: String,
    pub last_read_seq: i64,
    pub unread_count: i64,
    pub mentioned: bool,
    pub member_count: i64,
    pub peer: Option<ChatUserRef>,
    /// 私聊对方的已读序号，用于显示“对方已读”。
    pub peer_last_read_seq: Option<i64>,
    pub last_message: Option<ChatMessage>,
}

#[derive(Debug, Clone)]
pub struct SendMessageInput {
    pub client_msg_id: String,
    pub kind: String,
    pub body: String,
    pub mention_usernames: Vec<String>,
    pub attachment_id: Option<i64>,
}

/// 写操作的结果：变更涉及的成员（用于实时推送）。
#[derive(Debug, Clone, Default)]
pub struct ChatChange {
    pub conversation_id: i64,
    pub notify_user_ids: Vec<i64>,
}

// ---------- 通讯录 ----------

/// 通讯录：全部启用用户，按显示名排序；`q` 匹配用户名或显示名。
pub async fn list_contacts(pool: &SqlitePool, q: &str) -> AppResult<Vec<ChatUserRef>> {
    let keyword = q.trim();
    // 转义 LIKE 通配符（用户名常含下划线），按字面匹配。
    let escaped = keyword
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    let like = format!("%{escaped}%");
    let rows = sqlx::query_as::<_, (i64, String, String)>(
        r#"
        SELECT id, username, display_name
        FROM users
        WHERE status = 'active'
          AND (?1 = '' OR username LIKE ?2 ESCAPE '!' OR display_name LIKE ?2 ESCAPE '!')
        ORDER BY display_name COLLATE NOCASE, username
        LIMIT 500
        "#,
    )
    .bind(keyword)
    .bind(like)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, username, display_name)| ChatUserRef {
            user_id,
            display_name: display_or_username(display_name, &username),
            username,
            active: true,
        })
        .collect())
}

fn display_or_username(display_name: String, username: &str) -> String {
    if display_name.trim().is_empty() {
        username.to_string()
    } else {
        display_name
    }
}

async fn active_user_by_username(
    tx: &mut Transaction<'_, Sqlite>,
    username: &str,
) -> AppResult<ChatUserRef> {
    let username = username.trim();
    let row = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT id, username, display_name FROM users WHERE username = ?1 AND status = 'active'",
    )
    .bind(username)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::BadRequest(format!("用户 {username} 不存在或已停用")))?;
    Ok(ChatUserRef {
        user_id: row.0,
        display_name: display_or_username(row.2, &row.1),
        username: row.1,
        active: true,
    })
}

async fn user_ref(tx: &mut Transaction<'_, Sqlite>, user_id: i64) -> AppResult<ChatUserRef> {
    let row = sqlx::query_as::<_, (i64, String, String, String)>(
        "SELECT id, username, display_name, status FROM users WHERE id = ?1",
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("用户不存在".to_string()))?;
    Ok(ChatUserRef {
        user_id: row.0,
        display_name: display_or_username(row.2, &row.1),
        username: row.1,
        active: row.3 == "active",
    })
}

// ---------- 会话与成员 ----------

struct ConversationRow {
    kind: String,
    name: String,
    owner_user_id: Option<i64>,
    status: String,
    last_seq: i64,
}

async fn conversation_row(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
) -> AppResult<ConversationRow> {
    let row = sqlx::query_as::<_, (String, String, Option<i64>, String, i64)>(
        "SELECT kind, name, owner_user_id, status, last_seq FROM chat_conversations WHERE id = ?1",
    )
    .bind(conversation_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::NotFound("会话不存在".to_string()))?;
    Ok(ConversationRow {
        kind: row.0,
        name: row.1,
        owner_user_id: row.2,
        status: row.3,
        last_seq: row.4,
    })
}

/// 当前成员（未离开）的已读与可见位置；非成员返回 403。
async fn require_active_member(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    user_id: i64,
) -> AppResult<(String, i64, i64)> {
    sqlx::query_as::<_, (String, i64, i64)>(
        r#"
        SELECT role, visible_from_seq, last_read_seq
        FROM chat_members
        WHERE conversation_id = ?1 AND user_id = ?2 AND left_at IS NULL
        "#,
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(|| AppError::Forbidden("你不在该会话中".to_string()))
}

async fn active_member_ids(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT user_id FROM chat_members WHERE conversation_id = ?1 AND left_at IS NULL ORDER BY user_id",
    )
    .bind(conversation_id)
    .fetch_all(&mut **tx)
    .await?)
}

/// 会话的当前成员 ID（用于推送）；不校验调用者。
pub async fn member_user_ids(pool: &SqlitePool, conversation_id: i64) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT user_id FROM chat_members WHERE conversation_id = ?1 AND left_at IS NULL ORDER BY user_id",
    )
    .bind(conversation_id)
    .fetch_all(pool)
    .await?)
}

/// 取得或创建与 `peer_username` 的私聊（两人唯一）。
pub async fn get_or_create_direct(
    pool: &SqlitePool,
    actor_user_id: i64,
    peer_username: &str,
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let peer = active_user_by_username(&mut tx, peer_username).await?;
    if peer.user_id == actor_user_id {
        return Err(AppError::BadRequest("不能和自己私聊".to_string()));
    }
    let (low, high) = if actor_user_id < peer.user_id {
        (actor_user_id, peer.user_id)
    } else {
        (peer.user_id, actor_user_id)
    };
    let direct_key = format!("{low}:{high}");
    sqlx::query(
        r#"
        INSERT INTO chat_conversations (kind, direct_key, created_by_user_id)
        VALUES ('direct', ?1, ?2)
        ON CONFLICT (direct_key) WHERE direct_key IS NOT NULL DO NOTHING
        "#,
    )
    .bind(&direct_key)
    .bind(actor_user_id)
    .execute(&mut *tx)
    .await?;
    let conversation_id =
        sqlx::query_scalar::<_, i64>("SELECT id FROM chat_conversations WHERE direct_key = ?1")
            .bind(&direct_key)
            .fetch_one(&mut *tx)
            .await?;
    for user_id in [low, high] {
        sqlx::query(
            r#"
            INSERT INTO chat_members (conversation_id, user_id, role)
            VALUES (?1, ?2, 'member')
            ON CONFLICT (conversation_id, user_id) DO NOTHING
            "#,
        )
        .bind(conversation_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids: vec![low, high],
    })
}

fn validate_group_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.chars().count() > GROUP_NAME_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "群名不能超过 {GROUP_NAME_MAX_CHARS} 个字"
        )));
    }
    Ok(name.to_string())
}

/// 建群：创建者为群主；至少还要有 1 名其他成员。
pub async fn create_group(
    pool: &SqlitePool,
    actor_user_id: i64,
    name: &str,
    usernames: &[String],
) -> AppResult<ChatChange> {
    let name = validate_group_name(name)?;
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let actor = user_ref(&mut tx, actor_user_id).await?;
    let mut members = Vec::new();
    let mut seen = BTreeSet::from([actor_user_id]);
    for username in usernames {
        if username.trim().is_empty() {
            continue;
        }
        let user = active_user_by_username(&mut tx, username).await?;
        if seen.insert(user.user_id) {
            members.push(user);
        }
    }
    if members.is_empty() {
        return Err(AppError::BadRequest("请至少选择一位群成员".to_string()));
    }
    if members.len() + 1 > GROUP_MEMBER_LIMIT {
        return Err(AppError::BadRequest(format!(
            "群成员不能超过 {GROUP_MEMBER_LIMIT} 人"
        )));
    }
    let display_name = if name.is_empty() {
        let mut names: Vec<String> = std::iter::once(actor.display_name.clone())
            .chain(members.iter().map(|user| user.display_name.clone()))
            .take(4)
            .collect();
        if members.len() + 1 > 4 {
            names.push("…".to_string());
        }
        names.join("、")
    } else {
        name
    };
    let conversation_id = sqlx::query_scalar::<_, i64>(
        r#"
        INSERT INTO chat_conversations (kind, name, owner_user_id, created_by_user_id)
        VALUES ('group', ?1, ?2, ?2)
        RETURNING id
        "#,
    )
    .bind(&display_name)
    .bind(actor_user_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO chat_members (conversation_id, user_id, role) VALUES (?1, ?2, 'owner')",
    )
    .bind(conversation_id)
    .bind(actor_user_id)
    .execute(&mut *tx)
    .await?;
    for user in &members {
        sqlx::query(
            "INSERT INTO chat_members (conversation_id, user_id, role) VALUES (?1, ?2, 'member')",
        )
        .bind(conversation_id)
        .bind(user.user_id)
        .execute(&mut *tx)
        .await?;
    }
    let names: Vec<&str> = members
        .iter()
        .map(|user| user.display_name.as_str())
        .collect();
    insert_system_message(
        &mut tx,
        conversation_id,
        &format!(
            "{} 创建了群聊，并邀请了 {}",
            actor.display_name,
            names.join("、")
        ),
    )
    .await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

async fn require_group_owner(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    actor_user_id: i64,
) -> AppResult<ConversationRow> {
    let conversation = require_active_group(tx, conversation_id).await?;
    require_active_member(tx, conversation_id, actor_user_id).await?;
    if conversation.owner_user_id != Some(actor_user_id) {
        return Err(AppError::Forbidden("只有群主可以执行该操作".to_string()));
    }
    Ok(conversation)
}

async fn require_active_group(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
) -> AppResult<ConversationRow> {
    let conversation = conversation_row(tx, conversation_id).await?;
    if conversation.kind != KIND_GROUP {
        return Err(AppError::BadRequest("私聊不支持该操作".to_string()));
    }
    if conversation.status != "active" {
        return Err(AppError::Conflict("群聊已解散".to_string()));
    }
    Ok(conversation)
}

/// 改群名（群主）。
pub async fn rename_group(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    name: &str,
) -> AppResult<ChatChange> {
    let name = validate_group_name(name)?;
    if name.is_empty() {
        return Err(AppError::BadRequest("群名不能为空".to_string()));
    }
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let conversation = require_group_owner(&mut tx, conversation_id, actor_user_id).await?;
    if conversation.name == name {
        tx.commit().await?;
        return Ok(ChatChange {
            conversation_id,
            notify_user_ids: Vec::new(),
        });
    }
    sqlx::query(
        "UPDATE chat_conversations SET name = ?2, updated_at = datetime('now') WHERE id = ?1",
    )
    .bind(conversation_id)
    .bind(&name)
    .execute(&mut *tx)
    .await?;
    let actor = user_ref(&mut tx, actor_user_id).await?;
    insert_system_message(
        &mut tx,
        conversation_id,
        &format!("{} 将群名修改为「{name}」", actor.display_name),
    )
    .await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

/// 拉人（任何成员）。已在群内的忽略；重新入群从当前序号之后可见。
pub async fn add_group_members(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    usernames: &[String],
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let conversation = require_active_group(&mut tx, conversation_id).await?;
    require_active_member(&mut tx, conversation_id, actor_user_id).await?;
    let current: BTreeSet<i64> = active_member_ids(&mut tx, conversation_id)
        .await?
        .into_iter()
        .collect();
    let mut added = Vec::new();
    let mut seen = current.clone();
    for username in usernames {
        if username.trim().is_empty() {
            continue;
        }
        let user = active_user_by_username(&mut tx, username).await?;
        if seen.insert(user.user_id) {
            added.push(user);
        }
    }
    if added.is_empty() {
        tx.commit().await?;
        return Ok(ChatChange {
            conversation_id,
            notify_user_ids: Vec::new(),
        });
    }
    if current.len() + added.len() > GROUP_MEMBER_LIMIT {
        return Err(AppError::BadRequest(format!(
            "群成员不能超过 {GROUP_MEMBER_LIMIT} 人"
        )));
    }
    for user in &added {
        sqlx::query(
            r#"
            INSERT INTO chat_members (conversation_id, user_id, role, visible_from_seq, last_read_seq)
            VALUES (?1, ?2, 'member', ?3, ?3)
            ON CONFLICT (conversation_id, user_id) DO UPDATE SET
                role = 'member',
                left_at = NULL,
                visible_from_seq = excluded.visible_from_seq,
                last_read_seq = excluded.last_read_seq,
                last_mention_seq = 0,
                updated_at = datetime('now')
            "#,
        )
        .bind(conversation_id)
        .bind(user.user_id)
        .bind(conversation.last_seq)
        .execute(&mut *tx)
        .await?;
    }
    let actor = user_ref(&mut tx, actor_user_id).await?;
    let names: Vec<&str> = added
        .iter()
        .map(|user| user.display_name.as_str())
        .collect();
    insert_system_message(
        &mut tx,
        conversation_id,
        &format!(
            "{} 邀请了 {} 加入群聊",
            actor.display_name,
            names.join("、")
        ),
    )
    .await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

/// 移出成员（群主）或本人退群。群主退群须先转让；只剩群主一人时退群即解散。
pub async fn remove_group_member(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    username: &str,
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let conversation = require_active_group(&mut tx, conversation_id).await?;
    require_active_member(&mut tx, conversation_id, actor_user_id).await?;
    let target_id = sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE username = ?1")
        .bind(username.trim())
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("用户不存在".to_string()))?;
    let leaving_self = target_id == actor_user_id;
    if !leaving_self && conversation.owner_user_id != Some(actor_user_id) {
        return Err(AppError::Forbidden("只有群主可以移出成员".to_string()));
    }
    require_active_member(&mut tx, conversation_id, target_id)
        .await
        .map_err(|_| AppError::BadRequest("该用户不在群内".to_string()))?;
    let before = active_member_ids(&mut tx, conversation_id).await?;
    let actor = user_ref(&mut tx, actor_user_id).await?;
    if leaving_self && conversation.owner_user_id == Some(actor_user_id) {
        if before.len() > 1 {
            return Err(AppError::Conflict("群主退群前请先转让群主".to_string()));
        }
        dissolve_in_tx(&mut tx, conversation_id, &actor).await?;
        tx.commit().await?;
        return Ok(ChatChange {
            conversation_id,
            notify_user_ids: before,
        });
    }
    sqlx::query(
        "UPDATE chat_members SET left_at = datetime('now'), updated_at = datetime('now') WHERE conversation_id = ?1 AND user_id = ?2",
    )
    .bind(conversation_id)
    .bind(target_id)
    .execute(&mut *tx)
    .await?;
    let target = user_ref(&mut tx, target_id).await?;
    let text = if leaving_self {
        format!("{} 退出了群聊", actor.display_name)
    } else {
        format!(
            "{} 将 {} 移出了群聊",
            actor.display_name, target.display_name
        )
    };
    insert_system_message(&mut tx, conversation_id, &text).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids: before,
    })
}

/// 转让群主。
pub async fn transfer_group_owner(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    username: &str,
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    require_group_owner(&mut tx, conversation_id, actor_user_id).await?;
    let target = active_user_by_username(&mut tx, username).await?;
    if target.user_id == actor_user_id {
        return Err(AppError::BadRequest("你已经是群主".to_string()));
    }
    require_active_member(&mut tx, conversation_id, target.user_id)
        .await
        .map_err(|_| AppError::BadRequest("只能转让给群内成员".to_string()))?;
    sqlx::query("UPDATE chat_conversations SET owner_user_id = ?2, updated_at = datetime('now') WHERE id = ?1")
        .bind(conversation_id)
        .bind(target.user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE chat_members SET role = CASE WHEN user_id = ?2 THEN 'owner' ELSE 'member' END, updated_at = datetime('now') WHERE conversation_id = ?1 AND user_id IN (?2, ?3)")
        .bind(conversation_id)
        .bind(target.user_id)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await?;
    let actor = user_ref(&mut tx, actor_user_id).await?;
    insert_system_message(
        &mut tx,
        conversation_id,
        &format!(
            "{} 将群主转让给了 {}",
            actor.display_name, target.display_name
        ),
    )
    .await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

/// 解散群聊（群主）。成员保留只读历史。
pub async fn dissolve_group(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    require_group_owner(&mut tx, conversation_id, actor_user_id).await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    let actor = user_ref(&mut tx, actor_user_id).await?;
    dissolve_in_tx(&mut tx, conversation_id, &actor).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

async fn dissolve_in_tx(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    actor: &ChatUserRef,
) -> AppResult<()> {
    insert_system_message(
        tx,
        conversation_id,
        &format!("{} 解散了群聊", actor.display_name),
    )
    .await?;
    sqlx::query("UPDATE chat_conversations SET status = 'dissolved', updated_at = datetime('now') WHERE id = ?1")
        .bind(conversation_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

// ---------- 消息 ----------

async fn next_seq(tx: &mut Transaction<'_, Sqlite>, conversation_id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar::<_, i64>(
        r#"
        UPDATE chat_conversations
        SET last_seq = last_seq + 1,
            last_message_at = datetime('now'),
            updated_at = datetime('now')
        WHERE id = ?1
        RETURNING last_seq
        "#,
    )
    .bind(conversation_id)
    .fetch_one(&mut **tx)
    .await?)
}

async fn insert_system_message(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    body: &str,
) -> AppResult<i64> {
    let seq = next_seq(tx, conversation_id).await?;
    sqlx::query(
        "INSERT INTO chat_messages (conversation_id, seq, kind, body) VALUES (?1, ?2, 'system', ?3)",
    )
    .bind(conversation_id)
    .bind(seq)
    .bind(body)
    .execute(&mut **tx)
    .await?;
    Ok(seq)
}

fn validate_client_msg_id(value: &str) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() || value.len() > CLIENT_MSG_ID_MAX_LEN {
        return Err(AppError::BadRequest("客户端消息编号无效".to_string()));
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(AppError::BadRequest("客户端消息编号无效".to_string()));
    }
    Ok(value.to_string())
}

/// 发送消息；返回 `(消息, 是否新建)`。重复的 `client_msg_id` 返回已有消息。
pub async fn send_message(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    input: SendMessageInput,
) -> AppResult<(ChatMessage, bool, ChatChange)> {
    let client_msg_id = validate_client_msg_id(&input.client_msg_id)?;
    let kind = match input.kind.trim() {
        "text" => "text",
        "image" => "image",
        "file" => "file",
        _ => {
            return Err(AppError::BadRequest(
                "消息类型只能是 text / image / file".to_string(),
            ));
        }
    };
    let body = input.body.trim().to_string();
    if kind == "text" && body.is_empty() {
        return Err(AppError::BadRequest("消息内容不能为空".to_string()));
    }
    if body.chars().count() > MESSAGE_BODY_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "消息不能超过 {MESSAGE_BODY_MAX_CHARS} 字"
        )));
    }
    if kind != "text" && input.attachment_id.is_none() {
        return Err(AppError::BadRequest("图片和文件消息需要附件".to_string()));
    }
    if kind == "text" && input.attachment_id.is_some() {
        return Err(AppError::BadRequest("文本消息不能携带附件".to_string()));
    }

    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let conversation = conversation_row(&mut tx, conversation_id).await?;
    require_active_member(&mut tx, conversation_id, actor_user_id).await?;

    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM chat_messages WHERE conversation_id = ?1 AND sender_user_id = ?2 AND client_msg_id = ?3",
    )
    .bind(conversation_id)
    .bind(actor_user_id)
    .bind(&client_msg_id)
    .fetch_optional(&mut *tx)
    .await?
    {
        let message = message_by_id(&mut tx, existing_id).await?;
        tx.commit().await?;
        return Ok((
            message,
            false,
            ChatChange {
                conversation_id,
                notify_user_ids: Vec::new(),
            },
        ));
    }

    if conversation.status != "active" {
        return Err(AppError::Conflict("群聊已解散，不能发送消息".to_string()));
    }
    let members = active_member_ids(&mut tx, conversation_id).await?;
    if conversation.kind == KIND_DIRECT {
        let peer_inactive = sqlx::query_scalar::<_, i64>(
            r#"
            SELECT COUNT(*) FROM chat_members m JOIN users u ON u.id = m.user_id
            WHERE m.conversation_id = ?1 AND m.user_id <> ?2 AND u.status <> 'active'
            "#,
        )
        .bind(conversation_id)
        .bind(actor_user_id)
        .fetch_one(&mut *tx)
        .await?;
        if peer_inactive > 0 {
            return Err(AppError::Conflict(
                "对方账号已停用，不能发送消息".to_string(),
            ));
        }
    }

    if let Some(attachment_id) = input.attachment_id {
        let row = sqlx::query_as::<_, (String, i64, Option<i64>, String)>(
            r#"
            SELECT fa.target_type, fa.target_id, fa.created_by_user_id, fo.status
            FROM file_attachments fa
            JOIN file_objects fo ON fo.id = fa.file_object_id
            WHERE fa.id = ?1
            "#,
        )
        .bind(attachment_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("附件不存在".to_string()))?;
        if row.0 != ATTACHMENT_TARGET_TYPE
            || row.1 != conversation_id
            || row.2 != Some(actor_user_id)
        {
            return Err(AppError::Forbidden("附件不属于该会话".to_string()));
        }
        if row.3 != "uploaded" {
            return Err(AppError::BadRequest("附件尚未上传完成".to_string()));
        }
        let used = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM chat_messages WHERE attachment_id = ?1",
        )
        .bind(attachment_id)
        .fetch_one(&mut *tx)
        .await?;
        if used > 0 {
            return Err(AppError::Conflict("附件已发送".to_string()));
        }
    }

    // @ 提及只保留当前成员，去重，排除自己。
    let mut mentions = BTreeSet::new();
    for username in &input.mention_usernames {
        if let Some(user_id) =
            sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE username = ?1")
                .bind(username.trim())
                .fetch_optional(&mut *tx)
                .await?
            && user_id != actor_user_id
            && members.contains(&user_id)
        {
            mentions.insert(user_id);
        }
    }
    let mentions: Vec<i64> = mentions.into_iter().collect();
    let mentions_json = serde_json::to_string(&mentions)
        .map_err(|error| AppError::BadRequest(format!("提及成员无效：{error}")))?;

    let seq = next_seq(&mut tx, conversation_id).await?;
    let message_id = sqlx::query_scalar::<_, i64>(
        r#"
        INSERT INTO chat_messages (conversation_id, seq, sender_user_id, kind, body, mentions, attachment_id, client_msg_id)
        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
        RETURNING id
        "#,
    )
    .bind(conversation_id)
    .bind(seq)
    .bind(actor_user_id)
    .bind(kind)
    .bind(&body)
    .bind(&mentions_json)
    .bind(input.attachment_id)
    .bind(&client_msg_id)
    .fetch_one(&mut *tx)
    .await?;
    // 发送者读到自己发的消息。
    sqlx::query(
        "UPDATE chat_members SET last_read_seq = MAX(last_read_seq, ?3), updated_at = datetime('now') WHERE conversation_id = ?1 AND user_id = ?2",
    )
    .bind(conversation_id)
    .bind(actor_user_id)
    .bind(seq)
    .execute(&mut *tx)
    .await?;
    for user_id in &mentions {
        sqlx::query(
            "UPDATE chat_members SET last_mention_seq = ?3 WHERE conversation_id = ?1 AND user_id = ?2 AND left_at IS NULL",
        )
        .bind(conversation_id)
        .bind(user_id)
        .bind(seq)
        .execute(&mut *tx)
        .await?;
    }
    let message = message_by_id(&mut tx, message_id).await?;
    tx.commit().await?;
    Ok((
        message,
        true,
        ChatChange {
            conversation_id,
            notify_user_ids: members,
        },
    ))
}

type MessageRow = (
    i64,
    i64,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
    String,
    Option<i64>,
    Option<String>,
    String,
);

const MESSAGE_SELECT: &str = r#"
    SELECT m.id, m.conversation_id, m.seq, m.sender_user_id, u.username, u.display_name, u.status,
           m.kind, m.body, m.mentions, m.attachment_id, m.recalled_at, m.created_at
    FROM chat_messages m
    LEFT JOIN users u ON u.id = m.sender_user_id
"#;

fn message_from_row(row: MessageRow) -> ChatMessage {
    let (
        id,
        conversation_id,
        seq,
        sender_user_id,
        username,
        display_name,
        status,
        kind,
        body,
        mentions,
        attachment_id,
        recalled_at,
        created_at,
    ) = row;
    let recalled = recalled_at.is_some();
    let sender = sender_user_id.map(|user_id| {
        let username = username.unwrap_or_default();
        ChatUserRef {
            user_id,
            display_name: display_or_username(display_name.unwrap_or_default(), &username),
            username,
            active: status.as_deref() == Some("active"),
        }
    });
    ChatMessage {
        id,
        conversation_id,
        seq,
        sender,
        kind,
        body: if recalled { String::new() } else { body },
        mentions: serde_json::from_str(&mentions).unwrap_or_default(),
        attachment_id: if recalled { None } else { attachment_id },
        recalled,
        created_at,
    }
}

async fn message_by_id(
    tx: &mut Transaction<'_, Sqlite>,
    message_id: i64,
) -> AppResult<ChatMessage> {
    let row = sqlx::query_as::<_, MessageRow>(sqlx::AssertSqlSafe(format!(
        "{MESSAGE_SELECT} WHERE m.id = ?1"
    )))
    .bind(message_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(message_from_row(row))
}

/// 读取消息：`after_seq` 增量补拉（升序），或 `before_seq` 向前翻页（返回升序）；只返回可见范围内的消息。
pub async fn list_messages(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    after_seq: Option<i64>,
    before_seq: Option<i64>,
    limit: i64,
) -> AppResult<Vec<ChatMessage>> {
    let limit = limit.clamp(1, MESSAGE_PAGE_LIMIT);
    let mut tx = pool.begin().await?;
    let (_, visible_from_seq, _) =
        require_active_member(&mut tx, conversation_id, actor_user_id).await?;
    let rows = if let Some(after) = after_seq {
        sqlx::query_as::<_, MessageRow>(sqlx::AssertSqlSafe(format!(
            "{MESSAGE_SELECT} WHERE m.conversation_id = ?1 AND m.seq > ?2 AND m.seq > ?3 ORDER BY m.seq ASC LIMIT ?4"
        )))
        .bind(conversation_id)
        .bind(after)
        .bind(visible_from_seq)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?
    } else {
        let before = before_seq.unwrap_or(i64::MAX);
        let mut rows = sqlx::query_as::<_, MessageRow>(sqlx::AssertSqlSafe(format!(
            "{MESSAGE_SELECT} WHERE m.conversation_id = ?1 AND m.seq < ?2 AND m.seq > ?3 ORDER BY m.seq DESC LIMIT ?4"
        )))
        .bind(conversation_id)
        .bind(before)
        .bind(visible_from_seq)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await?;
        rows.reverse();
        rows
    };
    tx.commit().await?;
    Ok(rows.into_iter().map(message_from_row).collect())
}

/// 撤回本人 2 分钟内发送的消息。
pub async fn recall_message(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    seq: i64,
) -> AppResult<ChatChange> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    require_active_member(&mut tx, conversation_id, actor_user_id).await?;
    // 解散后的群历史只读，撤回同样不允许。
    if conversation_row(&mut tx, conversation_id).await?.status != "active" {
        return Err(AppError::Conflict("群聊已解散".to_string()));
    }
    let row = sqlx::query_as::<_, (Option<i64>, Option<String>, i64)>(
        r#"
        SELECT sender_user_id, recalled_at,
               CAST(strftime('%s', 'now') AS INTEGER) - CAST(strftime('%s', created_at) AS INTEGER)
        FROM chat_messages WHERE conversation_id = ?1 AND seq = ?2
        "#,
    )
    .bind(conversation_id)
    .bind(seq)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("消息不存在".to_string()))?;
    if row.0 != Some(actor_user_id) {
        return Err(AppError::Forbidden("只能撤回自己发送的消息".to_string()));
    }
    if row.1.is_some() {
        tx.commit().await?;
        return Ok(ChatChange {
            conversation_id,
            notify_user_ids: Vec::new(),
        });
    }
    if row.2 > RECALL_WINDOW_SECONDS {
        return Err(AppError::Conflict("超过 2 分钟的消息不能撤回".to_string()));
    }
    sqlx::query(
        "UPDATE chat_messages SET recalled_at = datetime('now') WHERE conversation_id = ?1 AND seq = ?2",
    )
    .bind(conversation_id)
    .bind(seq)
    .execute(&mut *tx)
    .await?;
    let notify_user_ids = active_member_ids(&mut tx, conversation_id).await?;
    tx.commit().await?;
    Ok(ChatChange {
        conversation_id,
        notify_user_ids,
    })
}

/// 更新已读位置（只前进，不超过会话最新序号）。返回 `(新的已读序号, 是否变化)`。
pub async fn mark_read(
    pool: &SqlitePool,
    actor_user_id: i64,
    conversation_id: i64,
    seq: i64,
) -> AppResult<(i64, ChatChange)> {
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    let conversation = conversation_row(&mut tx, conversation_id).await?;
    let (_, _, previous) = require_active_member(&mut tx, conversation_id, actor_user_id).await?;
    let target = seq.clamp(0, conversation.last_seq);
    if target <= previous {
        tx.commit().await?;
        return Ok((
            previous,
            ChatChange {
                conversation_id,
                notify_user_ids: Vec::new(),
            },
        ));
    }
    sqlx::query(
        "UPDATE chat_members SET last_read_seq = ?3, updated_at = datetime('now') WHERE conversation_id = ?1 AND user_id = ?2",
    )
    .bind(conversation_id)
    .bind(actor_user_id)
    .bind(target)
    .execute(&mut *tx)
    .await?;
    // 私聊需要通知对方“已读”；群聊只同步本人其他标签页。
    let notify_user_ids = if conversation.kind == KIND_DIRECT {
        active_member_ids(&mut tx, conversation_id).await?
    } else {
        vec![actor_user_id]
    };
    tx.commit().await?;
    Ok((
        target,
        ChatChange {
            conversation_id,
            notify_user_ids,
        },
    ))
}

// ---------- 会话列表与详情 ----------

async fn unread_count(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    user_id: i64,
    from_seq: i64,
) -> AppResult<i64> {
    Ok(sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM chat_messages
        WHERE conversation_id = ?1 AND seq > ?2
          AND kind <> 'system'
          AND (sender_user_id IS NULL OR sender_user_id <> ?3)
          AND recalled_at IS NULL
        "#,
    )
    .bind(conversation_id)
    .bind(from_seq)
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await?)
}

async fn summary_for(
    tx: &mut Transaction<'_, Sqlite>,
    conversation_id: i64,
    user_id: i64,
) -> AppResult<ChatConversationSummary> {
    let conversation = conversation_row(tx, conversation_id).await?;
    let (_, visible_from_seq, last_read_seq) =
        require_active_member(tx, conversation_id, user_id).await?;
    let (last_message_at, last_mention_seq) = sqlx::query_as::<_, (String, i64)>(
        r#"
        SELECT c.last_message_at, m.last_mention_seq
        FROM chat_conversations c JOIN chat_members m ON m.conversation_id = c.id AND m.user_id = ?2
        WHERE c.id = ?1
        "#,
    )
    .bind(conversation_id)
    .bind(user_id)
    .fetch_one(&mut **tx)
    .await?;
    let read_from = last_read_seq.max(visible_from_seq);
    let unread = unread_count(tx, conversation_id, user_id, read_from).await?;
    let member_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM chat_members WHERE conversation_id = ?1 AND left_at IS NULL",
    )
    .bind(conversation_id)
    .fetch_one(&mut **tx)
    .await?;
    let last_message = sqlx::query_as::<_, MessageRow>(sqlx::AssertSqlSafe(format!(
        "{MESSAGE_SELECT} WHERE m.conversation_id = ?1 AND m.seq > ?2 ORDER BY m.seq DESC LIMIT 1"
    )))
    .bind(conversation_id)
    .bind(visible_from_seq)
    .fetch_optional(&mut **tx)
    .await?
    .map(message_from_row);
    let (peer, peer_last_read_seq) = if conversation.kind == KIND_DIRECT {
        let row = sqlx::query_as::<_, (i64, i64)>(
            "SELECT user_id, last_read_seq FROM chat_members WHERE conversation_id = ?1 AND user_id <> ?2 LIMIT 1",
        )
        .bind(conversation_id)
        .bind(user_id)
        .fetch_optional(&mut **tx)
        .await?;
        match row {
            Some((peer_id, peer_read)) => (Some(user_ref(tx, peer_id).await?), Some(peer_read)),
            None => (None, None),
        }
    } else {
        (None, None)
    };
    let title = match &peer {
        Some(peer) => peer.display_name.clone(),
        None => conversation.name.clone(),
    };
    Ok(ChatConversationSummary {
        id: conversation_id,
        kind: conversation.kind,
        title,
        owner_user_id: conversation.owner_user_id,
        status: conversation.status,
        last_seq: conversation.last_seq,
        last_message_at,
        last_read_seq,
        unread_count: unread,
        mentioned: last_mention_seq > read_from,
        member_count,
        peer,
        peer_last_read_seq,
        last_message,
    })
}

/// 我的会话列表（最近活跃在前）。
pub async fn list_conversations(
    pool: &SqlitePool,
    user_id: i64,
) -> AppResult<Vec<ChatConversationSummary>> {
    let mut tx = pool.begin().await?;
    let ids = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT c.id FROM chat_conversations c
        JOIN chat_members m ON m.conversation_id = c.id
        WHERE m.user_id = ?1 AND m.left_at IS NULL
        ORDER BY c.last_message_at DESC, c.id DESC
        "#,
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut summaries = Vec::with_capacity(ids.len());
    for id in ids {
        summaries.push(summary_for(&mut tx, id, user_id).await?);
    }
    tx.commit().await?;
    Ok(summaries)
}

/// 单个会话摘要（必须是成员）。
pub async fn get_conversation(
    pool: &SqlitePool,
    user_id: i64,
    conversation_id: i64,
) -> AppResult<ChatConversationSummary> {
    let mut tx = pool.begin().await?;
    let summary = summary_for(&mut tx, conversation_id, user_id).await?;
    tx.commit().await?;
    Ok(summary)
}

/// 会话成员（必须是成员）。
pub async fn list_members(
    pool: &SqlitePool,
    user_id: i64,
    conversation_id: i64,
) -> AppResult<Vec<ChatMember>> {
    let mut tx = pool.begin().await?;
    require_active_member(&mut tx, conversation_id, user_id).await?;
    let rows = sqlx::query_as::<_, (i64, String, String, String, String, i64, i64)>(
        r#"
        SELECT u.id, u.username, u.display_name, u.status, m.role, m.last_read_seq, m.visible_from_seq
        FROM chat_members m JOIN users u ON u.id = m.user_id
        WHERE m.conversation_id = ?1 AND m.left_at IS NULL
        ORDER BY CASE m.role WHEN 'owner' THEN 0 ELSE 1 END, m.id
        "#,
    )
    .bind(conversation_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(rows
        .into_iter()
        .map(
            |(user_id, username, display_name, status, role, last_read_seq, visible_from_seq)| {
                ChatMember {
                    user: ChatUserRef {
                        user_id,
                        display_name: display_or_username(display_name, &username),
                        username,
                        active: status == "active",
                    },
                    role,
                    last_read_seq,
                    visible_from_seq,
                }
            },
        )
        .collect())
}

/// 聊天未读总数（顶栏角标）。
pub async fn total_unread(pool: &SqlitePool, user_id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*)
        FROM chat_messages msg
        JOIN chat_members m ON m.conversation_id = msg.conversation_id AND m.user_id = ?1 AND m.left_at IS NULL
        WHERE msg.seq > MAX(m.last_read_seq, m.visible_from_seq)
          AND msg.kind <> 'system'
          AND (msg.sender_user_id IS NULL OR msg.sender_user_id <> ?1)
          AND msg.recalled_at IS NULL
        "#,
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?)
}

// ---------- 附件访问 ----------

/// 校验用户能否访问聊天附件：已发送的附件要求是会话成员且在可见范围内、未撤回；
/// 未发送的附件只有上传者本人可访问。返回附件所属会话 ID。
pub async fn ensure_attachment_access(
    pool: &SqlitePool,
    user_id: i64,
    attachment_id: i64,
) -> AppResult<i64> {
    let mut tx = pool.begin().await?;
    let (target_type, conversation_id, created_by) =
        sqlx::query_as::<_, (String, i64, Option<i64>)>(
            "SELECT target_type, target_id, created_by_user_id FROM file_attachments WHERE id = ?1",
        )
        .bind(attachment_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("附件不存在".to_string()))?;
    if target_type != ATTACHMENT_TARGET_TYPE {
        return Err(AppError::NotFound("附件不存在".to_string()));
    }
    let (_, visible_from_seq, _) = require_active_member(&mut tx, conversation_id, user_id).await?;
    let message = sqlx::query_as::<_, (i64, Option<String>)>(
        "SELECT seq, recalled_at FROM chat_messages WHERE attachment_id = ?1",
    )
    .bind(attachment_id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    match message {
        Some((seq, recalled_at)) => {
            if recalled_at.is_some() || seq <= visible_from_seq {
                return Err(AppError::NotFound("附件不存在".to_string()));
            }
        }
        None => {
            if created_by != Some(user_id) {
                return Err(AppError::NotFound("附件不存在".to_string()));
            }
        }
    }
    Ok(conversation_id)
}

/// 校验用户是会话成员且会话可写（用于上传附件）。
pub async fn ensure_can_post(
    pool: &SqlitePool,
    user_id: i64,
    conversation_id: i64,
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    let conversation = conversation_row(&mut tx, conversation_id).await?;
    require_active_member(&mut tx, conversation_id, user_id).await?;
    tx.commit().await?;
    if conversation.status != "active" {
        return Err(AppError::Conflict("群聊已解散".to_string()));
    }
    Ok(())
}
