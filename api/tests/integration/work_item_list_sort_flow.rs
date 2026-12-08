//! 需求 / 任务 / Bug 列表默认按创建时间倒序。

use axum::http::StatusCode;
use yuance_api::{
    domains::projects,
    web::router::{AppState, build_router},
};

use crate::support::{bootstrap_admin_session, send, test_pool, test_settings};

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
