//! 团队聊天领域（specs/014-team-chat）：唯一性、序号、幂等、未读已读、可见历史、撤回、群管理。

use yuance_api::{
    domains::chat::{self, SendMessageInput},
    platform::error::AppError,
};

use crate::support::{bootstrap_admin_session, create_user, test_file_pool, test_pool};

fn text(client_msg_id: &str, body: &str) -> SendMessageInput {
    SendMessageInput {
        client_msg_id: client_msg_id.to_string(),
        kind: "text".to_string(),
        body: body.to_string(),
        mention_usernames: Vec::new(),
        attachment_id: None,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_direct_creation_yields_one_conversation_and_contiguous_seqs() {
    let pool = test_file_pool("chat-concurrency").await;
    let admin = bootstrap_admin_session(&pool).await;
    let bob = create_user(&pool, "chat_bob", "member").await;

    let mut handles = Vec::new();
    for index in 0..8 {
        let pool = pool.clone();
        let (actor, peer) = if index % 2 == 0 {
            (admin.user_id, "chat_bob")
        } else {
            (bob.user_id, "admin")
        };
        handles.push(tokio::spawn(async move {
            chat::get_or_create_direct(&pool, actor, peer)
                .await
                .map(|change| change.conversation_id)
        }));
    }
    let mut ids = std::collections::BTreeSet::new();
    for handle in handles {
        ids.insert(handle.await.unwrap().expect("direct conversation"));
    }
    assert_eq!(ids.len(), 1, "direct conversation must be unique: {ids:?}");
    let conversation_id = *ids.iter().next().unwrap();

    let mut handles = Vec::new();
    for index in 0..20 {
        let pool = pool.clone();
        let actor = if index % 2 == 0 {
            admin.user_id
        } else {
            bob.user_id
        };
        handles.push(tokio::spawn(async move {
            chat::send_message(
                &pool,
                actor,
                conversation_id,
                text(&format!("c-{index}"), "并发消息"),
            )
            .await
            .map(|(message, _, _)| message.seq)
        }));
    }
    let mut seqs = Vec::new();
    for handle in handles {
        seqs.push(handle.await.unwrap().expect("send"));
    }
    seqs.sort_unstable();
    assert_eq!(
        seqs,
        (1..=20).collect::<Vec<i64>>(),
        "seqs must be contiguous and unique"
    );
}

#[tokio::test]
async fn duplicate_client_message_id_returns_the_same_message() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    create_user(&pool, "chat_carol", "member").await;
    let conversation_id = chat::get_or_create_direct(&pool, admin.user_id, "chat_carol")
        .await
        .unwrap()
        .conversation_id;
    let (first, created_first, _) = chat::send_message(
        &pool,
        admin.user_id,
        conversation_id,
        text("same-id", "你好"),
    )
    .await
    .unwrap();
    let (second, created_second, _) = chat::send_message(
        &pool,
        admin.user_id,
        conversation_id,
        text("same-id", "你好"),
    )
    .await
    .unwrap();
    assert!(created_first);
    assert!(!created_second);
    assert_eq!(first.id, second.id);
    let messages = chat::list_messages(&pool, admin.user_id, conversation_id, Some(0), None, 50)
        .await
        .unwrap();
    assert_eq!(messages.len(), 1);
}

#[tokio::test]
async fn unread_counts_read_position_and_direct_read_receipt() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let dave = create_user(&pool, "chat_dave", "member").await;
    let conversation_id = chat::get_or_create_direct(&pool, admin.user_id, "chat_dave")
        .await
        .unwrap()
        .conversation_id;
    for index in 0..3 {
        chat::send_message(
            &pool,
            admin.user_id,
            conversation_id,
            text(&format!("u-{index}"), "在吗"),
        )
        .await
        .unwrap();
    }
    let dave_view = chat::get_conversation(&pool, dave.user_id, conversation_id)
        .await
        .unwrap();
    assert_eq!(dave_view.unread_count, 3);
    assert_eq!(chat::total_unread(&pool, dave.user_id).await.unwrap(), 3);
    // 发送者自己没有未读。
    assert_eq!(chat::total_unread(&pool, admin.user_id).await.unwrap(), 0);

    let (read, _) = chat::mark_read(&pool, dave.user_id, conversation_id, 2)
        .await
        .unwrap();
    assert_eq!(read, 2);
    assert_eq!(
        chat::get_conversation(&pool, dave.user_id, conversation_id)
            .await
            .unwrap()
            .unread_count,
        1
    );
    // 已读只前进，且不超过最新序号。
    let (read, change) = chat::mark_read(&pool, dave.user_id, conversation_id, 1)
        .await
        .unwrap();
    assert_eq!(read, 2);
    assert!(change.notify_user_ids.is_empty());
    let (read, _) = chat::mark_read(&pool, dave.user_id, conversation_id, 999)
        .await
        .unwrap();
    assert_eq!(read, 3);
    let admin_view = chat::get_conversation(&pool, admin.user_id, conversation_id)
        .await
        .unwrap();
    assert_eq!(admin_view.peer_last_read_seq, Some(3), "私聊显示对方已读");
    assert_eq!(admin_view.title, "chat_dave");
}

