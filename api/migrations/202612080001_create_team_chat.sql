-- 团队聊天（specs/014-team-chat）：会话、成员、消息；附件目标类型增加 'chat'（target_id 为会话 id）。
-- 序号在发送事务内由 chat_conversations.last_seq 自增分配；私聊以 direct_key（小ID:大ID）唯一。

CREATE TABLE chat_conversations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('direct', 'group')),
    name TEXT NOT NULL DEFAULT '',
    owner_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    direct_key TEXT,
    last_seq INTEGER NOT NULL DEFAULT 0,
    last_message_at TEXT NOT NULL DEFAULT (datetime('now')),
    status TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'dissolved')),
    created_by_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    CHECK ((kind = 'direct') = (direct_key IS NOT NULL))
);

CREATE UNIQUE INDEX idx_chat_conversations_direct_key ON chat_conversations (direct_key) WHERE direct_key IS NOT NULL;
CREATE INDEX idx_chat_conversations_last_message ON chat_conversations (last_message_at DESC, id DESC);

CREATE TABLE chat_members (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id INTEGER NOT NULL REFERENCES chat_conversations (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('owner', 'member')),
    visible_from_seq INTEGER NOT NULL DEFAULT 0,
    last_read_seq INTEGER NOT NULL DEFAULT 0,
    last_mention_seq INTEGER NOT NULL DEFAULT 0,
    left_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (conversation_id, user_id)
);

CREATE INDEX idx_chat_members_user ON chat_members (user_id, left_at);

CREATE TABLE chat_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    conversation_id INTEGER NOT NULL REFERENCES chat_conversations (id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    sender_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    kind TEXT NOT NULL CHECK (kind IN ('text', 'image', 'file', 'system')),
    body TEXT NOT NULL DEFAULT '',
    mentions TEXT NOT NULL DEFAULT '[]',
    attachment_id INTEGER,
    client_msg_id TEXT,
    recalled_at TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (conversation_id, seq)
);

CREATE UNIQUE INDEX idx_chat_messages_client_msg ON chat_messages (conversation_id, sender_user_id, client_msg_id) WHERE client_msg_id IS NOT NULL;

CREATE TABLE file_attachments_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    file_object_id INTEGER NOT NULL REFERENCES file_objects (id) ON DELETE CASCADE,
    target_type TEXT NOT NULL CHECK (target_type IN ('project', 'work_item', 'comment', 'project_resource', 'draft', 'chat')),
    target_id INTEGER NOT NULL,
    created_by_user_id INTEGER REFERENCES users (id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    created_by_display_name_snapshot TEXT NOT NULL DEFAULT '',
    UNIQUE (file_object_id, target_type, target_id)
);

INSERT INTO file_attachments_new (
    id,
    file_object_id,
    target_type,
    target_id,
    created_by_user_id,
    created_at,
    created_by_display_name_snapshot
)
SELECT
    id,
    file_object_id,
    target_type,
    target_id,
    created_by_user_id,
    created_at,
    created_by_display_name_snapshot
FROM file_attachments;

-- 保留自增序列高水位，避免曾被删除的附件 id 被复用（正文按 id 引用附件）。
UPDATE sqlite_sequence
SET seq = MAX(
    seq,
    COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'file_attachments'), 0)
)
WHERE name = 'file_attachments_new';

INSERT INTO sqlite_sequence (name, seq)
SELECT 'file_attachments_new', seq
FROM sqlite_sequence
WHERE name = 'file_attachments'
  AND NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name = 'file_attachments_new');

DROP TABLE file_attachments;
ALTER TABLE file_attachments_new RENAME TO file_attachments;

CREATE INDEX idx_file_attachments_target ON file_attachments (target_type, target_id, created_at DESC);
