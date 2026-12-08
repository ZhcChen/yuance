// @ts-check
/* global setTimeout, clearTimeout, setInterval, clearInterval */
/*
 * 团队聊天页（specs/014-team-chat）：会话列表、消息流、输入框、通讯录、建群与群管理。
 * 状态自包含：会话与消息由本组件加载，实时事件经 `subscribeChatEvents` 到达后按序号补齐。
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AttachmentImage, Button, EmptyState, Feedback, Icon, Modal, TextInput } from '@yuance/frontend-ui';
import { buildChatPath, downloadChatAttachment, uploadChatAttachment } from '@yuance/frontend-app-core';
import { formatTimestamp } from '../app-helpers.jsx';
import { errorMessage } from '../errors.js';

/** @typedef {import('@yuance/frontend-api-client').ApiError} ApiError */

const RECALL_WINDOW_MS = 2 * 60 * 1000;
const PAGE_SIZE = 50;

/** 生成客户端消息编号（幂等）。 */
function createClientMsgId() {
  const random = Math.random().toString(36).slice(2, 10);
  return `c${Date.now().toString(36)}${random}`;
}

/** @param {unknown} error */
function messageOf(error) {
  return errorMessage(error instanceof Error ? error : new Error('操作失败。'));
}

/** @param {unknown} error */
function statusOf(error) {
  return error && typeof error === 'object' && 'status' in error ? Number(/** @type {any} */ (error).status) : 0;
}

/** @param {string} value */
function dateKey(value) {
  return String(value || '').slice(0, 10);
}

/** @param {any} message */
function messagePreview(message) {
  if (!message) return '暂无消息';
  if (message.recalled) return `${message.sender?.display_name || '有人'}撤回了一条消息`;
  if (message.kind === 'system') return message.body;
  const prefix = message.sender ? `${message.sender.display_name}：` : '';
  if (message.kind === 'image') return `${prefix}[图片]`;
  if (message.kind === 'file') return `${prefix}[文件] ${message.attachment?.filename || ''}`;
  return `${prefix}${message.body}`;
}

/** @param {any[]} current @param {any[]} incoming */
function mergeMessages(current, incoming) {
  const bySeq = new Map(current.map((message) => [message.seq, message]));
  for (const message of incoming) bySeq.set(message.seq, message);
  return [...bySeq.values()].sort((left, right) => left.seq - right.seq);
}

/**
 * @param {{
 *   api: any,
 *   fileService: any,
 *   user: { username: string, display_name: string } | null,
 *   owner: 'app' | 'web',
 *   conversationId: number,
 *   navigate(path: string, message?: string): void,
 *   subscribeChatEvents(listener: (event: { type: string, conversationId: number, seq: number, username: string }) => void): () => void,
 *   onStatus(message: string): void,
 *   runtime?: { scheduleFrame?: (callback: () => void) => unknown, isPageVisible?: () => boolean, subscribePageVisible?: (callback: () => void) => () => void },
 * }} props
 */
