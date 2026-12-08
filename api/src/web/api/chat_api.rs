//! 团队聊天接口（specs/014-team-chat）：仅浏览器会话可用，API Token 不开放。

use super::*;
use crate::domains::chat;

/// 聊天只对浏览器会话开放：携带 Bearer Token 的请求直接拒绝。
async fn require_chat_user(state: &AppState, headers: &HeaderMap) -> AppResult<auth::AuthUser> {
    if api_tokens::bearer_token(headers).is_some() {
        return Err(AppError::Forbidden("聊天接口不支持 API Token".to_string()));
    }
    require_api_user(state, headers).await
}

#[derive(Debug, Serialize)]
pub struct ChatUserPayload {
    pub username: String,
    pub display_name: String,
    pub active: bool,
    pub online: bool,
}

#[derive(Debug, Serialize)]
pub struct ChatMessagePayload {
    pub id: i64,
    pub conversation_id: i64,
    pub seq: i64,
    pub sender: Option<ChatUserPayload>,
    pub kind: String,
    pub body: String,
    pub mentions: Vec<String>,
    pub attachment: Option<AttachmentPayload>,
    pub recalled: bool,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct ChatConversationPayload {
    pub id: i64,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub is_owner: bool,
    pub last_seq: i64,
    pub last_read_seq: i64,
    pub last_message_at: String,
    pub unread_count: i64,
    pub mentioned: bool,
    pub member_count: i64,
    pub peer: Option<ChatUserPayload>,
    pub peer_last_read_seq: Option<i64>,
    pub last_message: Option<ChatMessagePayload>,
}

#[derive(Debug, Serialize)]
pub struct ChatMemberPayload {
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    pub online: bool,
    pub last_read_seq: i64,
}

#[derive(Debug, Serialize)]
pub struct ChatConversationDetailPayload {
    pub conversation: ChatConversationPayload,
    pub members: Vec<ChatMemberPayload>,
}

#[derive(Debug, Deserialize)]
pub struct ChatContactsQuery {
    #[serde(default)]
    q: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatDirectRequest {
    username: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatGroupRequest {
    #[serde(default)]
    name: String,
    #[serde(default)]
    usernames: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChatRenameRequest {
    name: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatMembersRequest {
    usernames: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChatOwnerRequest {
    username: String,
}

#[derive(Debug, Deserialize)]
pub struct ChatMessagesQuery {
    after_seq: Option<i64>,
    before_seq: Option<i64>,
    limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct ChatSendRequest {
    client_msg_id: String,
    #[serde(default = "default_text_kind")]
    kind: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    mentions: Vec<String>,
    attachment_id: Option<i64>,
}

fn default_text_kind() -> String {
    "text".to_string()
}

#[derive(Debug, Deserialize)]
pub struct ChatReadRequest {
    seq: i64,
}

#[derive(Debug, Serialize)]
pub struct ChatReadPayload {
    pub last_read_seq: i64,
}

async fn user_payload(state: &AppState, user: &chat::ChatUserRef) -> ChatUserPayload {
    let online = state
        .chat_bus
        .online_users(&[user.user_id])
        .await
        .contains(&user.user_id);
    ChatUserPayload {
        username: user.username.clone(),
        display_name: user.display_name.clone(),
        active: user.active,
        online,
    }
}

async fn message_payload(
    _state: &AppState,
    pool: &SqlitePool,
    message: chat::ChatMessage,
) -> AppResult<ChatMessagePayload> {
    let mentions = if message.mentions.is_empty() {
        Vec::new()
    } else {
        let mut usernames = Vec::new();
        for user_id in &message.mentions {
            if let Some(username) =
                sqlx::query_scalar::<_, String>("SELECT username FROM users WHERE id = ?1")
                    .bind(user_id)
                    .fetch_optional(pool)
                    .await?
            {
                usernames.push(username);
            }
        }
        usernames
    };
    let attachment = match message.attachment_id {
        Some(attachment_id) => files::get_attachment_optional(pool, attachment_id)
            .await?
            .map(attachment_payload),
        None => None,
    };
    let sender = message.sender.as_ref().map(|sender| ChatUserPayload {
        username: sender.username.clone(),
        display_name: sender.display_name.clone(),
        active: sender.active,
        online: false,
    });
    Ok(ChatMessagePayload {
        id: message.id,
        conversation_id: message.conversation_id,
        seq: message.seq,
        sender,
        kind: message.kind,
        body: message.body,
        mentions,
        attachment,
        recalled: message.recalled,
        created_at: message.created_at,
    })
}

async fn conversation_payload(
    state: &AppState,
    pool: &SqlitePool,
    user_id: i64,
    summary: chat::ChatConversationSummary,
) -> AppResult<ChatConversationPayload> {
    let peer = match &summary.peer {
        Some(peer) => Some(user_payload(state, peer).await),
        None => None,
    };
    let last_message = match summary.last_message {
        Some(message) => Some(message_payload(state, pool, message).await?),
        None => None,
    };
    Ok(ChatConversationPayload {
        id: summary.id,
        kind: summary.kind,
        title: summary.title,
        status: summary.status,
        is_owner: summary.owner_user_id == Some(user_id),
        last_seq: summary.last_seq,
        last_read_seq: summary.last_read_seq,
        last_message_at: summary.last_message_at,
        unread_count: summary.unread_count,
        mentioned: summary.mentioned,
        member_count: summary.member_count,
        peer,
        peer_last_read_seq: summary.peer_last_read_seq,
        last_message,
    })
}

async fn detail_payload(
    state: &AppState,
    pool: &SqlitePool,
    user_id: i64,
    conversation_id: i64,
) -> AppResult<ChatConversationDetailPayload> {
    let summary = chat::get_conversation(pool, user_id, conversation_id).await?;
    let members = chat::list_members(pool, user_id, conversation_id).await?;
    let member_ids: Vec<i64> = members.iter().map(|member| member.user.user_id).collect();
    let online = state.chat_bus.online_users(&member_ids).await;
    Ok(ChatConversationDetailPayload {
        conversation: conversation_payload(state, pool, user_id, summary).await?,
        members: members
            .into_iter()
            .map(|member| ChatMemberPayload {
                online: online.contains(&member.user.user_id),
                username: member.user.username,
                display_name: member.user.display_name,
                role: member.role,
                active: member.user.active,
                last_read_seq: member.last_read_seq,
            })
            .collect(),
    })
}

async fn publish_conversation_change(state: &AppState, change: &chat::ChatChange) {
    state
        .chat_bus
        .publish(
            change.notify_user_ids.clone(),
            serde_json::json!({ "type": "conversation", "conversation_id": change.conversation_id }),
        )
        .await;
}

async fn publish_with_unread_refresh(
    state: &AppState,
    change: &chat::ChatChange,
    payload: serde_json::Value,
) {
    state
        .chat_bus
        .publish(change.notify_user_ids.clone(), payload)
        .await;
    // 顶栏未读角标随之刷新。
    realtime::publish_topbar_refresh_for_users(change.notify_user_ids.clone());
}

pub async fn chat_contacts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ChatContactsQuery>,
) -> AppResult<axum::Json<ApiEnvelope<Vec<ChatUserPayload>>>> {
    require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    let contacts = chat::list_contacts(pool, &query.q).await?;
    let ids: Vec<i64> = contacts.iter().map(|contact| contact.user_id).collect();
    let online = state.chat_bus.online_users(&ids).await;
    Ok(json(
        contacts
            .into_iter()
            .map(|contact| ChatUserPayload {
                online: online.contains(&contact.user_id),
                username: contact.username,
                display_name: contact.display_name,
                active: contact.active,
            })
            .collect(),
    ))
}

pub async fn chat_conversations(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<axum::Json<ApiEnvelope<Vec<ChatConversationPayload>>>> {
    let user = require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    let mut payloads = Vec::new();
    for summary in chat::list_conversations(pool, user.id).await? {
        payloads.push(conversation_payload(&state, pool, user.id, summary).await?);
    }
    Ok(json(payloads))
}

pub async fn chat_open_direct(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ChatDirectRequest>,
) -> AppResult<axum::Json<ApiEnvelope<ChatConversationDetailPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::get_or_create_direct(pool, user.id, &payload.username).await?;
    publish_conversation_change(&state, &change).await;
    Ok(json(
        detail_payload(&state, pool, user.id, change.conversation_id).await?,
    ))
}

pub async fn chat_create_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ChatGroupRequest>,
) -> AppResult<impl IntoResponse> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::create_group(pool, user.id, &payload.name, &payload.usernames).await?;
    audit::record(
        pool,
        Some(user.id),
        "chat.group.create",
        "chat_conversation",
        &change.conversation_id.to_string(),
        &serde_json::json!({ "members": payload.usernames.len() + 1 }).to_string(),
    )
    .await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": change.conversation_id }),
    )
    .await;
    Ok((
        StatusCode::CREATED,
        json(detail_payload(&state, pool, user.id, change.conversation_id).await?),
    ))
}

pub async fn chat_conversation_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
) -> AppResult<axum::Json<ApiEnvelope<ChatConversationDetailPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    Ok(json(
        detail_payload(&state, pool, user.id, conversation_id).await?,
    ))
}

pub async fn chat_rename_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<ChatRenameRequest>,
) -> AppResult<axum::Json<ApiEnvelope<ChatConversationDetailPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::rename_group(pool, user.id, conversation_id, &payload.name).await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": conversation_id }),
    )
    .await;
    Ok(json(
        detail_payload(&state, pool, user.id, conversation_id).await?,
    ))
}

