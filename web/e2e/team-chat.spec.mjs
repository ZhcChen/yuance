import { expect, test } from './support/fixtures.mjs';
import { csrfHeaders, ensureMemoryStorage } from './support/session.mjs';

// 团队聊天（specs/014-team-chat）：两个浏览器上下文分别登录，验证实时私聊、群聊、未读、已读、@、撤回、文件与重连补齐。

const PEER = { username: 'chat_peer', displayName: '聊天同事', password: 'ChatPeerPass2026!' };

async function loginAs(page, username, password, entryPath = '/web/app/messages/chat') {
  await page.goto(entryPath);
  await expect(page).toHaveURL(/\/web\/login/);
  await page.locator('input[name="username"]').fill(username);
  await page.locator('input[name="password"]').fill(password);
  await Promise.all([
    page.waitForURL((url) => !url.pathname.startsWith('/web/login')),
    page.getByRole('button', { name: '登录' }).click(),
  ]);
}

async function createPeer(adminPage) {
  const response = await adminPage.request.post('/api/v1/system/users', {
    headers: await csrfHeaders(adminPage),
    data: { username: PEER.username, display_name: PEER.displayName, email: '', mobile: '', password: PEER.password, role_code: 'member' },
  });
  expect(response.status(), await response.text()).toBeLessThan(300);
}

async function openPeerPage(browser, baseURL) {
  const context = await browser.newContext({ baseURL });
  const page = await context.newPage();
  await loginAs(page, PEER.username, PEER.password);
  return { context, page };
}

async function send(page, text) {
  const input = page.getByLabel('输入消息');
  await input.fill(text);
  await input.press('Enter');
}

test('私聊：通讯录发起、实时互发、未读角标与已读回执', async ({ page, browser, baseURL }) => {
  await loginAs(page, 'yuance_admin', 'Yuance@2026Dev!');
  await createPeer(page);
  const peer = await openPeerPage(browser, baseURL);

  await page.getByRole('button', { name: '通讯录' }).click();
  const contacts = page.getByRole('dialog', { name: '通讯录' });
  await contacts.getByLabel('搜索同事').fill('chat_peer');
  await contacts.getByRole('listitem').filter({ hasText: PEER.displayName }).getByRole('button', { name: '发消息' }).click();
  await expect(page).toHaveURL(/\/web\/app\/messages\/chat\/\d+$/u);
  await send(page, '你好，在吗？');
  await expect(page.getByRole('log', { name: '消息' })).toContainText('你好，在吗？');

  // 对方实时收到：会话列表出现并带未读，侧栏“聊天”角标。
  const peerList = peer.page.getByRole('complementary', { name: '会话列表' });
  await expect(peerList.getByRole('link', { name: /元策开发管理员/u })).toBeVisible({ timeout: 5000 });
  await expect(peerList.getByLabel('1 条未读')).toBeVisible();
  await expect(peer.page.getByRole('navigation', { name: '主导航' }).getByRole('link', { name: /聊天/u })).toContainText('1');

  await peerList.getByRole('link', { name: /元策开发管理员/u }).click();
  await expect(peer.page.getByRole('log', { name: '消息' })).toContainText('你好，在吗？');
  // 打开后未读清零，发送方看到“已读”。
  await expect(peerList.getByLabel('1 条未读')).toHaveCount(0);
  await expect(page.getByRole('log', { name: '消息' }).getByText('已读')).toBeVisible({ timeout: 5000 });

  await send(peer.page, '在的，请说');
  await expect(page.getByRole('log', { name: '消息' })).toContainText('在的，请说', { timeout: 5000 });
  await peer.context.close();
});

