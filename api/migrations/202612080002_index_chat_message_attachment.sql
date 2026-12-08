-- 团队聊天：一个附件只能发送一次，并为按附件查找消息（发送前去重、签发下载地址）提供索引。
CREATE UNIQUE INDEX IF NOT EXISTS idx_chat_messages_attachment
    ON chat_messages(attachment_id)
    WHERE attachment_id IS NOT NULL;