export function ChatPage({ api, fileService, user, owner, conversationId, navigate, subscribeChatEvents, onStatus, runtime = {} }) {
  const [conversations, setConversations] = useState(/** @type {any[]} */ ([]));
  const [listLoading, setListLoading] = useState(true);
  const [listError, setListError] = useState('');
  const [detail, setDetail] = useState(/** @type {any | null} */ (null));
  const [messages, setMessages] = useState(/** @type {any[]} */ ([]));
  const [pending, setPending] = useState(/** @type {Array<{ clientMsgId: string, body: string, kind: string, attachmentId?: number | null, mentions: string[], status: 'sending' | 'failed', error?: string }>} */ ([]));
  const [hasOlder, setHasOlder] = useState(false);
  const [conversationError, setConversationError] = useState('');
  const [draft, setDraft] = useState('');
  const [mentionQuery, setMentionQuery] = useState(/** @type {string | null} */ (null));
  const [mentioned, setMentioned] = useState(/** @type {Map<string, string>} */ (new Map()));
  const [uploading, setUploading] = useState(false);
  const [imageUrls, setImageUrls] = useState(/** @type {Record<number, string>} */ ({}));
  const [contactsOpen, setContactsOpen] = useState(false);
  const [groupOpen, setGroupOpen] = useState(false);
  const [addMembersOpen, setAddMembersOpen] = useState(false);
  const [infoOpen, setInfoOpen] = useState(false);
  const [listFilter, setListFilter] = useState('');
  const activeIdRef = useRef(conversationId);
  const messagesRef = useRef(messages);
  const streamRef = useRef(/** @type {HTMLDivElement | null} */ (null));
  const inputRef = useRef(/** @type {HTMLTextAreaElement | null} */ (null));
  /** 补拉或列表刷新失败（如网络中断）时置位，由定时器重试直到成功。 */
  const needsResyncRef = useRef(false);
  messagesRef.current = messages;
  activeIdRef.current = conversationId;

  const lastSeq = messages.length ? messages[messages.length - 1].seq : 0;

  const refreshConversations = useCallback(async () => {
    try {
      const items = await api.getChatConversations();
      setConversations(items);
      setListError('');
    } catch (error) {
      needsResyncRef.current = true;
      setListError(messageOf(error));
    } finally {
      setListLoading(false);
    }
  }, [api]);

  const markRead = useCallback(async (id, seq) => {
    // 标签页在后台时不标记已读，回到前台后再同步。
    if (!seq || runtime.isPageVisible?.() === false) return;
    try {
      await api.markChatRead(id, seq);
      setConversations((current) => current.map((item) => item.id === id ? { ...item, unread_count: 0, mentioned: false, last_read_seq: Math.max(item.last_read_seq, seq) } : item));
    } catch {
      // 已读同步失败不打扰用户，下次读取时再同步。
    }
  }, [api, runtime]);

  const refreshDetail = useCallback(async (id) => {
    try {
      const next = await api.getChatConversation(id);
      if (activeIdRef.current === id) setDetail(next);
    } catch (error) {
      if (activeIdRef.current !== id) return;
      if (statusOf(error) === 403 || statusOf(error) === 404) {
        setDetail(null);
        setMessages([]);
        setConversationError('你已不在该会话中。');
      }
    }
  }, [api]);

  const fetchNewer = useCallback(async (id) => {
    const after = messagesRef.current.length ? messagesRef.current[messagesRef.current.length - 1].seq : 0;
    try {
      let batch = await api.getChatMessages(id, { afterSeq: after, limit: 100 });
      let merged = batch;
      // 断线较久时连续补齐。
      while (batch.length === 100 && activeIdRef.current === id) {
        batch = await api.getChatMessages(id, { afterSeq: batch[batch.length - 1].seq, limit: 100 });
        merged = merged.concat(batch);
      }
      if (activeIdRef.current !== id || !merged.length) return;
      setMessages((current) => mergeMessages(current, merged));
      await markRead(id, merged[merged.length - 1].seq);
    } catch {
      // 收到事件但补拉失败（如网络中断）：标记后由定时器重试，避免漏消息。
      needsResyncRef.current = true;
    }
  }, [api, markRead]);

  // 打开会话：详情 + 最近一页消息。
  useEffect(() => {
    setDetail(null);
    setMessages([]);
    setPending([]);
    setConversationError('');
    setHasOlder(false);
    setDraft('');
    setMentioned(new Map());
    setInfoOpen(false);
    if (!conversationId) return undefined;
    let cancelled = false;
    (async () => {
      try {
        const [nextDetail, latest] = await Promise.all([
          api.getChatConversation(conversationId),
          api.getChatMessages(conversationId, { limit: PAGE_SIZE }),
        ]);
        if (cancelled) return;
        setDetail(nextDetail);
        setMessages(latest);
        setHasOlder(latest.length === PAGE_SIZE);
        if (latest.length) await markRead(conversationId, latest[latest.length - 1].seq);
      } catch (error) {
        if (!cancelled) setConversationError(messageOf(error));
      }
    })();
    return () => { cancelled = true; };
  }, [api, conversationId, markRead]);

  useEffect(() => { void refreshConversations(); }, [refreshConversations]);

  // 补拉失败后的重试：每 3 秒尝试一次，成功后停止。
  useEffect(() => {
    const timer = setInterval(() => {
      if (!needsResyncRef.current) return;
      needsResyncRef.current = false;
      void refreshConversations();
      if (activeIdRef.current) void fetchNewer(activeIdRef.current);
    }, 3000);
    return () => clearInterval(timer);
  }, [fetchNewer, refreshConversations]);

  // 实时事件。
  useEffect(() => subscribeChatEvents((event) => {
    const activeId = activeIdRef.current;
    if (event.type === 'resync') {
      void refreshConversations();
      if (activeId) {
        void refreshDetail(activeId);
        void fetchNewer(activeId);
      }
      return;
    }
    if (event.type === 'message') {
      if (event.conversationId === activeId) void fetchNewer(activeId);
      void refreshConversations();
      return;
    }
    if (event.type === 'recall') {
      if (event.conversationId === activeId) {
        void api.getChatMessages(activeId, { afterSeq: event.seq - 1, limit: 1 })
          .then((items) => { if (activeIdRef.current === activeId) setMessages((current) => mergeMessages(current, items)); })
          .catch(() => {});
      }
      void refreshConversations();
      return;
    }
    if (event.type === 'read') {
      if (event.conversationId === activeId && event.username !== user?.username) void refreshDetail(activeId);
      void refreshConversations();
      return;
    }
    if (event.type === 'conversation') {
      void refreshConversations();
      if (event.conversationId === activeId) {
        void refreshDetail(activeId);
        void fetchNewer(activeId);
      }
    }
  }), [api, fetchNewer, refreshConversations, refreshDetail, subscribeChatEvents, user?.username]);

  // 标签页重新可见时补齐已读。
  useEffect(() => {
    if (typeof runtime.subscribePageVisible !== 'function') return undefined;
    return runtime.subscribePageVisible(() => {
      if (activeIdRef.current && lastSeq) void markRead(activeIdRef.current, lastSeq);
    });
  }, [lastSeq, markRead, runtime]);

  // 新消息到达时滚动到底部。
  useEffect(() => {
    const element = streamRef.current;
    if (element) element.scrollTop = element.scrollHeight;
  }, [messages.length, pending.length]);

  // 图片消息：按需取得下载地址显示缩略图。
  useEffect(() => {
    for (const message of messages) {
      const attachment = message.attachment;
      if (message.kind !== 'image' || !attachment || imageUrls[attachment.id] !== undefined) continue;
      setImageUrls((current) => ({ ...current, [attachment.id]: '' }));
      api.getChatAttachmentDownloadUrl(attachment.id)
        .then((signed) => {
          const url = signed?.request?.url;
          if (typeof url === 'string') setImageUrls((current) => ({ ...current, [attachment.id]: url }));
        })
        .catch(() => {});
    }
  }, [api, messages, imageUrls]);

  const loadOlder = async () => {
    const id = conversationId;
    const first = messages[0]?.seq;
    if (!id || !first) return;
    try {
      const older = await api.getChatMessages(id, { beforeSeq: first, limit: PAGE_SIZE });
      if (activeIdRef.current !== id) return;
      setMessages((current) => mergeMessages(older, current));
      setHasOlder(older.length === PAGE_SIZE);
    } catch (error) {
      onStatus(messageOf(error));
    }
  };

  const sendPayload = async (item) => {
    const id = conversationId;
    setPending((current) => current.map((entry) => entry.clientMsgId === item.clientMsgId ? { ...entry, status: 'sending', error: '' } : entry));
    try {
      const sent = await api.sendChatMessage(id, { clientMsgId: item.clientMsgId, kind: item.kind, body: item.body, mentions: item.mentions, attachmentId: item.attachmentId });
      if (activeIdRef.current !== id) return;
      setMessages((current) => mergeMessages(current, [sent]));
      setPending((current) => current.filter((entry) => entry.clientMsgId !== item.clientMsgId));
      void refreshConversations();
    } catch (error) {
      setPending((current) => current.map((entry) => entry.clientMsgId === item.clientMsgId ? { ...entry, status: 'failed', error: messageOf(error) } : entry));
    }
  };

  const submitDraft = () => {
    const body = draft.trim();
    if (!body || !conversationId) return;
    const mentions = [...mentioned.entries()].filter(([, display]) => body.includes(`@${display}`)).map(([username]) => username);
    const item = { clientMsgId: createClientMsgId(), body, kind: 'text', mentions, attachmentId: null, status: /** @type {'sending'} */ ('sending') };
    setPending((current) => [...current, item]);
    setDraft('');
    setMentioned(new Map());
    setMentionQuery(null);
    void sendPayload(item);
  };

  const sendFile = async (selectFile) => {
    const id = conversationId;
    if (!id || uploading) return;
    setUploading(true);
    try {
      const file = await selectFile();
      if (!file) return;
      const kind = String(file.contentType || '').startsWith('image/') ? 'image' : 'file';
      let uploaded = null;
      await uploadChatAttachment({
        api,
        platform: fileService,
        conversationId: id,
        file,
        lifecycle: {
          isCurrent: () => activeIdRef.current === id,
          onStage: () => {},
          onCreated: () => {},
          onUploaded: (attachment) => { uploaded = attachment; },
        },
      });
      if (!uploaded || activeIdRef.current !== id) return;
      const item = { clientMsgId: createClientMsgId(), body: '', kind, mentions: [], attachmentId: /** @type {any} */ (uploaded).id, status: /** @type {'sending'} */ ('sending') };
      setPending((current) => [...current, item]);
      await sendPayload(item);
    } catch (error) {
      onStatus(`发送失败：${messageOf(error)}`);
    } finally {
      setUploading(false);
    }
  };

  const chooseAndSend = () => sendFile(() => fileService.files.chooseFile());

  /** @param {React.ClipboardEvent<HTMLTextAreaElement>} event */
  const onPaste = (event) => {
    const file = [...(event.clipboardData?.files || [])][0];
    if (!file || typeof fileService.selectPastedFile !== 'function') return;
    event.preventDefault();
    void sendFile(() => fileService.selectPastedFile(file));
  };

  const recall = async (seq) => {
    try {
      await api.recallChatMessage(conversationId, seq);
      const items = await api.getChatMessages(conversationId, { afterSeq: seq - 1, limit: 1 });
      setMessages((current) => mergeMessages(current, items));
    } catch (error) {
      onStatus(messageOf(error));
    }
  };

  const download = async (attachment) => {
    try {
      await downloadChatAttachment({ api, platform: fileService, attachmentId: attachment.id, suggestedFilename: attachment.filename, isCurrent: () => true });
    } catch (error) {
      onStatus(`下载失败：${messageOf(error)}`);
    }
  };

  const members = detail?.members || [];
  const conversation = detail?.conversation || conversations.find((item) => item.id === conversationId) || null;
  const isGroup = conversation?.kind === 'group';
  const dissolved = conversation?.status === 'dissolved';
  const peerInactive = conversation?.kind === 'direct' && conversation?.peer && !conversation.peer.active;
  const canPost = Boolean(conversation) && !dissolved && !peerInactive;
  const mentionCandidates = useMemo(() => {
    if (mentionQuery === null || !isGroup) return [];
    const query = mentionQuery.toLowerCase();
    return members
      .filter((member) => member.username !== user?.username)
      .filter((member) => !query || member.display_name.toLowerCase().includes(query) || member.username.toLowerCase().includes(query))
      .slice(0, 8);
  }, [isGroup, members, mentionQuery, user?.username]);

  /** @param {string} value */
  const onDraftChange = (value) => {
    setDraft(value);
    const caret = inputRef.current?.selectionStart ?? value.length;
    const match = value.slice(0, caret).match(/@([^\s@]{0,20})$/u);
    setMentionQuery(match ? match[1] : null);
  };

  const insertMention = (member) => {
    const element = inputRef.current;
    const caret = element?.selectionStart ?? draft.length;
    const before = draft.slice(0, caret).replace(/@([^\s@]{0,20})$/u, `@${member.display_name} `);
    const next = before + draft.slice(caret);
    setDraft(next);
    setMentionQuery(null);
    setMentioned((current) => new Map(current).set(member.username, member.display_name));
    const restoreCaret = () => { element?.focus(); element?.setSelectionRange(before.length, before.length); };
    if (runtime.scheduleFrame) runtime.scheduleFrame(restoreCaret);
    else setTimeout(restoreCaret, 0);
  };

  const filteredConversations = conversations.filter((item) => !listFilter.trim() || item.title.toLowerCase().includes(listFilter.trim().toLowerCase()));
  const peerReadSeq = conversation?.kind === 'direct' ? conversation?.peer_last_read_seq ?? detail?.conversation?.peer_last_read_seq ?? 0 : 0;

  const openDirect = async (username) => {
    try {
      const next = await api.openDirectChat(username);
      setContactsOpen(false);
      void refreshConversations();
      navigate(buildChatPath({ owner, conversationId: next.conversation.id }));
    } catch (error) {
      onStatus(messageOf(error));
    }
  };

  return (
    <section className="chat-page" aria-label="聊天">
      <aside className="chat-sidebar" aria-label="会话列表">
        <div className="chat-sidebar-head">
          <h1>聊天</h1>
          <div className="chat-sidebar-actions">
            <Button size="sm" variant="secondary" onClick={() => setContactsOpen(true)}>通讯录</Button>
            <Button size="sm" onClick={() => setGroupOpen(true)}>建群</Button>
          </div>
        </div>
        <div className="chat-sidebar-search"><TextInput aria-label="搜索会话" placeholder="搜索会话" value={listFilter} onChange={(event) => setListFilter(event.target.value)} /></div>
        {listError ? <Feedback tone="danger" title="会话列表加载失败">{listError}</Feedback> : null}
        <ul className="chat-conversation-list">
          {filteredConversations.map((item) => {
            const path = buildChatPath({ owner, conversationId: item.id });
            return (
              <li key={item.id}>
                <a
                  href={path}
                  className={`chat-conversation-item${item.id === conversationId ? ' active' : ''}`}
                  aria-current={item.id === conversationId ? 'page' : undefined}
                  onClick={(event) => { event.preventDefault(); navigate(path); }}
                >
                  <span className={`chat-avatar${item.kind === 'group' ? ' chat-avatar-group' : ''}`} aria-hidden="true">
                    {item.kind === 'group' ? <Icon name="users" /> : (item.title || '?').slice(0, 1)}
                    {item.kind === 'direct' && item.peer?.online ? <span className="chat-online-dot" /> : null}
                  </span>
                  <span className="chat-conversation-text">
                    <span className="chat-conversation-title">
                      <strong>{item.title}</strong>
                      {item.kind === 'group' ? <small>（{item.member_count}）</small> : null}
                      {item.status === 'dissolved' ? <small className="chat-muted">已解散</small> : null}
                    </span>
                    <span className="chat-conversation-preview">
                      {item.mentioned ? <em className="chat-mention-flag">[有人@我]</em> : null}
                      {messagePreview(item.last_message)}
                    </span>
                  </span>
                  <span className="chat-conversation-meta">
                    <small>{item.last_message ? formatTimestamp(item.last_message.created_at) : ''}</small>
                    {item.unread_count > 0 ? <span className="chat-unread" aria-label={`${item.unread_count} 条未读`}>{item.unread_count > 99 ? '99+' : item.unread_count}</span> : null}
                  </span>
                </a>
              </li>
            );
          })}
        </ul>
        {!listLoading && !conversations.length ? <EmptyState icon={<Icon name="message" />} title="还没有会话" description="从通讯录找人聊天，或拉一个群。" /> : null}
      </aside>

      <div className="chat-main">
        {!conversationId ? (
          <EmptyState icon={<Icon name="message" />} title="选择一个会话" description="左侧选择会话，或打开通讯录随时找到同事。" />
        ) : conversationError ? (
          <Feedback tone="danger" title="无法打开会话">{conversationError}</Feedback>
        ) : (
          <>
            <header className="chat-main-head">
              <div>
                <h2>{conversation?.title || '加载中…'}</h2>
                <small className="chat-muted">
                  {isGroup ? `${conversation?.member_count || members.length} 位成员` : conversation?.peer ? (conversation.peer.online ? '在线' : '离线') : ''}
                  {dissolved ? ' · 已解散' : ''}
                </small>
              </div>
              {isGroup ? <Button size="sm" variant="secondary" onClick={() => setInfoOpen((open) => !open)}>{infoOpen ? '收起' : '群信息'}</Button> : null}
            </header>
            <div className="chat-main-body">
              <div ref={streamRef} className="chat-stream" role="log" aria-live="polite" aria-label="消息">
                {hasOlder ? <div className="chat-older"><Button size="sm" variant="ghost" onClick={() => void loadOlder()}>加载更早的消息</Button></div> : null}
                {messages.map((message, index) => {
                  const showDate = index === 0 || dateKey(messages[index - 1].created_at) !== dateKey(message.created_at);
                  const mine = message.sender?.username === user?.username;
                  const canRecall = mine && !message.recalled && Date.now() - Date.parse(`${message.created_at.replace(' ', 'T')}Z`) < RECALL_WINDOW_MS;
                  return (
                    <React.Fragment key={message.seq}>
                      {showDate ? <div className="chat-date">{dateKey(message.created_at)}</div> : null}
                      {message.kind === 'system' ? (
                        <div className="chat-system">{message.body}</div>
                      ) : message.recalled ? (
                        <div className="chat-system">{mine ? '你' : message.sender?.display_name}撤回了一条消息</div>
                      ) : (
                        <div className={`chat-message${mine ? ' mine' : ''}`} data-seq={message.seq}>
                          {!mine ? <span className="chat-avatar chat-avatar-sm" aria-hidden="true">{(message.sender?.display_name || '?').slice(0, 1)}</span> : null}
                          <div className="chat-message-content">
                            {!mine && isGroup ? <div className="chat-message-sender">{message.sender?.display_name}</div> : null}
                            <div className="chat-bubble">
                              {message.kind === 'image' && message.attachment ? (
                                <button type="button" className="chat-image" onClick={() => void download(message.attachment)} aria-label={`下载图片 ${message.attachment.filename}`}>
                                  <AttachmentImage src={imageUrls[message.attachment.id] || ''} alt={message.attachment.filename} fit="contain" />
                                </button>
                              ) : message.kind === 'file' && message.attachment ? (
                                <button type="button" className="chat-file" onClick={() => void download(message.attachment)}>
                                  <Icon name="doc" /> <span>{message.attachment.filename}</span> <small>{Math.max(1, Math.round(message.attachment.byte_size / 1024))} KB</small>
                                </button>
                              ) : (
                                <span className="chat-text">{message.body}</span>
                              )}
                            </div>
                            <div className="chat-message-meta">
                              <small>{formatTimestamp(message.created_at)}</small>
                              {mine && conversation?.kind === 'direct' ? <small className={message.seq <= peerReadSeq ? 'chat-read' : 'chat-unread-mark'}>{message.seq <= peerReadSeq ? '已读' : '未读'}</small> : null}
                              {canRecall ? <button type="button" className="chat-link" onClick={() => void recall(message.seq)}>撤回</button> : null}
                            </div>
                          </div>
                        </div>
                      )}
                    </React.Fragment>
                  );
                })}
                {pending.map((item) => (
                  <div key={item.clientMsgId} className="chat-message mine pending">
                    <div className="chat-message-content">
                      <div className="chat-bubble"><span className="chat-text">{item.kind === 'text' ? item.body : item.kind === 'image' ? '[图片]' : '[文件]'}</span></div>
                      <div className="chat-message-meta">
                        {item.status === 'sending' ? <small>发送中…</small> : (
                          <>
                            <small className="chat-failed" role="alert">发送失败：{item.error}</small>
                            <button type="button" className="chat-link" onClick={() => void sendPayload(item)}>重试</button>
                            <button type="button" className="chat-link" onClick={() => setPending((current) => current.filter((entry) => entry.clientMsgId !== item.clientMsgId))}>删除</button>
                          </>
                        )}
                      </div>
                    </div>
                  </div>
                ))}
              </div>
              {infoOpen && isGroup ? (
                <GroupInfoPanel
                  api={api}
                  conversation={conversation}
                  members={members}
                  user={user}
                  onChanged={(next) => { if (next) setDetail(next); void refreshConversations(); }}
                  onLeft={() => { void refreshConversations(); navigate(buildChatPath({ owner })); }}
                  onAddMembers={() => setAddMembersOpen(true)}
                  onStatus={onStatus}
                />
              ) : null}
            </div>
            <footer className="chat-composer">
              {canPost ? (
                <>
                  {mentionCandidates.length ? (
                    <ul className="chat-mention-menu" role="listbox" aria-label="选择要提及的成员">
                      {mentionCandidates.map((member) => (
                        <li key={member.username}><button type="button" role="option" aria-selected="false" onMouseDown={(event) => { event.preventDefault(); insertMention(member); }}>@{member.display_name} <small>{member.username}</small></button></li>
                      ))}
                    </ul>
                  ) : null}
                  <textarea
                    ref={inputRef}
                    className="chat-input"
                    aria-label="输入消息"
                    placeholder={isGroup ? '输入消息，@ 提及成员，Enter 发送，Shift+Enter 换行' : '输入消息，Enter 发送，Shift+Enter 换行'}
                    value={draft}
                    maxLength={5000}
                    rows={3}
                    onChange={(event) => onDraftChange(event.target.value)}
                    onPaste={onPaste}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
                        event.preventDefault();
                        if (mentionCandidates.length && mentionQuery !== null) insertMention(mentionCandidates[0]);
                        else submitDraft();
                      } else if (event.key === 'Escape') {
                        setMentionQuery(null);
                      }
                    }}
                  />
                  <div className="chat-composer-actions">
                    <Button size="sm" variant="secondary" loading={uploading} onClick={() => void chooseAndSend()}>图片 / 文件</Button>
                    <Button size="sm" disabled={!draft.trim()} onClick={submitDraft}>发送</Button>
                  </div>
                </>
              ) : (
                <p className="chat-muted">{dissolved ? '群聊已解散，只能查看历史消息。' : peerInactive ? '对方账号已停用，不能发送消息。' : ''}</p>
              )}
            </footer>
          </>
        )}
      </div>

      <ContactsModal
        open={contactsOpen}
        api={api}
        title="通讯录"
        currentUsername={user?.username || ''}
        onClose={() => setContactsOpen(false)}
        onPick={(contact) => void openDirect(contact.username)}
        actionLabel="发消息"
      />
      <GroupCreateModal
        open={groupOpen}
        api={api}
        currentUsername={user?.username || ''}
        onClose={() => setGroupOpen(false)}
        onCreated={(next) => { setGroupOpen(false); void refreshConversations(); navigate(buildChatPath({ owner, conversationId: next.conversation.id })); }}
        onStatus={onStatus}
      />
      <MemberPickerModal
        open={addMembersOpen}
        api={api}
        title="邀请成员"
        excluded={new Set(members.map((member) => member.username))}
        submitLabel="邀请"
        onClose={() => setAddMembersOpen(false)}
        onSubmit={async (usernames) => {
          const next = await api.addGroupChatMembers(conversationId, usernames);
          setDetail(next);
          setAddMembersOpen(false);
          void refreshConversations();
        }}
      />
    </section>
  );
}

