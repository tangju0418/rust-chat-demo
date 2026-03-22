# AI 网页聊天 Demo 实现规划（豆包式交互）

目标：单仓库内同时包含后端与前端页面，支持新建会话、左侧会话列表（**标题由后端对首条用户消息再调一次 LLM 生成**）、点选查看历史并续聊、列表项右键删除；数据库采用 **SQLite + sqlx**，无需单独安装数据库服务。

---

## 1. 总体架构

| 层级 | 建议 | 说明 |
|------|------|------|
| HTTP 服务 | Axum（沿用现有栈） | 静态资源 + JSON API；**首版对话与上游均为非流式**，SSE 留作后续 |
| 数据访问 | sqlx + SQLite | 文件库（如 `data/app.db`），迁移可用 `sqlx-cli migrate` 或手写迁移在启动时执行 |
| 前端 | 静态资源由 Axum `ServeDir` 提供 | 见下文「前端交付方式」 |
| 大模型 | 服务端 **转发** 上游 LLM | 见下文「后端与 LLM」 |

**后端与 LLM（转发关系）：**

- 后端处理对话、生成标题时的 **AI 请求，本质上就是代客户端转发** 至上游 **`{LLM_API_BASE}/v1/chat/completions`**（OpenAI 兼容）：**首版**固定 **`"stream": false`**、`Accept: application/json`，请求/响应字段与 **§11** 参考 curl 及上游 JSON 一致；Rust 用 `reqwest` 发 JSON、反序列化整包响应即可。
- **区别**：Token **只放在服务端环境变量**，浏览器 **不直连** LLM；后端在收到上游响应后 **再** 落库、组装自家 `/api/chat` 等 JSON。
- 不在此重复实现模型推理；本服务承担 **鉴权隔离、会话与消息持久化**；浏览器侧首版 **不** 做 SSE。

**本方案确定采用的前端交付方式（Demo 成本低）：**

- 构建产物放在 **`static/`**（手写页面）或 **`web/dist/`**（经前端工具构建），由 Axum **`ServeDir`** 挂载；**运行时不需要独立 Node 进程**。
- 日常开发：**`cargo run` + 浏览器** 即可联调；若引入 Vite 等，仅在 **`pnpm build`**（或等价命令）时生成静态文件到上述目录，不单独起前端 dev server（可选：Vite dev + 代理 API，非必须）。
- 全栈 Rust 前端（Leptos/Yew 等）不在本 Demo 范围内。

---

## 2. 功能拆解与交互细节

### 2.1 新建聊天与会话识别（不传 id / 传 id）

- **不预先创建空会话**：前端不在「新对话」时单独申请 `session_id`。
- **统一走「发消息」接口**：请求体里 **`session_id` 缺省、为 `null` 或不传** → 后端视为 **新建会话**：创建 `sessions` 行、写入本条 user 消息、再调 LLM 生成回复并落库，响应中返回 **`session_id`**，前端从此缓存该 id 供后续同会话发送。
- 请求体里 **带有已有 `session_id`** → 后端视为 **在既有会话中续聊**：须校验会话存在；**不存在或已删** → **HTTP 404**，body 为 `{ "error": "..." }`（前端可清空本地 id 或提示）。
- **上游 LLM 失败**（超时、非 2xx、解析失败等）：**已写入的本条 user 消息保留**，**不** 写入 assistant 占位；向客户端返回 **5xx** + `{ "error": "..." }`，**前端可重试**（避免重复插入同一条 user 时需约定：重试是否用同一条 content——首版可简单允许用户再次点击发送产生第二条 user，或后续加 client_message_id 去重）。
- 点击侧栏「新对话」时：前端 **清空当前 `session_id`**，右侧清空消息区；用户发送第一条消息时再按上规则由后端分配 id。

### 2.2 标题生成（固定：后端再请求一次 LLM）