test('群聊：建群、@ 提及、撤回与文件消息', async ({ page, browser, baseURL }) => {
  await loginAs(page, 'yuance_admin', 'Yuance@2026Dev!');
  await createPeer(page);
  await ensureMemoryStorage(page);
  const peer = await openPeerPage(browser, baseURL);

  await page.getByRole('button', { name: '建群' }).click();
  const dialog = page.getByRole('dialog', { name: '建群' });
  await dialog.getByLabel('群名').fill('交付讨论组');
  await dialog.getByLabel('搜索成员').fill('chat_peer');
  await dialog.getByRole('checkbox').first().check();
  await dialog.getByRole('button', { name: /建群（1）/u }).click();
  await expect(page.getByRole('heading', { level: 2, name: '交付讨论组' })).toBeVisible();
  await expect(page.getByRole('log', { name: '消息' })).toContainText('创建了群聊');

  const input = page.getByLabel('输入消息');
  await input.fill('@聊天');
  await page.getByRole('option', { name: /@聊天同事/u }).click();
  await input.press('End');
  await input.type('看一下');
  await input.press('Enter');
  await expect(page.getByRole('log', { name: '消息' })).toContainText('@聊天同事 看一下');

  const peerList = peer.page.getByRole('complementary', { name: '会话列表' });
  const groupLink = peerList.getByRole('link', { name: /交付讨论组/u });
  await expect(groupLink).toContainText('有人@我', { timeout: 5000 });

  await send(page, '这条发错了');
  const log = page.getByRole('log', { name: '消息' });
  await log.locator('.chat-message.mine').filter({ hasText: '这条发错了' }).getByRole('button', { name: '撤回' }).click();
  await expect(log).toContainText('你撤回了一条消息');
  await groupLink.click();
  await expect(peer.page.getByRole('log', { name: '消息' })).toContainText('元策开发管理员撤回了一条消息', { timeout: 5000 });
  await expect(peer.page.getByRole('log', { name: '消息' })).not.toContainText('这条发错了');

  // 文件消息：选择文件后上传并发送，对方可见文件名。
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: '图片 / 文件' }).click();
  await (await chooser).setFiles({ name: 'plan.txt', mimeType: 'text/plain', buffer: Buffer.from('交付计划') });
  await expect(log.getByRole('button', { name: /plan\.txt/u })).toBeVisible({ timeout: 10000 });
  await expect(peer.page.getByRole('log', { name: '消息' }).getByRole('button', { name: /plan\.txt/u })).toBeVisible({ timeout: 5000 });
  await peer.context.close();
});

test('断网期间的消息在重连后自动补齐', async ({ page, browser, baseURL }) => {
  await loginAs(page, 'yuance_admin', 'Yuance@2026Dev!');
  await createPeer(page);
  const peer = await openPeerPage(browser, baseURL);
  const opened = await page.request.post('/api/v1/chat/conversations/direct', {
    headers: await csrfHeaders(page),
    data: { username: PEER.username },
  });
  const conversationId = (await opened.json()).data.conversation.id;
  await peer.page.goto(`/web/app/messages/chat/${conversationId}`);
  await expect(peer.page.getByRole('heading', { level: 2, name: '元策开发管理员' })).toBeVisible();

  await peer.context.setOffline(true);
  for (const text of ['离线期间第一条', '离线期间第二条']) {
    const response = await page.request.post(`/api/v1/chat/conversations/${conversationId}/messages`, {
      headers: await csrfHeaders(page),
      data: { client_msg_id: `off-${text.length}-${text.charCodeAt(5)}`, kind: 'text', body: text },
    });
    expect(response.status(), await response.text()).toBe(201);
  }
  await peer.context.setOffline(false);
  const peerLog = peer.page.getByRole('log', { name: '消息' });
  await expect(peerLog).toContainText('离线期间第一条', { timeout: 15000 });
  await expect(peerLog).toContainText('离线期间第二条');
  // 不重复。
  await expect(peerLog.getByText('离线期间第一条')).toHaveCount(1);
  await peer.context.close();
});

test('web 前缀下的聊天地址可直接打开与刷新', async ({ page }) => {
  await loginAs(page, 'yuance_admin', 'Yuance@2026Dev!', '/web/messages/chat');
  await expect(page).toHaveURL(/\/web\/messages\/chat$/u);
  await expect(page.getByRole('complementary', { name: '会话列表' })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('complementary', { name: '会话列表' })).toBeVisible();
});