/** 通讯录：搜索全员并发起私聊。 */
function ContactsModal({ open, api, title, currentUsername, onClose, onPick, actionLabel }) {
  const [query, setQuery] = useState('');
  const [contacts, setContacts] = useState(/** @type {any[]} */ ([]));
  const [error, setError] = useState('');
  useEffect(() => {
    if (!open) return undefined;
    let cancelled = false;
    const timer = setTimeout(() => {
      api.getChatContacts(query)
        .then((items) => { if (!cancelled) { setContacts(items); setError(''); } })
        .catch((caught) => { if (!cancelled) setError(messageOf(caught)); });
    }, 150);
    return () => { cancelled = true; clearTimeout(timer); };
  }, [api, open, query]);
  return (
    <Modal open={open} title={title} onClose={onClose}>
      <TextInput aria-label="搜索同事" placeholder="按姓名或用户名搜索" value={query} data-autofocus onChange={(event) => setQuery(event.target.value)} />
      {error ? <Feedback tone="danger" title="通讯录加载失败">{error}</Feedback> : null}
      <ul className="chat-contact-list" aria-label="通讯录">
        {contacts.filter((contact) => contact.username !== currentUsername).map((contact) => (
          <li key={contact.username}>
            <span className="chat-avatar chat-avatar-sm" aria-hidden="true">{contact.display_name.slice(0, 1)}{contact.online ? <span className="chat-online-dot" /> : null}</span>
            <span className="chat-contact-name"><strong>{contact.display_name}</strong><small>{contact.username} · {contact.online ? '在线' : '离线'}</small></span>
            <Button size="sm" variant="secondary" onClick={() => onPick(contact)}>{actionLabel}</Button>
          </li>
        ))}
      </ul>
    </Modal>
  );
}