- **新建会话的首条用户消息**处理流程中，在写入 user 内容之后、（或与对话 LLM 并行/串行按实现选择）**再转发一次**上游 Chat Completions，专用作 **会话标题**：例如 system 提示「根据用户第一句话生成不超过 20 字的列表标题，无引号、无多余标点」，将模型输出写入 `sessions.title`；请求体同样 **`stream: false`**，从 `choices[0].message.content` 取文本。
- **本方案固定采用上述「第二次 LLM 调用」生成标题**，不使用纯截断代替；若标题接口失败，可降级为临时标题（如「新对话」）并允许后续手动刷新标题（可选，非首版必须）。
- 同一会话从第二条消息起 **不再** 为改标题而调用该摘要 LLM（除非产品后续要求「重命名」）。

### 2.2.1 系统提示词与模型（首版约定）

- **系统提示词**：具体文案实现编码时再定；产品定位为 **通用聊天助手**（可先用简短 system + user 拼进 `messages`）。
- **模型**：首版 **固定** 使用 **`gpt-4o-mini`**（与上游示例一致）；可不单独做可配置项，或环境变量默认写死为该值。

### 2.3 左侧列表

- 数据源：`GET /api/sessions`，按 `updated_at` 降序，**最多返回 20 条**（侧栏只展示最近 20 个会话）。
- 每项展示：`title`、`相对时间`（可选）。
- 当前选中会话高亮。

### 2.4 点选会话

- `GET /api/sessions/:id/messages` 返回该会话下消息：**最多 10 条**，取 **时间上最近** 的 10 条，按 **`created_at` 升序** 返回（便于气泡从下往上阅读）。若会话不存在：**404** + `{ "error": "..." }`。
- 前端渲染气泡区；将当前 `session_id` 设为所点项 id，后续发送消息时在 **`POST /api/chat`** 中带该 id，即进入续聊分支（见 2.1）。

### 2.5 续聊

- 与 **2.1** 一致：续聊时 **`POST /api/chat`** 携带 **已有 `session_id`** 与用户文本；后端写入 user 消息，从 DB 取该会话 **最近 10 条** 消息组装 `messages` **转发**上游（与 **§11** 一致），将返回的 assistant 正文写入库，更新 `sessions.updated_at`。
- **首版不做流式**：上游 `stream: false`，自家 API 一次性返回完整 `reply`；后续若要做豆包式打字机，再引入 SSE（见 **§11.5**）。

### 2.6 右键删除

- 前端：`contextmenu` 阻止默认菜单，弹出确认后 `DELETE /api/sessions/:id`。
- 后端：删除会话及关联消息（SQLite 外键 `ON DELETE CASCADE` 或应用层先删子表）。

---

## 3. 数据模型（SQLite）

### 3.1 表 `sessions`

| 字段 | 类型 | 说明 |
|------|------|------|
| id | TEXT (UUID) | 主键 |
| title | TEXT | 列表展示 |
| created_at | INTEGER 或 TEXT | Unix 毫秒或 RFC3339 |
| updated_at | 同上 | 排序与「最近」 |

索引：`updated_at DESC` 查询优化。

### 3.2 表 `messages`

| 字段 | 类型 | 说明 |
|------|------|------|
| id | INTEGER 自增或 TEXT UUID | 主键 |
| session_id | TEXT | 外键 → sessions.id |
| role | TEXT | `user` / `assistant` / `system`（system 可选，用于隐藏系统提示） |
| content | TEXT | 纯文本；若未来有多模态再扩展 |
| created_at | 同上 | 排序 |

外键：`FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE`。

### 3.3 sqlx 使用要点

- 连接串：`sqlite:data/app.db?mode=rwc`，确保目录存在。
- 启动时执行迁移（`sqlx::migrate!` 或手动 `CREATE TABLE IF NOT EXISTS`）。
- 所有 DB 操作用 `sqlx::query_as!` / `QueryBuilder` 参数绑定，避免拼接 SQL。

---

## 4. API 草案（REST）

