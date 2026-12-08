// @ts-check
/*
 * 团队聊天客户端（specs/014-team-chat）：会话、消息、已读、群管理与聊天附件。
 */

import { attachmentCreateRequestBody, attachmentFromPayload, attachmentSignedUrlFromPayload, signedUrlSuffix } from './work-items.js';

/** @typedef {import('./work-items.js').Attachment} Attachment */
/** @typedef {{ username: string, display_name: string, active: boolean, online: boolean }} ChatUser */
/**
 * @typedef {{
 *   id: number, conversation_id: number, seq: number, sender: ChatUser | null, kind: 'text' | 'image' | 'file' | 'system',
 *   body: string, mentions: string[], attachment: Attachment | null, recalled: boolean, created_at: string,
 * }} ChatMessage
 */
/**
 * @typedef {{
 *   id: number, kind: 'direct' | 'group', title: string, status: 'active' | 'dissolved', is_owner: boolean,
 *   last_seq: number, last_read_seq: number, last_message_at: string, unread_count: number, mentioned: boolean,
 *   member_count: number, peer: ChatUser | null, peer_last_read_seq: number | null, last_message: ChatMessage | null,
 * }} ChatConversation
 */
/** @typedef {{ username: string, display_name: string, role: 'owner' | 'member', active: boolean, online: boolean, last_read_seq: number }} ChatMember */
/** @typedef {{ conversation: ChatConversation, members: ChatMember[] }} ChatConversationDetail */
/** @typedef {{ clientMsgId: string, kind?: 'text' | 'image' | 'file', body?: string, mentions?: string[], attachmentId?: number | null }} ChatSendPayload */

/**
 * @typedef {object} ChatClient
 * @property {(q?: string) => Promise<ChatUser[]>} getChatContacts
 * @property {() => Promise<ChatConversation[]>} getChatConversations
 * @property {(username: string) => Promise<ChatConversationDetail>} openDirectChat
 * @property {(payload: { name?: string, usernames: string[] }) => Promise<ChatConversationDetail>} createGroupChat
 * @property {(conversationId: number) => Promise<ChatConversationDetail>} getChatConversation
 * @property {(conversationId: number, name: string) => Promise<ChatConversationDetail>} renameGroupChat
 * @property {(conversationId: number, usernames: string[]) => Promise<ChatConversationDetail>} addGroupChatMembers
 * @property {(conversationId: number, username: string) => Promise<void>} removeGroupChatMember
 * @property {(conversationId: number, username: string) => Promise<ChatConversationDetail>} transferGroupChatOwner
 * @property {(conversationId: number) => Promise<void>} dissolveGroupChat
 * @property {(conversationId: number, query?: { afterSeq?: number, beforeSeq?: number, limit?: number }) => Promise<ChatMessage[]>} getChatMessages
 * @property {(conversationId: number, payload: ChatSendPayload) => Promise<ChatMessage>} sendChatMessage
 * @property {(conversationId: number, seq: number) => Promise<void>} recallChatMessage
 * @property {(conversationId: number, seq: number) => Promise<{ last_read_seq: number }>} markChatRead
 * @property {(conversationId: number, payload: { originalFilename: string, contentType: string, byteSize: number, checksumSha256?: string }) => Promise<Attachment>} createChatUpload
 * @property {(attachmentId: number) => Promise<{ request: unknown, expires_in_seconds: number }>} getChatUploadUrl
 * @property {(attachmentId: number) => Promise<Attachment>} markChatUploaded
 * @property {(attachmentId: number) => Promise<{ request: unknown, expires_in_seconds: number }>} getChatAttachmentDownloadUrl
 */

/** @param {number} id */
function conversationPath(id) {
  if (!Number.isSafeInteger(id) || id < 1) throw new TypeError('会话编号无效');
  return `/api/v1/chat/conversations/${id}`;
}

/** @param {number} id */
function attachmentPath(id) {
  if (!Number.isSafeInteger(id) || id < 1) throw new TypeError('附件编号无效');
  return `/api/v1/chat/attachments/${id}`;
}

/** @param {any} message @returns {ChatMessage} */
function messageFromPayload(message) {
  return { ...message, attachment: message?.attachment ? attachmentFromPayload(message.attachment) : null };
}

/** @param {any} conversation @returns {ChatConversation} */
function conversationFromPayload(conversation) {
  return { ...conversation, last_message: conversation?.last_message ? messageFromPayload(conversation.last_message) : null };
}