#[tokio::test]
async fn rejoined_members_only_see_messages_after_rejoining() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let erin = create_user(&pool, "chat_erin", "member").await;
    create_user(&pool, "chat_frank", "member").await;
    let group = chat::create_group(
        &pool,
        admin.user_id,
        "项目群",
        &["chat_erin".to_string(), "chat_frank".to_string()],
    )
    .await
    .unwrap()
    .conversation_id;
    chat::send_message(&pool, admin.user_id, group, text("g-1", "第一条"))
        .await
        .unwrap();
    chat::remove_group_member(&pool, admin.user_id, group, "chat_erin")
        .await
        .unwrap();
    // 被移出后不能读取、不能发送。
    assert!(matches!(
        chat::list_messages(&pool, erin.user_id, group, Some(0), None, 50).await,
        Err(AppError::Forbidden(_))
    ));
    chat::send_message(&pool, admin.user_id, group, text("g-2", "移出期间"))
        .await
        .unwrap();
    chat::add_group_members(&pool, admin.user_id, group, &["chat_erin".to_string()])
        .await
        .unwrap();
    chat::send_message(&pool, admin.user_id, group, text("g-3", "回来之后"))
        .await
        .unwrap();
    let visible = chat::list_messages(&pool, erin.user_id, group, Some(0), None, 50)
        .await
        .unwrap();
    let bodies: Vec<&str> = visible
        .iter()
        .filter(|message| message.kind != "system")
        .map(|message| message.body.as_str())
        .collect();
    assert_eq!(bodies, vec!["回来之后"], "{bodies:?}");
    // 能看到邀请自己入群的系统消息，看不到入群前的内容。
    assert!(
        visible
            .iter()
            .any(|message| message.kind == "system" && message.body.contains("邀请了 chat_erin"))
    );
    assert_eq!(
        chat::get_conversation(&pool, erin.user_id, group)
            .await
            .unwrap()
            .unread_count,
        1
    );
}

#[tokio::test]
async fn recall_is_limited_to_own_recent_messages() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let gina = create_user(&pool, "chat_gina", "member").await;
    let conversation_id = chat::get_or_create_direct(&pool, admin.user_id, "chat_gina")
        .await
        .unwrap()
        .conversation_id;
    let (message, _, _) =
        chat::send_message(&pool, admin.user_id, conversation_id, text("r-1", "说错了"))
            .await
            .unwrap();
    assert!(matches!(
        chat::recall_message(&pool, gina.user_id, conversation_id, message.seq).await,
        Err(AppError::Forbidden(_))
    ));
    chat::recall_message(&pool, admin.user_id, conversation_id, message.seq)
        .await
        .unwrap();
    let messages = chat::list_messages(&pool, gina.user_id, conversation_id, Some(0), None, 50)
        .await
        .unwrap();
    assert!(messages[0].recalled);
    assert_eq!(messages[0].body, "");
    // 撤回的消息不计入未读。
    assert_eq!(chat::total_unread(&pool, gina.user_id).await.unwrap(), 0);

    let (old, _, _) = chat::send_message(
        &pool,
        admin.user_id,
        conversation_id,
        text("r-2", "很久以前"),
    )
    .await
    .unwrap();
    sqlx::query(
        "UPDATE chat_messages SET created_at = datetime('now', '-3 minutes') WHERE id = ?1",
    )
    .bind(old.id)
    .execute(&pool)
    .await
    .unwrap();
    assert!(matches!(
        chat::recall_message(&pool, admin.user_id, conversation_id, old.seq).await,
        Err(AppError::Conflict(_))
    ));
}