| 方法 | 路径 | 作用 |
|------|------|------|
| GET | `/api/sessions` | 左侧列表：**最多 20 条**，`title`、`id`、`updated_at` 等，按 `updated_at` 降序 |
| GET | `/api/sessions/:id/messages` | **最多 10 条**消息，最近 10 条、`created_at` 升序；无此会话 **404** |
| POST | `/api/chat` | **统一发消息**（唯一路径名，已定稿） |
| DELETE | `/api/sessions/:id` | 右键删除会话及关联消息 |

说明：**不再**依赖单独的 `POST /api/sessions` 创建空会话；会话生命周期由「首次带内容的 `POST /api/chat`」创建。

错误：统一 JSON `{ "error": "..." }`。**非法/不存在 `session_id`** → **404**；**上游 LLM 失败** → **5xx**（见 **2.1**）。

### 4.1 `POST /api/chat` JSON 约定

**请求** `ChatRequest`：

| 字段 | 类型 | 必填 | 说明 |
|------|------|------|------|
| `content` | string | 是 | 用户输入 |
| `session_id` | string / null | 否 | 缺省、`null` 或不传 → 新建会话；有值 → 续聊 |

**响应** `ChatResponse`（首版非流式）：

| 字段 | 类型 | 说明 |
|------|------|------|
| `session_id` | string | 当前会话 id |
| `reply` | string | 本轮助手正文（来自上游 `choices[0].message.content`） |
| `title` | string，可选 | 新建会话且标题已写入时返回，便于侧栏立即展示 |

字段名实现时可与上述完全一致，便于前后端对齐。

---

## 5. 前端页面结构（建议）

- **布局**：左侧固定宽度栏（会话列表 + 底部「新对话」）；右侧主区（消息列表 + 底部输入框 + 发送）。
- **仅调自家后端**：页面只请求同源 **`/api/*`**，**不** 再直连 `LLM_API_BASE`；AI 能力全部由后端 **转发上游** 提供。
- **状态**：当前 `sessionId`、`messages[]`、`sessions[]`；可用少量原生 JS 或极轻状态管理。
- **右键菜单**：小型绝对定位 `div`，项「删除」；点击外部关闭。
- **加载态**：发送中禁用按钮、列表 skeleton 可选。

无需与豆包像素级一致，结构一致即可。

### 5.1 前端静态页 Todo（按实现拆解）

1. **静态资源入口**
   - 新建 `static/index.html`、`static/app.js`、`static/style.css`。
   - 在 `web.rs` 挂载静态目录，并让 `GET /` 返回聊天页。

2. **页面骨架**
   - 左侧栏：顶部「新建会话」按钮、搜索框占位、历史会话列表、底部设置区占位。
   - 右侧主区：当前会话标题、消息列表、底部输入框和发送按钮。
   - 视觉以参考截图为准，优先保证布局、留白、消息气泡方向与交互结构一致。

3. **会话列表联调**
   - 页面启动时调用 `GET /api/sessions`。
   - 渲染最近 20 条会话，展示 `title` 与时间。
   - 点击某一项后调用 `GET /api/sessions/{id}/messages`，把历史消息渲染到右侧。
   - 当前选中会话高亮。

4. **新建会话交互**
   - 打开网页时，如果url中没有session_id,默认显示新建对话。
   - 如果选中左侧目录某个对话，将对应的seesion_id放入url中，来达到刷新页面，仍然保存目录的选中状态
   - session_id获取的数据为空时，提示对话不存在，然后显示默认的新建对话，去掉url中的session_id
   - 点击「新建会话」时，不预创建会话。
   - 仅清空右侧消息区，并把当前 `sessionId` 置空。
   - 用户发送第一条消息时，不带 `session_id` header，由后端创建会话。

5. **发送消息交互**
   - 请求 `POST /api/chat`，body 保持 OpenAI 兼容格式：`model`、`messages`、`stream`。
   - 若已有会话，则在请求头带 **`session_id`**；若无会话则不带。
   - 收到响应后，从返回 body 顶层取 `session_id`，保存为当前会话 id。
   - 从返回 body 的 `choices[0].message.content` 渲染 assistant 气泡。
   - 默认带上最后5条消息，作为历史记录