/** 多选成员（建群 / 邀请）。 */
/**
 * @param {{ open: boolean, api: any, title: string, excluded: Set<string>, submitLabel: string, onClose(): void, onSubmit(usernames: string[]): Promise<void>, children?: React.ReactNode }} props
 */
function MemberPickerModal({ open, api, title, excluded, submitLabel, onClose, onSubmit, children = null }) {
  const [query, setQuery] = useState('');
  const [contacts, setContacts] = useState(/** @type {any[]} */ ([]));
  const [selected, setSelected] = useState(/** @type {Map<string, string>} */ (new Map()));
  const [error, setError] = useState('');
  const [submitting, setSubmitting] = useState(false);
  useEffect(() => {
    if (!open) { setSelected(new Map()); setQuery(''); setError(''); return undefined; }
    let cancelled = false;
    const timer = setTimeout(() => {
      api.getChatContacts(query)
        .then((items) => { if (!cancelled) setContacts(items); })
        .catch((caught) => { if (!cancelled) setError(messageOf(caught)); });
    }, 150);
    return () => { cancelled = true; clearTimeout(timer); };
  }, [api, open, query]);
  const submit = async () => {
    if (!selected.size) { setError('请至少选择一位成员。'); return; }
    setSubmitting(true);
    try {
      await onSubmit([...selected.keys()]);
    } catch (caught) {
      setError(messageOf(caught));
    } finally {
      setSubmitting(false);
    }
  };
  return (
    <Modal open={open} title={title} dirty={selected.size > 0} onClose={() => { if (!submitting) onClose(); }} footer={<><Button variant="secondary" disabled={submitting} onClick={onClose}>取消</Button><Button loading={submitting} onClick={() => void submit()}>{submitLabel}（{selected.size}）</Button></>}>
      {children}
      <TextInput aria-label="搜索成员" placeholder="按姓名或用户名搜索" value={query} onChange={(event) => setQuery(event.target.value)} />
      {selected.size ? <p className="chat-selected">已选：{[...selected.values()].join('、')}</p> : null}
      {error ? <Feedback tone="danger" title="操作失败">{error}</Feedback> : null}
      <ul className="chat-contact-list" aria-label="可选成员">
        {contacts.filter((contact) => !excluded.has(contact.username)).map((contact) => (
          <li key={contact.username}>
            <label className="chat-pick">
              <input
                type="checkbox"
                checked={selected.has(contact.username)}
                onChange={(event) => setSelected((current) => {
                  const next = new Map(current);
                  if (event.target.checked) next.set(contact.username, contact.display_name);
                  else next.delete(contact.username);
                  return next;
                })}
              />
              <span className="chat-contact-name"><strong>{contact.display_name}</strong><small>{contact.username}</small></span>
            </label>
          </li>
        ))}
      </ul>
    </Modal>
  );
}