pub async fn chat_add_members(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<ChatMembersRequest>,
) -> AppResult<axum::Json<ApiEnvelope<ChatConversationDetailPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change =
        chat::add_group_members(pool, user.id, conversation_id, &payload.usernames).await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": conversation_id }),
    )
    .await;
    Ok(json(
        detail_payload(&state, pool, user.id, conversation_id).await?,
    ))
}

pub async fn chat_remove_member(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((conversation_id, username)): Path<(i64, String)>,
) -> AppResult<StatusCode> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::remove_group_member(pool, user.id, conversation_id, &username).await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": conversation_id }),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn chat_transfer_owner(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<ChatOwnerRequest>,
) -> AppResult<axum::Json<ApiEnvelope<ChatConversationDetailPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change =
        chat::transfer_group_owner(pool, user.id, conversation_id, &payload.username).await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": conversation_id }),
    )
    .await;
    Ok(json(
        detail_payload(&state, pool, user.id, conversation_id).await?,
    ))
}

pub async fn chat_dissolve_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
) -> AppResult<StatusCode> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::dissolve_group(pool, user.id, conversation_id).await?;
    audit::record(
        pool,
        Some(user.id),
        "chat.group.dissolve",
        "chat_conversation",
        &conversation_id.to_string(),
        "{}",
    )
    .await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "conversation", "conversation_id": conversation_id }),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn chat_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Query(query): Query<ChatMessagesQuery>,
) -> AppResult<axum::Json<ApiEnvelope<Vec<ChatMessagePayload>>>> {
    let user = require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    let messages = chat::list_messages(
        pool,
        user.id,
        conversation_id,
        query.after_seq,
        query.before_seq,
        query.limit.unwrap_or(50),
    )
    .await?;
    let mut payloads = Vec::with_capacity(messages.len());
    for message in messages {
        payloads.push(message_payload(&state, pool, message).await?);
    }
    Ok(json(payloads))
}

