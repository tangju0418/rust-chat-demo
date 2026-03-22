# Rust Chat Demo

一个基于 Rust + Axum + SQLite 的聊天 Demo，内置静态网页前端，支持会话管理、历史消息查看和调用兼容 OpenAI Chat Completions 的上游大模型接口。

## 功能

- 支持新建会话与继续聊天
- 会话标题由后端基于首条用户消息自动生成
- 左侧历史会话支持按标题模糊搜索
- 历史会话支持分页加载和滚动到底自动加载更多
- 会话消息支持分页加载，默认显示最近 10 条，滚动到顶部自动加载更早消息
- 支持删除会话及其关联消息
- 前端内置基础 loading 状态
- 使用 SQLite 持久化数据，无需单独安装数据库

## 目录结构

```text
.
├── src
│   ├── main.rs          # 程序入口
│   ├── web.rs           # 路由聚合与静态资源挂载
│   ├── infra            # 基础设施层，包含 DB 和 LLM 客户端
│   ├── rest             # HTTP 接口
│   └── schema           # 接口返回结构定义
├── static
│   ├── index.html       # 前端页面入口
│   ├── app.js           # 前端交互逻辑
│   └── style.css        # 页面样式
├── migrations           # SQLite 迁移脚本
├── doc                  # 设计与实现说明
└── data                 # SQLite 数据文件目录（运行后自动创建）
```

## 环境变量

项目启动时会自动读取根目录 `.env`。

常用变量如下：

- `LISTEN_ADDR`: 服务监听地址，默认 `0.0.0.0:3000`
- `DATABASE_URL`: SQLite 连接串，默认 `sqlite:data/app.db`
- `LLM_API_BASE`: 上游 LLM 服务地址
- `LLM_API_KEY`: 上游 LLM Token
- `LLM_MODEL`: 默认模型，默认 `gpt-4o-mini`
- `LLM_TIMEOUT_SEC`: 上游请求超时秒数，默认 `120`

说明：

- 如果未配置 `LLM_API_KEY`，后端会返回 mock 聊天结果，方便本地调试页面和流程。

## 启动方式

### 1. 准备环境

确保本机已安装 Rust 工具链。

可选：在项目根目录创建或修改 `.env`，例如：

```env
LLM_API_BASE=http://openai-proxy.brain.loocaa.com
LLM_API_KEY=your_api_key
LLM_MODEL=gpt-4o-mini
LLM_TIMEOUT_SEC=120
DATABASE_URL=sqlite:data/app.db
LISTEN_ADDR=0.0.0.0:3000
```

### 2. 启动服务

```bash
cargo run
```

首次启动时会自动：

- 创建 `data/` 目录
- 初始化 SQLite 数据库
- 执行 `migrations/` 下的迁移脚本

### 3. 打开页面

浏览器访问：

```text
http://127.0.0.1:3000
```

## 主要接口

- `POST /api/chat`: 发送消息，新会话与续聊共用
- `GET /api/sessions`: 获取会话列表，支持搜索、分页
- `GET /api/sessions/{id}/messages`: 获取指定会话消息，支持分页
- `DELETE /api/sessions/{id}`: 删除会话

## 开发说明

- 静态页面由后端直接托管，访问 `/` 即可打开聊天页面
- 数据库存储在 `data/app.db`
- `.env`、`data/`、`target/` 默认不纳入 Git 管理
