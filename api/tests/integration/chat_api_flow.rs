//! 团队聊天接口（specs/014-team-chat）：收发、幂等、未读已读、权限、附件、SSE 事件、限流。

use std::time::Duration;

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use tower::ServiceExt;
use yuance_api::{
    domains::storage,
    web::router::{AppState, build_router},
};

use crate::support::{bootstrap_admin_session, create_user, send, test_pool, test_settings};

fn message(client_msg_id: &str, body: &str) -> serde_json::Value {
    serde_json::json!({ "client_msg_id": client_msg_id, "kind": "text", "body": body })
}

#[tokio::test]
async fn direct_chat_send_read_and_permissions() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let bob = create_user(&pool, "api_bob", "member").await;
    let outsider = create_user(&pool, "api_outsider", "member").await;
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));

    // 通讯录可见全部启用用户。
    let (status, body) = send(
        &app,
        "GET",
        "/api/v1/chat/contacts?q=api_",
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let names: Vec<&str> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["username"].as_str())
        .collect();
    assert!(
        names.contains(&"api_bob") && names.contains(&"api_outsider"),
        "{names:?}"
    );

    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/chat/conversations/direct",
        &admin.cookie,
        Some(serde_json::json!({ "username": "api_bob" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let conversation_id = body["data"]["conversation"]["id"].as_i64().unwrap();
    let uri = format!("/api/v1/chat/conversations/{conversation_id}/messages");

    let (status, first) = send(
        &app,
        "POST",
        &uri,
        &admin.cookie,
        Some(message("m-1", "你好")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, again) = send(
        &app,
        "POST",
        &uri,
        &admin.cookie,
        Some(message("m-1", "你好")),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "duplicate returns existing: {again}"
    );
    assert_eq!(first["data"]["id"], again["data"]["id"]);

    let (_, list) = send(&app, "GET", "/api/v1/chat/conversations", &bob.cookie, None).await;
    assert_eq!(list["data"][0]["unread_count"], 1);
    assert_eq!(list["data"][0]["title"], "系统管理员");
    let (_, topbar) = send(&app, "GET", "/api/v1/topbar/status", &bob.cookie, None).await;
    assert_eq!(topbar["data"]["chat_unread_count"], 1);

    let (status, read) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/read"),
        &bob.cookie,
        Some(serde_json::json!({ "seq": 1 })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{read}");
    let (_, detail) = send(
        &app,
        "GET",
        &format!("/api/v1/chat/conversations/{conversation_id}"),
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(detail["data"]["conversation"]["peer_last_read_seq"], 1);

    // 非成员：读、发、详情都被拒绝。
    for (method, path, payload) in [
        ("GET", uri.clone(), None),
        ("POST", uri.clone(), Some(message("o-1", "插话"))),
        (
            "GET",
            format!("/api/v1/chat/conversations/{conversation_id}"),
            None,
        ),
    ] {
        let (status, body) = send(&app, method, &path, &outsider.cookie, payload).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {body}");
    }

    // API Token 不开放聊天接口。
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/chat/conversations")
                .header(header::AUTHORIZATION, "Bearer yuance_pat_fake")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        response.status() == StatusCode::FORBIDDEN || response.status() == StatusCode::UNAUTHORIZED,
        "{}",
        response.status()
    );

    // 写操作要求 CSRF。
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(&uri)
                .header(header::COOKIE, &admin.cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(message("c-1", "无 CSRF").to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn sending_too_fast_is_rate_limited() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    create_user(&pool, "api_carl", "member").await;
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));
    let (_, body) = send(
        &app,
        "POST",
        "/api/v1/chat/conversations/direct",
        &admin.cookie,
        Some(serde_json::json!({ "username": "api_carl" })),
    )
    .await;
    let conversation_id = body["data"]["conversation"]["id"].as_i64().unwrap();
    let uri = format!("/api/v1/chat/conversations/{conversation_id}/messages");
    let mut limited = 0;
    for index in 0..12 {
        let (status, _) = send(
            &app,
            "POST",
            &uri,
            &admin.cookie,
            Some(message(&format!("r-{index}"), "刷屏")),
        )
        .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited += 1;
        }
    }
    assert!(limited >= 1, "rapid sends should hit the rate limit");
}

#[tokio::test]
async fn chat_events_are_pushed_over_the_topbar_stream() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let dora = create_user(&pool, "api_dora", "member").await;
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));
    let (_, body) = send(
        &app,
        "POST",
        "/api/v1/chat/conversations/direct",
        &admin.cookie,
        Some(serde_json::json!({ "username": "api_dora" })),
    )
    .await;
    let conversation_id = body["data"]["conversation"]["id"].as_i64().unwrap();

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/topbar/events")
                .header(header::COOKIE, &dora.cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body();
    // 先读掉连接建立时的事件。
    for _ in 0..2 {
        tokio::time::timeout(Duration::from_secs(2), stream.frame())
            .await
            .unwrap();
    }
    send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/messages"),
        &admin.cookie,
        Some(message("e-1", "实时到达")),
    )
    .await;
    let mut received = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    // 进程内广播在并发测试间共享（各测试库的用户 id 可能相同），等到目标事件而非任意聊天事件。
    let target = format!(r#""conversation_id":{conversation_id},"#);
    let arrived = |received: &str| {
        received
            .lines()
            .any(|line| line.contains(&target) && line.contains(r#""type":"message""#))
    };
    while tokio::time::Instant::now() < deadline && !arrived(&received) {
        if let Ok(Some(Ok(frame))) =
            tokio::time::timeout(Duration::from_millis(500), stream.frame()).await
            && let Ok(data) = frame.into_data()
        {
            received.push_str(&String::from_utf8_lossy(&data));
        }
    }
    assert!(received.contains("event: chat"), "{received}");
    assert!(received.contains(r#""type":"message""#), "{received}");
    assert!(
        received.contains(&format!(r#""conversation_id":{conversation_id}"#)),
        "{received}"
    );
}

#[tokio::test]
async fn chat_attachments_are_limited_to_members_and_visible_after_send() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let erin = create_user(&pool, "api_erin", "member").await;
    let outsider = create_user(&pool, "api_far", "member").await;
    storage::save_config(
        &pool,
        &test_settings(),
        admin.user_id,
        storage::SaveStorageConfigInput {
            endpoint: storage::TEST_MEMORY_ENDPOINT.to_string(),
            region: "test".to_string(),
            bucket: "yuance-files".to_string(),
            access_key_id: "AKIAUNIT5SECRETID".to_string(),
            access_key_secret: "Unit5SecretValue2026!".to_string(),
            activate: true,
        },
    )
    .await
    .unwrap();
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));
    let (_, body) = send(
        &app,
        "POST",
        "/api/v1/chat/conversations/group",
        &admin.cookie,
        Some(serde_json::json!({ "name": "附件群", "usernames": ["api_erin"] })),
    )
    .await;
    let conversation_id = body["data"]["conversation"]["id"].as_i64().unwrap();

    let (status, created) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/uploads"),
        &admin.cookie,
        Some(serde_json::json!({ "original_filename": "note.txt", "content_type": "text/plain", "byte_size": 5 })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let attachment_id = created["data"]["id"].as_i64().unwrap();
    let object_key: String = sqlx::query_scalar(
        "SELECT fo.object_key FROM file_attachments fa JOIN file_objects fo ON fo.id = fa.file_object_id WHERE fa.id = ?1",
    )
    .bind(attachment_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    storage::write_test_memory_object(
        &pool,
        &test_settings(),
        &object_key,
        "text/plain",
        b"hello".to_vec(),
    )
    .await
    .unwrap();
    let (status, body) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/attachments/{attachment_id}/uploaded"),
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let download = format!("/api/v1/chat/attachments/{attachment_id}/download-url");
    // 未发送前只有上传者可访问。
    let (status, _) = send(&app, "GET", &download, &erin.cookie, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, sent) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/messages"),
        &admin.cookie,
        Some(serde_json::json!({ "client_msg_id": "f-1", "kind": "file", "body": "", "attachment_id": attachment_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
    assert_eq!(sent["data"]["attachment"]["filename"], "note.txt");
    let (status, body) = send(&app, "GET", &download, &erin.cookie, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = send(&app, "GET", &download, &outsider.cookie, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // 同一附件不能重复发送。
    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/messages"),
        &admin.cookie,
        Some(serde_json::json!({ "client_msg_id": "f-2", "kind": "file", "body": "", "attachment_id": attachment_id })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn api_tokens_receive_no_chat_unread_count_or_chat_events() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let erin = create_user(&pool, "api_erin", "member").await;
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));
    let (status, created) = send(
        &app,
        "POST",
        "/api/v1/me/tokens",
        &erin.cookie,
        Some(serde_json::json!({
            "name": "顶栏只读",
            "scopes": ["notification:read", "project:read", "work_item:read"],
            "project_scope": "all"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let bearer = format!("Bearer {}", created["data"]["raw_token"].as_str().unwrap());
    let (_, body) = send(
        &app,
        "POST",
        "/api/v1/chat/conversations/direct",
        &admin.cookie,
        Some(serde_json::json!({ "username": "api_erin" })),
    )
    .await;
    let conversation_id = body["data"]["conversation"]["id"].as_i64().unwrap();
    send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/messages"),
        &admin.cookie,
        Some(message("t-1", "只给浏览器看")),
    )
    .await;

    // 浏览器会话能看到聊天未读，API Token 看不到（FR-012）。
    let (_, by_cookie) = send(&app, "GET", "/api/v1/topbar/status", &erin.cookie, None).await;
    assert_eq!(by_cookie["data"]["chat_unread_count"], 1);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/topbar/status")
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let by_token: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(by_token["data"]["chat_unread_count"], 0, "{by_token}");

    // Token 订阅的事件流收不到聊天事件。
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/topbar/events")
                .header(header::AUTHORIZATION, &bearer)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.into_body();
    for _ in 0..2 {
        tokio::time::timeout(Duration::from_secs(2), stream.frame())
            .await
            .unwrap();
    }
    let (status, sent) = send(
        &app,
        "POST",
        &format!("/api/v1/chat/conversations/{conversation_id}/messages"),
        &admin.cookie,
        Some(message("t-2", "Token 不应收到")),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{sent}");
    let mut received = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(1500);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(Ok(frame))) =
            tokio::time::timeout(Duration::from_millis(300), stream.frame()).await
            && let Ok(data) = frame.into_data()
        {
            received.push_str(&String::from_utf8_lossy(&data));
        }
    }
    assert!(!received.contains("event: chat"), "{received}");
}