function GroupCreateModal({ open, api, currentUsername, onClose, onCreated, onStatus }) {
  const [name, setName] = useState('');
  useEffect(() => { if (!open) setName(''); }, [open]);
  return (
    <MemberPickerModal
      open={open}
      api={api}
      title="建群"
      excluded={new Set([currentUsername])}
      submitLabel="建群"
      onClose={onClose}
      onSubmit={async (usernames) => {
        const next = await api.createGroupChat({ name, usernames });
        onStatus('群聊已创建。');
        onCreated(next);
      }}
    >
      <TextInput aria-label="群名" placeholder="群名（可选，默认按成员生成）" maxLength={60} value={name} onChange={(event) => setName(event.target.value)} />
    </MemberPickerModal>
  );
}

function GroupInfoPanel({ api, conversation, members, user, onChanged, onLeft, onAddMembers, onStatus }) {
  const [name, setName] = useState(conversation?.title || '');
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(/** @type {null | { kind: 'leave' | 'dissolve' | 'remove' | 'transfer', username?: string, label: string }} */ (null));
  useEffect(() => { setName(conversation?.title || ''); }, [conversation?.title]);
  const isOwner = Boolean(conversation?.is_owner);
  const dissolved = conversation?.status === 'dissolved';
  const run = async (action) => {
    setBusy(true);
    try { await action(); } catch (error) { onStatus(messageOf(error)); } finally { setBusy(false); setConfirming(null); }
  };
  const confirm = async () => {
    if (!confirming) return;
    const id = conversation.id;
    if (confirming.kind === 'leave') await run(async () => { await api.removeGroupChatMember(id, user.username); onStatus('已退出群聊。'); onLeft(); });
    if (confirming.kind === 'dissolve') await run(async () => { await api.dissolveGroupChat(id); onStatus('群聊已解散。'); onChanged(await api.getChatConversation(id)); });
    if (confirming.kind === 'remove' && confirming.username) await run(async () => { await api.removeGroupChatMember(id, confirming.username); onChanged(await api.getChatConversation(id)); });
    if (confirming.kind === 'transfer' && confirming.username) await run(async () => { onChanged(await api.transferGroupChatOwner(id, confirming.username)); onStatus('群主已转让。'); });
  };
  return (
    <aside className="chat-info" aria-label="群信息">
      {isOwner && !dissolved ? (
        <form className="chat-info-rename" onSubmit={(event) => { event.preventDefault(); if (name.trim() && name.trim() !== conversation.title) void run(async () => onChanged(await api.renameGroupChat(conversation.id, name.trim()))); }}>
          <TextInput aria-label="群名" value={name} maxLength={60} onChange={(event) => setName(event.target.value)} />
          <Button size="sm" type="submit" variant="secondary" disabled={busy}>改名</Button>
        </form>
      ) : <h3>{conversation?.title}</h3>}
      <div className="chat-info-head"><strong>成员（{members.length}）</strong>{!dissolved ? <Button size="sm" variant="secondary" onClick={onAddMembers}>邀请</Button> : null}</div>
      <ul className="chat-member-list" aria-label="群成员">
        {members.map((member) => (
          <li key={member.username}>
            <span className="chat-avatar chat-avatar-sm" aria-hidden="true">{member.display_name.slice(0, 1)}{member.online ? <span className="chat-online-dot" /> : null}</span>
            <span className="chat-contact-name"><strong>{member.display_name}</strong><small>{member.role === 'owner' ? '群主' : member.username}</small></span>
            {isOwner && !dissolved && member.username !== user?.username ? (
              <span className="chat-member-actions">
                <button type="button" className="chat-link" onClick={() => setConfirming({ kind: 'transfer', username: member.username, label: `把群主转让给 ${member.display_name}？` })}>转让</button>
                <button type="button" className="chat-link" onClick={() => setConfirming({ kind: 'remove', username: member.username, label: `把 ${member.display_name} 移出群聊？` })}>移出</button>
              </span>
            ) : null}
          </li>
        ))}
      </ul>
      {!dissolved ? (
        <div className="chat-info-actions">
          {isOwner && members.length > 1
            ? <Button size="sm" variant="danger" onClick={() => setConfirming({ kind: 'dissolve', label: '解散后成员不能再发消息，确定解散？' })}>解散群聊</Button>
            : <Button size="sm" variant="secondary" onClick={() => setConfirming({ kind: 'leave', label: isOwner ? '你是唯一成员，退出即解散群聊，确定？' : '确定退出群聊？' })}>退出群聊</Button>}
        </div>
      ) : null}
      {confirming ? (
        <div className="chat-confirm" role="alertdialog" aria-label="确认操作">
          <span>{confirming.label}</span>
          <span><Button size="sm" variant="secondary" onClick={() => setConfirming(null)}>取消</Button><Button size="sm" variant={confirming.kind === 'transfer' ? 'primary' : 'danger'} loading={busy} onClick={() => void confirm()}>确定</Button></span>
        </div>
      ) : null}
    </aside>
  );
}
