//! 需求 / 任务 / Bug 列表：默认按创建时间倒序；展示发布人并可按发布人筛选。

use axum::http::StatusCode;
use yuance_api::{
    domains::projects,
    web::router::{AppState, build_router},
};

use crate::support::{bootstrap_admin_session, create_user, send, test_pool, test_settings};

async fn create_task(pool: &sqlx::SqlitePool, actor: i64, title: &str) -> String {
    projects::create_work_item(
        pool,
        actor,
        projects::CreateWorkItemInput {
            project_key: "YCE".to_string(),
            item_type: "task".to_string(),
            title: title.to_string(),
            description: String::new(),
            priority: "P2".to_string(),
            assignee_username: String::new(),
            due_date: String::new(),
            parent_item_key: String::new(),
            actor_display_name_snapshot: "管理员".to_string(),
        },
    )
    .await
    .expect("task")
    .item_key
}

#[tokio::test]
async fn work_item_list_view_defaults_to_newest_created_first() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    projects::seed_demo_data(&pool, admin.user_id)
        .await
        .expect("demo seed");
    // 早创建但最近更新的任务，与晚创建但很久未更新的任务。
    let older = create_task(&pool, admin.user_id, "早创建最近更新").await;
    let newer = create_task(&pool, admin.user_id, "晚创建很久未更新").await;
    sqlx::query("UPDATE work_items SET created_at = '2099-01-01 00:00:00', updated_at = '2099-03-01 00:00:00' WHERE item_key = ?1")
        .bind(&older)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE work_items SET created_at = '2099-02-01 00:00:00', updated_at = '2099-02-01 00:00:00' WHERE item_key = ?1")
        .bind(&newer)
        .execute(&pool)
        .await
        .unwrap();
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));

    let (status, body) = send(
        &app,
        "GET",
        "/api/v1/work-item-list-view?item_type=task&project_key=YCE",
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["filters"]["sort"], "created_desc");
    let keys: Vec<&str> = body["data"]["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["key"].as_str())
        .collect();
    assert_eq!(&keys[..2], &[newer.as_str(), older.as_str()], "{keys:?}");
    // 列表项携带创建时间，供列表“创建”列展示。
    assert_eq!(
        body["data"]["items"][0]["created_at"],
        "2099-02-01 00:00:00"
    );
    assert_eq!(
        body["data"]["items"][1]["created_at"],
        "2099-01-01 00:00:00"
    );

    // 显式选择“最近更新”仍按更新时间排序。
    let (_, body) = send(
        &app,
        "GET",
        "/api/v1/work-item-list-view?item_type=task&project_key=YCE&sort=updated_desc",
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(body["data"]["filters"]["sort"], "updated_desc");
    let keys: Vec<&str> = body["data"]["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["key"].as_str())
        .collect();
    assert_eq!(&keys[..2], &[older.as_str(), newer.as_str()], "{keys:?}");
}

#[tokio::test]
async fn work_item_list_shows_reporter_and_filters_by_reporter() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    projects::seed_demo_data(&pool, admin.user_id)
        .await
        .expect("demo seed");
    let member = create_user(&pool, "list_reporter", "member").await;
    projects::add_project_member(&pool, admin.user_id, "YCE", "list_reporter", "member")
        .await
        .expect("member");
    let by_admin = create_task(&pool, admin.user_id, "管理员发布").await;
    let by_member = create_task(&pool, member.user_id, "成员发布").await;
    sqlx::query(
        "UPDATE work_items SET reporter_display_name_snapshot = '发布同事' WHERE item_key = ?1",
    )
    .bind(&by_member)
    .execute(&pool)
    .await
    .unwrap();
    let app = build_router(AppState::new(test_settings(), Some(pool.clone())));

    // 超级管理员与普通成员走不同查询，两条路径都要支持发布人筛选。
    for cookie in [&admin.cookie, &member.cookie] {
        let (status, body) = send(
            &app,
            "GET",
            "/api/v1/work-item-list-view?item_type=task&project_key=YCE&reporter_username=list_reporter",
            cookie,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let items = body["data"]["items"].as_array().expect("items");
        assert_eq!(items.len(), 1, "{body}");
        assert_eq!(items[0]["key"], by_member.as_str());
        assert_eq!(items[0]["reporter"], "发布同事");
        assert_eq!(
            body["data"]["filters"]["reporter_username"],
            "list_reporter"
        );
        assert_eq!(body["data"]["summary"]["total_items"], 1, "{body}");
        assert_eq!(body["data"]["pagination"]["total_items"], 1, "{body}");
    }

    // 不筛选时两条都在，并带各自的发布人。
    let (_, body) = send(
        &app,
        "GET",
        "/api/v1/work-item-list-view?item_type=task&project_key=YCE&q=%E5%8F%91%E5%B8%83",
        &admin.cookie,
        None,
    )
    .await;
    let items = body["data"]["items"].as_array().expect("items");
    let reporter_of = |key: &str| {
        items
            .iter()
            .find(|item| item["key"] == key)
            .map(|item| item["reporter"].clone())
    };
    assert_eq!(reporter_of(&by_member), Some("发布同事".into()), "{body}");
    assert!(
        reporter_of(&by_admin).is_some_and(|name| name.as_str().is_some_and(|n| !n.is_empty())),
        "{body}"
    );

    // 通用列表接口同样支持。
    let (status, body) = send(
        &app,
        "GET",
        "/api/v1/work-items?item_type=task&project_key=YCE&reporter_username=list_reporter",
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"]["items"].as_array().map(Vec::len),
        Some(1),
        "{body}"
    );

    // 非法用户名被拒绝。
    let (status, _) = send(
        &app,
        "GET",
        "/api/v1/work-item-list-view?item_type=task&project_key=YCE&reporter_username=bad%20name",
        &admin.cookie,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