#[tokio::test]
async fn group_management_permissions() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let hank = create_user(&pool, "chat_hank", "member").await;
    create_user(&pool, "chat_ivy", "member").await;
    let outsider = create_user(&pool, "chat_outsider", "member").await;
    let group = chat::create_group(&pool, admin.user_id, "", &["chat_hank".to_string()])
        .await
        .unwrap()
        .conversation_id;
    // 未填群名时按成员生成。
    let summary = chat::get_conversation(&pool, admin.user_id, group)
        .await
        .unwrap();
    assert!(summary.title.contains("chat_hank"), "{}", summary.title);

    // 普通成员不能改名、不能移出他人，但可以拉人。
    assert!(matches!(
        chat::rename_group(&pool, hank.user_id, group, "新名").await,
        Err(AppError::Forbidden(_))
    ));
    chat::add_group_members(&pool, hank.user_id, group, &["chat_ivy".to_string()])
        .await
        .unwrap();
    assert!(matches!(
        chat::remove_group_member(&pool, hank.user_id, group, "chat_ivy").await,
        Err(AppError::Forbidden(_))
    ));
    // 非成员不能读、不能发。
    assert!(matches!(
        chat::list_messages(&pool, outsider.user_id, group, Some(0), None, 50).await,
        Err(AppError::Forbidden(_))
    ));
    assert!(matches!(
        chat::send_message(&pool, outsider.user_id, group, text("o-1", "插话")).await,
        Err(AppError::Forbidden(_))
    ));
    // 群主不能直接退群，转让后可以。
    assert!(matches!(
        chat::remove_group_member(&pool, admin.user_id, group, "admin").await,
        Err(AppError::Conflict(_))
    ));
    chat::transfer_group_owner(&pool, admin.user_id, group, "chat_hank")
        .await
        .unwrap();
    chat::remove_group_member(&pool, admin.user_id, group, "admin")
        .await
        .unwrap();
    assert!(
        chat::list_conversations(&pool, admin.user_id)
            .await
            .unwrap()
            .iter()
            .all(|c| c.id != group)
    );
    // 新群主解散后不能再发送、不能撤回（历史只读），历史仍可读。
    let (last, _, _) = chat::send_message(&pool, hank.user_id, group, text("d-0", "解散前"))
        .await
        .unwrap();
    chat::dissolve_group(&pool, hank.user_id, group)
        .await
        .unwrap();
    assert!(matches!(
        chat::send_message(&pool, hank.user_id, group, text("d-1", "还在吗")).await,
        Err(AppError::Conflict(_))
    ));
    assert!(matches!(
        chat::recall_message(&pool, hank.user_id, group, last.seq).await,
        Err(AppError::Conflict(_))
    ));
    let history = chat::list_messages(&pool, hank.user_id, group, Some(0), None, 50)
        .await
        .unwrap();
    assert!(
        history
            .iter()
            .any(|message| message.kind == "system" && message.body.contains("解散"))
    );
}

#[tokio::test]
async fn mentions_flag_until_read_and_disabled_peer_blocks_direct_send() {
    let pool = test_pool().await;
    let admin = bootstrap_admin_session(&pool).await;
    let jack = create_user(&pool, "chat_jack", "member").await;
    create_user(&pool, "chat_kim", "member").await;
    let group = chat::create_group(
        &pool,
        admin.user_id,
        "提及测试",
        &["chat_jack".to_string(), "chat_kim".to_string()],
    )
    .await
    .unwrap()
    .conversation_id;
    let mut input = text("m-1", "@chat_jack 看一下");
    input.mention_usernames = vec!["chat_jack".to_string(), "chat_outsider_x".to_string()];
    let (message, _, _) = chat::send_message(&pool, admin.user_id, group, input)
        .await
        .unwrap();
    assert_eq!(message.mentions, vec![jack.user_id]);
    assert!(
        chat::get_conversation(&pool, jack.user_id, group)
            .await
            .unwrap()
            .mentioned
    );
    chat::mark_read(&pool, jack.user_id, group, message.seq)
        .await
        .unwrap();
    assert!(
        !chat::get_conversation(&pool, jack.user_id, group)
            .await
            .unwrap()
            .mentioned
    );

    let direct = chat::get_or_create_direct(&pool, admin.user_id, "chat_kim")
        .await
        .unwrap()
        .conversation_id;
    sqlx::query("UPDATE users SET status = 'disabled' WHERE username = 'chat_kim'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(matches!(
        chat::send_message(&pool, admin.user_id, direct, text("k-1", "你好")).await,
        Err(AppError::Conflict(_))
    ));
    // 停用用户不出现在通讯录，也不能新建私聊。
    assert!(
        chat::list_contacts(&pool, "chat_kim")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        chat::get_or_create_direct(&pool, admin.user_id, "chat_kim")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn contact_search_matches_underscores_literally() {
    let pool = test_pool().await;
    bootstrap_admin_session(&pool).await;
    create_user(&pool, "chat_peer", "member").await;
    create_user(&pool, "chatXpeer", "member").await;
    let names: Vec<String> = chat::list_contacts(&pool, "chat_peer")
        .await
        .unwrap()
        .into_iter()
        .map(|contact| contact.username)
        .collect();
    assert_eq!(
        names,
        vec!["chat_peer".to_string()],
        "下划线按字面匹配，不作通配符"
    );
    assert!(chat::list_contacts(&pool, "100%").await.unwrap().is_empty());
}
