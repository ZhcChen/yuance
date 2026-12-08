import test from 'node:test';
import assert from 'node:assert/strict';

import { createBrowserEvents } from '../src/platform/browser/events.js';

test('browser events maps EventSource signals and closes the subscription', () => {
  const sources = [];
  class FakeEventSource {
    listeners = new Map();
    closed = false;
    onerror = null;
    constructor(url, options) {
      this.url = url;
      this.options = options;
      sources.push(this);
    }
    addEventListener(type, callback) { this.listeners.set(type, callback); }
    close() { this.closed = true; }
  }
  const values = [];
  const events = createBrowserEvents({ EventSourceImpl: FakeEventSource });
  assert.equal(events.supportsTopbarPolling, true);
  const close = events.openTopbarEvents({
    onEvent: (event) => values.push(event),
  });

  assert.equal(sources[0].url, '/api/v1/topbar/events');
  assert.deepEqual(sources[0].options, { withCredentials: true });
  sources[0].listeners.get('topbar')({ data: 'connected' });
  sources[0].listeners.get('topbar')({ data: 'refresh' });
  sources[0].listeners.get('release-version')({ data: 'v1.2.3' });
  assert.deepEqual(values, [
    { type: 'stream-connected', connectionId: 'topbar', sequence: 1 },
    { type: 'topbar-invalidated', connectionId: 'topbar', sequence: 2 },
    { type: 'release-version', connectionId: 'topbar', sequence: 3, version: 'v1.2.3' },
  ]);
  close();
  assert.equal(sources[0].closed, true);
});

test('browser events maps bounded work item discussion and typing signals', () => {
  const sources = [];
  class FakeEventSource {
    listeners = new Map();
    closed = false;
    onerror = null;
    constructor(url, options) { this.url = url; this.options = options; sources.push(this); }
    addEventListener(type, callback) { this.listeners.set(type, callback); }
    close() { this.closed = true; }
  }
  const values = [];
  const events = createBrowserEvents({ EventSourceImpl: FakeEventSource });
  assert.equal(events.supportsWorkItemTyping, true);
  const close = events.openWorkItemEvents('YCE-TASK-2', { onEvent: (event) => values.push(event) });

  assert.equal(sources[0].url, '/api/v1/work-items/YCE-TASK-2/events');
  sources[0].listeners.get('discussion-refresh')({ data: 'refresh' });
  sources[0].listeners.get('typing')({ data: JSON.stringify({ users: [{ user_id: 7, display_name: ' Alice ' }] }) });
  sources[0].listeners.get('typing')({ data: '{invalid' });
  assert.deepEqual(values, [
    { type: 'work-item-discussion-invalidated', itemKey: 'YCE-TASK-2', connectionId: 'work-item:YCE-TASK-2', sequence: 1 },
    { type: 'work-item-typing', itemKey: 'YCE-TASK-2', connectionId: 'work-item:YCE-TASK-2', sequence: 2, users: [{ userId: 7, displayName: 'Alice' }] },
  ]);
  close();
  assert.equal(sources[0].closed, true);
  assert.throws(() => events.openWorkItemEvents('../escape', { onEvent() {} }), /invalid/u);
});

test('聊天事件只接受已知类型与合法会话编号', async () => {
  const { parseChatEvent } = await import('../src/platform/browser/events.js');
  assert.deepEqual({ ...parseChatEvent('{"type":"message","conversation_id":3,"seq":9}') }, { type: 'message', conversationId: 3, seq: 9, username: '' });
  assert.equal(parseChatEvent('{"type":"resync"}')?.type, 'resync');
  assert.equal(parseChatEvent('{"type":"message"}'), null);
  assert.equal(parseChatEvent('{"type":"evil","conversation_id":3}'), null);
  assert.equal(parseChatEvent('not json'), null);
});