6. **续聊逻辑**
   - 同一会话继续发送消息时，始终带当前 `session_id` header。
   - 每次收到响应后，更新右侧消息列表，并刷新左侧列表顺序。

7. **删除会话**
   - 给会话项加右键菜单，点击删除时调用 `DELETE /api/sessions/{id}`。
   - 删除成功后，从左侧列表移除；若删的是当前会话，则清空右侧区域。

8. **异常与空态**
   - `/api/chat` 返回 4xx/5xx 时展示错误提示。
   - 没有会话时显示欢迎态。
   - 列表为空、消息为空、发送中状态都提供最小反馈。

### 5.2 前端实现步骤（推荐顺序）

1. **先挂静态目录与入口页**
   - 先让 `GET /` 可以打开 `static/index.html`。
   - 页面哪怕只有一个占位标题，也先确认浏览器能打开。

2. **完成页面骨架与基础样式**
   - 先做左右布局、输入区和消息滚动区。
   - 先不接 API，只用假数据占位，确认页面结构接近截图。

3. **接入会话列表**
   - 用 `GET /api/sessions` 渲染左侧。
   - 点击列表项后调用 `GET /api/sessions/{id}/messages`，打通右侧历史记录展示。

4. **接入发送消息**
   - 点击发送时组装 `POST /api/chat` 请求。
   - 新会话不带 `session_id` header，续聊带 `session_id` header。
   - 响应到达后，把 user 与 assistant 两条消息补到右侧对话区。

5. **补齐会话切换与标题更新**
   - 从返回 body 顶层读取 `session_id`、`session_title`。
   - 新建会话成功后，刷新左侧列表并自动选中当前会话。

6. **补齐删除交互**
   - 增加右键菜单或更多按钮，调用删除接口并刷新列表。

7. **补齐细节体验**
   - 回车发送、发送中禁用按钮、滚动到底部、错误提示、空态提示。
   - 这一步再统一颜色、阴影、边距与气泡样式。

---

## 6. 目录与模块规划（贴合现有 `chat_demo` 风格）

在现有 `rest/`、`schema/`、`web.rs` 基础上扩展（实现阶段参考，非当前必须落盘结构）：

```
src/
  main.rs              # 启动：DB 池、迁移、监听端口
  web.rs               # Router：merge API + 静态目录
  rest/
    mod.rs             # merge sessions, messages, ...
    session.rs         # 会话 CRUD 路由
    chat.rs            # 发消息 / 调模型
  schema/
    session.rs         # SessionDto 等
    message.rs         # MessageDto, ChatRequest { session_id?, content }, ChatResponse ...
  infra/
    db.rs              # SqlitePool 初始化、迁移
    llm.rs             # 转发上游 /v1/chat/completions（可 mock）
  config/
    mod.rs             # 从 env 读 DATABASE_URL、LLM_API_BASE、LLM_API_KEY、超时等
```

静态前端：

```
static/                # 或 web/dist/
  index.html
  app.js
  style.css
```

`.gitignore` 增加 `data/*.db`（若不想提交本地库）。

---

## 7. 配置与环境变量（建议）

| 变量 | 说明 |
|------|------|
| `DATABASE_URL` | 默认 `sqlite:data/app.db` |
| `LLM_API_BASE` | 上游根地址，**示例**：`http://openai-proxy.brain.loocaa.com`（实现时拼 `/v1/chat/completions`，**勿**把完整 URL 写死分散在多文件） |
| `LLM_API_KEY` | Bearer Token，**仅环境变量**，**禁止**写入源码、文档示例、curl 样例；泄露须轮换 |
| `LLM_MODEL` | 首版可省略：代码 **固定** `gpt-4o-mini`；若保留变量则默认同为该值 |
| `LLM_TIMEOUT_SEC` | 单轮上游请求超时（秒），如 `120` |
| `LISTEN_ADDR` | 默认 `0.0.0.0:3000` |

Demo 可无密钥走 **mock 回复**（固定字符串），便于无网/无 key 验收 UI。