pub async fn chat_send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<ChatSendRequest>,
) -> AppResult<impl IntoResponse> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    state
        .chat_bus
        .check_send_rate(user.id, conversation_id)
        .await?;
    let (message, created, change) = chat::send_message(
        pool,
        user.id,
        conversation_id,
        chat::SendMessageInput {
            client_msg_id: payload.client_msg_id,
            kind: payload.kind,
            body: payload.body,
            mention_usernames: payload.mentions,
            attachment_id: payload.attachment_id,
        },
    )
    .await?;
    if created {
        publish_with_unread_refresh(
            &state,
            &change,
            serde_json::json!({ "type": "message", "conversation_id": conversation_id, "seq": message.seq }),
        )
        .await;
    }
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, json(message_payload(&state, pool, message).await?)))
}

pub async fn chat_recall_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((conversation_id, seq)): Path<(i64, i64)>,
) -> AppResult<StatusCode> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let change = chat::recall_message(pool, user.id, conversation_id, seq).await?;
    publish_with_unread_refresh(
        &state,
        &change,
        serde_json::json!({ "type": "recall", "conversation_id": conversation_id, "seq": seq }),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn chat_mark_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<ChatReadRequest>,
) -> AppResult<axum::Json<ApiEnvelope<ChatReadPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let (last_read_seq, change) =
        chat::mark_read(pool, user.id, conversation_id, payload.seq).await?;
    if !change.notify_user_ids.is_empty() {
        state
            .chat_bus
            .publish(
                change.notify_user_ids.clone(),
                serde_json::json!({
                    "type": "read",
                    "conversation_id": conversation_id,
                    "username": user.username,
                    "seq": last_read_seq,
                }),
            )
            .await;
        realtime::publish_topbar_refresh_for_user(user.id);
    }
    Ok(json(ChatReadPayload { last_read_seq }))
}