/** @param {any} detail @returns {ChatConversationDetail} */
function detailFromPayload(detail) {
  return { conversation: conversationFromPayload(detail.conversation), members: Array.isArray(detail.members) ? detail.members : [] };
}

/**
 * @param {{ request: (url: string, options?: { method?: string, headers?: Record<string, string>, body?: string }) => Promise<any>, prepareWrite: () => Promise<void> }} dependencies
 * @returns {ChatClient}
 */
export function createChatClient({ request, prepareWrite }) {
  /** @param {string} url @param {string} method @param {unknown} [body] */
  async function write(url, method, body) {
    await prepareWrite();
    return request(url, body === undefined
      ? { method }
      : { method, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  }

  return {
    async getChatContacts(q = '') {
      const suffix = q.trim() ? `?q=${encodeURIComponent(q.trim())}` : '';
      return request(`/api/v1/chat/contacts${suffix}`);
    },
    async getChatConversations() {
      const items = await request('/api/v1/chat/conversations');
      return Array.isArray(items) ? items.map(conversationFromPayload) : [];
    },
    async openDirectChat(username) {
      return detailFromPayload(await write('/api/v1/chat/conversations/direct', 'POST', { username }));
    },
    async createGroupChat({ name = '', usernames }) {
      return detailFromPayload(await write('/api/v1/chat/conversations/group', 'POST', { name, usernames }));
    },
    async getChatConversation(conversationId) {
      return detailFromPayload(await request(conversationPath(conversationId)));
    },
    async renameGroupChat(conversationId, name) {
      return detailFromPayload(await write(conversationPath(conversationId), 'PATCH', { name }));
    },
    async addGroupChatMembers(conversationId, usernames) {
      return detailFromPayload(await write(`${conversationPath(conversationId)}/members`, 'POST', { usernames }));
    },
    async removeGroupChatMember(conversationId, username) {
      await write(`${conversationPath(conversationId)}/members/${encodeURIComponent(username)}`, 'DELETE');
    },
    async transferGroupChatOwner(conversationId, username) {
      return detailFromPayload(await write(`${conversationPath(conversationId)}/owner`, 'POST', { username }));
    },
    async dissolveGroupChat(conversationId) {
      await write(`${conversationPath(conversationId)}/dissolve`, 'POST');
    },
    async getChatMessages(conversationId, query = {}) {
      const params = new URLSearchParams();
      if (Number.isSafeInteger(query.afterSeq)) params.set('after_seq', String(query.afterSeq));
      if (Number.isSafeInteger(query.beforeSeq)) params.set('before_seq', String(query.beforeSeq));
      if (Number.isSafeInteger(query.limit)) params.set('limit', String(query.limit));
      const suffix = params.size ? `?${params.toString()}` : '';
      const items = await request(`${conversationPath(conversationId)}/messages${suffix}`);
      return Array.isArray(items) ? items.map(messageFromPayload) : [];
    },
    async sendChatMessage(conversationId, payload) {
      return messageFromPayload(await write(`${conversationPath(conversationId)}/messages`, 'POST', {
        client_msg_id: payload.clientMsgId,
        kind: payload.kind || 'text',
        body: payload.body || '',
        mentions: payload.mentions || [],
        attachment_id: payload.attachmentId ?? null,
      }));
    },
    async recallChatMessage(conversationId, seq) {
      await write(`${conversationPath(conversationId)}/messages/${seq}/recall`, 'POST');
    },
    async markChatRead(conversationId, seq) {
      return write(`${conversationPath(conversationId)}/read`, 'POST', { seq });
    },
    async createChatUpload(conversationId, payload) {
      return attachmentFromPayload(await write(`${conversationPath(conversationId)}/uploads`, 'POST', attachmentCreateRequestBody(payload)));
    },
    async getChatUploadUrl(attachmentId) {
      return attachmentSignedUrlFromPayload(await request(`${attachmentPath(attachmentId)}/upload-url${signedUrlSuffix({})}`));
    },
    async markChatUploaded(attachmentId) {
      return attachmentFromPayload(await write(`${attachmentPath(attachmentId)}/uploaded`, 'POST'));
    },
    async getChatAttachmentDownloadUrl(attachmentId) {
      return attachmentSignedUrlFromPayload(await request(`${attachmentPath(attachmentId)}/download-url${signedUrlSuffix({})}`));
    },
  };
}