---

## 8. 实现顺序（推荐步骤）

1. **依赖与 DB**：`Cargo.toml` 增加 `sqlx`（features：`runtime-tokio`、`sqlite`、`migrate`）、`uuid`、`tower-http` 的 `fs`（静态文件）、**`reqwest`**（features：`json`；**首版无需 `stream`**）、`serde_json` 等；实现 `infra/db` 与迁移建表。

2. **上游 AI 调用封装（`infra/llm.rs`，与业务路由解耦）**  
   本步专门落地 **对网关的 HTTP 调用**（文档 **§11**），不依赖会话表是否已接好。建议对外暴露例如 **`chat_completion(messages) -> Result<String, LlmError>`**（返回助手正文），内部完成：
   - **请求**：`POST {LLM_API_BASE}/v1/chat/completions`（`LLM_API_BASE` 无尾斜杠，与路径拼接）。
   - **Header**：`Authorization: Bearer {LLM_API_KEY}`，`Content-Type: application/json`，`Accept: application/json`。
   - **Body**：`{ "model": "gpt-4o-mini", "messages": [...], "stream": false }`（`messages` 为 OpenAI 形状 `role` + `content`）。
   - **响应**：解析 JSON，读取 **`choices[0].message.content`**；HTTP 非 2xx、超时、缺字段 → 返回错误供上层映射 **5xx**。
   - **开发与测试**：无密钥时可 **mock**（直接返回固定字符串，不发起 HTTP）；有密钥时可写 **`#[tokio::test]`** 或临时 `examples/` 只对这一函数打真实网关，确认与 **§11.1** curl 行为一致。  
   **说明**：这里的「API」指 **调用 brain 代理上的 OpenAI 兼容接口**，不是 Axum 对外暴露的路由；业务里的 **对话**、**生成标题** 各调用本封装一次即可。

3. **会话只读与删除（Axum 对外 API）**：`GET /api/sessions`（limit 20）、`GET /api/sessions/:id/messages`（limit 10）、`DELETE /api/sessions/:id`。

4. **`POST /api/chat`（Axum）**：无 `session_id` 时建会话 + 写 user + **调用第 2 步**写 assistant；首条路径内 **再调用第 2 步** 写 `title`；有 `session_id` 时 **404** 校验后续聊；上游失败 **5xx**、保留 user（见 **2.1**）。**不再**在本步内手写 `reqwest` 细节，一律走 **`infra/llm`**。

5. **静态页**：按 **5.1 Todo** 与 **5.2 实现步骤** 落地三栏布局、会话列表、消息区和输入区；新对话清空 `sessionId`；浏览器只调 **`/api/*`**，**不**直连网关。

6. **（后续）SSE 流式**：上游 `stream: true` + 浏览器分块；当前文档范围外（需扩展第 2 步流式读取）。

7. **（可选）`cargo-watch`**：改善开发体验（与功能无关）。

---

## 9. 风险与注意点

- **SQLite 并发**：写多读少场景可接受；高并发需 WAL、连接池大小限制。
- **上下文长度**：首版从 DB 取该会话 **最近 10 条** 拼进上游 `messages`（与 **2.4**、**2.5** 一致）；后续再按需加分页或 token 截断。
- **安全**：若公网部署，需鉴权、限流、CORS 白名单；Demo 内网可简化。
- **密钥**：切勿把 `LLM_API_KEY` 写进仓库；仅服务器环境变量。

---

## 10. 验收清单

- [ ] 侧栏 **`GET /api/sessions` 最多 20 条**；点进会话 **`GET .../messages` 最多展示 10 条**（最近、时间升序）。
- [ ] 仅通过 **`POST /api/chat`** 发消息；不传 `session_id` 创建会话，**标题经第二次上游调用**写入；传合法 id 续聊。
- [ ] 非法 `session_id` → **404** + `{ "error": "..." }`。
- [ ] 上游失败 → **5xx**，库中保留本轮 **user**，无 assistant，前端可重试。
- [ ] 同一会话多轮持久化；删除后会话与消息一并消失。
- [ ] 单进程 `cargo run` + 浏览器完成全流程；上游为 **§11** 非流式转发，`model` 为 **`gpt-4o-mini`**。

