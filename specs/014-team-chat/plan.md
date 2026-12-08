# 方案：团队聊天（私聊与群聊）

关联：`specs/014-team-chat/spec.md`；参考调研：`~/code/redcode-im`（会话统一模型、成员已读位置、附件先上传后引用、投递失败触发重连补拉；不照搬其按时间排序、逐条已读表、私聊无唯一约束等问题）。

## 架构总览

```text
浏览器 ──HTTP──> yuance-api ──SQLite（会话 / 成员 / 消息 / 已读，事务内分配序号）
   ▲                 │
   └──SSE（复用 /api/v1/topbar/events，新增 chat 事件）
                     │
                     └──> ChatBus ──> Valkey（发布订阅 yuance:rt、在线状态 TTL、发送限流）
                                 └─> 降级：进程内广播 / 进程内在线表 / 进程内限流
```

- 持久数据全部在 SQLite；Valkey 只保存可丢失的临时数据，不持久化、不备份。
- 实时推送复用每个标签页已有的那一条 SSE 连接，不新开 WebSocket；写操作走 HTTP。
- 单实例部署下 Valkey 发布订阅回到本进程再分发；为未来多实例保留同一路径。

## 数据模型（新迁移）

| 表 | 关键字段 | 约束 |
| --- | --- | --- |
| `chat_conversations` | `id`、`kind`（direct / group）、`name`、`owner_user_id`、`direct_key`（`小ID:大ID`，仅私聊）、`last_seq`、`last_message_at`、`status`（active / dissolved）、`created_by_user_id`、时间戳 | `UNIQUE(direct_key)`（部分索引，仅私聊）；索引 `last_message_at` |
| `chat_members` | `conversation_id`、`user_id`、`role`（owner / member）、`visible_from_seq`、`last_read_seq`、`last_mention_seq`、`left_at`、时间戳 | `UNIQUE(conversation_id, user_id)`；索引 `(user_id, left_at)` |
| `chat_messages` | `id`、`conversation_id`、`seq`、`sender_user_id`（系统消息为空）、`kind`（text / image / file / system）、`body`、`mentions`（JSON 用户 ID 数组）、`client_msg_id`、`recalled_at`、`created_at` | `UNIQUE(conversation_id, seq)`；`UNIQUE(conversation_id, sender_user_id, client_msg_id)`（部分索引） |
| 附件 | 复用 `file_attachments`：上传阶段目标类型 `chat_upload`（归属上传者与会话），发送时改绑到 `chat_message` | 访问按会话成员与 `visible_from_seq` 校验 |

- 序号：发送在 `BEGIN IMMEDIATE` 事务内 `UPDATE chat_conversations SET last_seq = last_seq + 1 ... RETURNING last_seq`，写消息；并发无重复无空洞。
- 幂等：同一发送者、会话、`client_msg_id` 重复提交返回已有消息。
- 未读：`last_seq − max(last_read_seq, visible_from_seq)`，再扣除自己发送的消息（按需统计）；系统消息不计。私聊“对方已读”= 对方 `last_read_seq ≥ 消息 seq`。
- 可见历史：重新入群时 `visible_from_seq = 当前 last_seq`；读取消息与附件时校验 `seq > visible_from_seq`；离开后保留到离开时刻的已读历史不再可见（会话从列表移除）。

## 接口（`/api/v1/chat/*`，仅浏览器会话，API Token 不开放）

| 方法与路径 | 说明 |
| --- | --- |
| `GET /chat/contacts?q=` | 通讯录：启用用户、在线状态 |
| `GET /chat/conversations` | 我的会话列表：最后一条消息摘要、未读数、@我、私聊对方信息 |
| `POST /chat/conversations/direct` | `{username}` → 取得或创建私聊 |
| `POST /chat/conversations/group` | `{name?, usernames[]}` → 建群 |
| `GET /chat/conversations/{id}` | 会话详情与成员 |
| `PATCH /chat/conversations/{id}` | 改群名（群主） |
| `POST /chat/conversations/{id}/members` | 拉人 |
| `DELETE /chat/conversations/{id}/members/{username}` | 移出（群主）；本人即退群 |
| `POST /chat/conversations/{id}/owner` | 转让群主 |
| `POST /chat/conversations/{id}/dissolve` | 解散（群主） |
| `GET /chat/conversations/{id}/messages?after_seq=&before_seq=&limit=` | 增量补拉 / 向前翻页 |
| `POST /chat/conversations/{id}/messages` | 发送 `{client_msg_id, kind, body, mentions[], attachment_id?}` |
| `POST /chat/conversations/{id}/messages/{seq}/recall` | 撤回（本人 2 分钟内） |
| `POST /chat/conversations/{id}/read` | `{seq}` 更新已读位置（单调递增） |
| 附件 | `POST /chat/conversations/{id}/uploads`、`upload-url`、`uploaded`、消息附件 `download-url` / `preview` |