// ---------- 附件 ----------

pub async fn chat_create_upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(conversation_id): Path<i64>,
    Json(payload): Json<CreateAttachmentRequest>,
) -> AppResult<impl IntoResponse> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    chat::ensure_can_post(pool, user.id, conversation_id).await?;
    let config = storage::active_config(pool)
        .await?
        .ok_or_else(|| AppError::BadRequest("对象存储未激活".to_string()))?;
    let checksum_sha256 = payload.checksum_sha256.clone();
    let attachment = files::create_attachment_with_checksum(
        pool,
        &config,
        files::CreateAttachmentInput {
            target_type: chat::ATTACHMENT_TARGET_TYPE.to_string(),
            target_id: conversation_id,
            project_id: None,
            folder_id: None,
            original_filename: payload.original_filename,
            content_type: payload.content_type,
            byte_size: payload.byte_size,
            created_by_user_id: user.id,
            created_by_display_name_snapshot: user.display_name.clone(),
            activity_summary: None,
        },
        &checksum_sha256,
    )
    .await?;
    Ok((StatusCode::CREATED, json(attachment_payload(attachment))))
}

pub async fn chat_upload_url(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(attachment_id): Path<i64>,
    Query(query): Query<SignedUrlQuery>,
) -> AppResult<axum::Json<ApiEnvelope<AttachmentSignedUrlPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    let conversation_id = chat::ensure_attachment_access(pool, user.id, attachment_id).await?;
    chat::ensure_can_post(pool, user.id, conversation_id).await?;
    let attachment = files::get_attachment_for_target(
        pool,
        attachment_id,
        chat::ATTACHMENT_TARGET_TYPE,
        conversation_id,
    )
    .await?;
    Ok(json(
        signed_attachment_url_payload(
            &state,
            pool,
            attachment,
            user.id,
            SignedUrlKind::Upload,
            query,
        )
        .await?,
    ))
}

pub async fn chat_mark_uploaded(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(attachment_id): Path<i64>,
) -> AppResult<axum::Json<ApiEnvelope<AttachmentPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    ensure_api_csrf(&headers)?;
    let pool = state.pool()?;
    let conversation_id = chat::ensure_attachment_access(pool, user.id, attachment_id).await?;
    chat::ensure_can_post(pool, user.id, conversation_id).await?;
    let attachment = files::get_attachment_for_target(
        pool,
        attachment_id,
        chat::ATTACHMENT_TARGET_TYPE,
        conversation_id,
    )
    .await?;
    let attachment = complete_attachment_upload(
        &state,
        pool,
        user.id,
        attachment,
        AttachmentTarget {
            kind: chat::ATTACHMENT_TARGET_TYPE,
            id: conversation_id,
            audit_target_type: "chat_conversation",
            audit_target_id: conversation_id.to_string(),
            audit_metadata: format!(r#"{{"attachment_id":{attachment_id}}}"#),
        },
        UploadCompletionOptions::PLAIN,
    )
    .await?;
    Ok(json(attachment_payload(attachment)))
}

pub async fn chat_download_url(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(attachment_id): Path<i64>,
    Query(query): Query<SignedUrlQuery>,
) -> AppResult<axum::Json<ApiEnvelope<AttachmentSignedUrlPayload>>> {
    let user = require_chat_user(&state, &headers).await?;
    let pool = state.pool()?;
    let conversation_id = chat::ensure_attachment_access(pool, user.id, attachment_id).await?;
    let attachment = files::get_attachment_for_target(
        pool,
        attachment_id,
        chat::ATTACHMENT_TARGET_TYPE,
        conversation_id,
    )
    .await?;
    Ok(json(
        signed_attachment_url_payload(
            &state,
            pool,
            attachment,
            user.id,
            SignedUrlKind::Download,
            query,
        )
        .await?,
    ))
}