---

## 11. 上游 LLM：参考 curl、响应字段与 Rust 转发（首版非流式）

**后端 AI = 转发** 至本环境 OpenAI 兼容网关，与下列请求 **同路径、同 Header 语义、同 JSON 字段**；**首版**仅使用 **`stream: false`** + **`Accept: application/json`**，从 **`choices[0].message.content`** 取助手正文。

### 11.1 参考 curl（Bearer 须替换为环境变量，勿提交真实密钥）

下列与 Apifox 样例一致，**仅将 `Authorization` 换成本地 `$LLM_API_KEY` 或占位**，不得把真实 Token 写入仓库或本文档历史版本。

```bash
curl --location --request POST 'http://openai-proxy.brain.loocaa.com/v1/chat/completions' \
  --header 'Accept: application/json' \
  --header 'Content-Type: application/json' \
  --header 'Authorization: Bearer <LLM_API_KEY>' \
  --data-raw '{
  "model": "gpt-4o-mini",
  "messages": [
    {
      "role": "user",
      "content": "你是谁"
    }
  ],
  "stream": false
}'
```

说明：`User-Agent` / `Host` / `Connection` 等可由 `reqwest` 默认行为代劳，**不必**强行与 curl 逐字一致；**必须**一致的是 **URL**、**Authorization**、**Content-Type**、**Accept**、**body 内 `model` / `messages` / `stream`**。

### 11.2 上游响应 JSON（实现需解析的字段）

首版至少解析：**`choices[0].message.content`**（string）作为助手回复写入库并映射为自家 `reply`。其余字段可按需忽略或记录日志。

示例结构（字段以实际上游为准，可能增减）：

```json
{
  "id": "chatcmpl-...",
  "object": "chat.completion",
  "created": 1774158491,
  "model": "gpt-4o-mini-2024-07-18",
  "choices": [
    {
      "index": 0,
      "message": {
        "role": "assistant",
        "content": "……",
        "refusal": null,
        "annotations": []
      },
      "logprobs": null,
      "finish_reason": "stop"
    }
  ],
  "usage": {
    "prompt_tokens": 9,
    "completion_tokens": 29,
    "total_tokens": 38
  }
}
```

对话与 **标题生成** 两次转发均使用 **同一** `model: "gpt-4o-mini"` 与 **`stream: false`**；标题调用的 `messages` 由实现按 **2.2** 组好即可。

### 11.3 Rust（`reqwest`）要点（`infra/llm.rs`）

1. `url = format!("{}/v1/chat/completions", LLM_API_BASE.trim_end_matches('/'))`。
2. `Client::builder().timeout(...).build()`，`post(url)`，`.header(ACCEPT, "application/json")`，`.bearer_auth(env_llm_key)`，`.json(&body)`，其中 `body` 与 curl `--data-raw` 同形。
3. `send().await`，`error_for_status()` 或分支处理；将 **JSON body** 反序列化为结构体或 `serde_json::Value`，读取 **`choices[0].message.content`**。
4. 失败时向 `POST /api/chat` 返回 **5xx**（见 **2.1**），**不** 伪造 assistant 落库。

### 11.4 安全说明

任何真实 **Bearer** 只存在于运行环境；曾出现在客户端、聊天、文档中的密钥应 **立即轮换**。

### 11.5 后续可选：SSE 流式

若上游改为 **`stream: true`** 且 `Accept: text/event-stream`，需按 SSE 解析 `data:` 行与 `[DONE]`，并考虑是否向浏览器再转 SSE；**当前首版不实现**。

---

本文档仅描述规划与步骤；具体编码时在上述顺序上逐项落地即可，`infra/llm.rs` 按 **§11** 对 `http://openai-proxy.brain.loocaa.com`（或 `LLM_API_BASE`）做 **非流式转发** 即可。