SSE 事件 `chat`：`{type: message | recall | read | conversation | members | presence, conversation_id, seq?, ...}`；客户端收到后按序号补拉或局部更新。重连成功后对每个会话按 `after_seq` 补齐（会话列表返回 `last_seq` 用于对比）。

## 前端

- 路由 `/web/app/messages/chat`（消息中心下新标签“聊天”）与 `/web/app/messages/chat/{conversation_id}`；页面组件放在 `frontend/packages/app-shell/src/pages/chat-pages.jsx`，按需加载；聊天状态放在独立的 `useChat` 状态模块中，避免继续膨胀 `app.jsx`。
- 布局：左侧会话列表（搜索、未读、@我），中间消息流（按日期分组、发送中 / 失败重试、撤回提示、已读标记），右侧会话信息与成员管理；通讯录与建群为弹窗。
- 输入：纯文本输入框，Enter 发送、Shift+Enter 换行，@ 成员选择，粘贴 / 选择图片与文件。
- 顶栏与消息中心入口显示聊天未读总数（`/topbar/status` 增加 `chat_unread_count`）。

## Valkey 部署

- 仓库 `deploy/easy-deploy/production/valkey/compose.yaml`：服务 `valkey`，容器名 `yuance-valkey`，镜像固定版本；`--save "" --appendonly no --maxmemory 128mb --maxmemory-policy allkeys-lru --requirepass`；`mem_limit` 256m；`healthcheck: valkey-cli ping`；接入外部网络 `yuance`（`external: true`），不声明 `ports`。
- 服务器目录 `/srv/yuance/valkey/`（独立 `.env` 保存密码，0600）；API `.env` 增加 `YUANCE_VALKEY_URL=redis://:<密码>@yuance-valkey:6379/0`。
- 发布脚本：API 启动前确保 Valkey 已启动且健康（幂等 `docker compose up -d`），失败时中止发布；部署安全测试覆盖；Runbook 删除“不部署 Redis”，补充 Valkey 运维说明。
- 本地开发：`make dev-valkey` 用 `scripts/ops/local-docker.cjs` 启动本机容器，绑定 `127.0.0.1:33135`；不启动时 API 自动降级。

## 实施阶段

1. 数据模型与领域层：迁移、会话 / 成员 / 消息 / 已读领域函数、并发与幂等测试。
2. ChatBus：进程内实现 + Valkey 实现（`redis` crate，Context7 核对当前用法），在线状态与限流；降级测试。
3. HTTP 接口与 SSE 事件、权限与审计、附件。
4. 前端聊天页、通讯录、建群与群管理、未读角标、断线补齐。
5. Valkey 部署配置、发布脚本、Runbook、本地开发入口。
6. 验证、独立复核、部署与线上验证。

## 验证

- Rust 集成测试：私聊唯一（并发）、序号并发无重复无空洞、`client_msg_id` 幂等、未读与已读、可见历史、撤回时限、群管理权限矩阵、非成员访问消息 / 附件 / 事件被拒、限流 429、Valkey 不可用降级；Valkey 适配器测试在设置 `YUANCE_TEST_VALKEY_URL` 时运行。
- e2e：两个浏览器上下文私聊与群聊实时互发、未读角标、私聊已读、撤回、@ 提及、图片与文件、多标签页同步、断线重连补齐。
- 部署：部署安全测试新增 Valkey 步骤断言；上线前只读核查；正式环境验证容器健康、无宿主端口、聊天收发。
- 迁移与部署改动用只读子代理独立复核，结论写入 `docs/reviews/`。
