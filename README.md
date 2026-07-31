# All-MediaManager

> 全能媒体管理工具 —— 视频解析、语音转录、语义搜索、AI 对话一站式平台

## 项目简介

All-MediaManager 是一个本地化的全栈媒体管理应用，集成了视频链接解析下载、语音识别转录（ASR）、文本向量化与语义搜索、多模型 AI 对话等功能。后端使用 Rust（Axum）构建高性能 API 服务，前端使用 React + TypeScript + Tailwind CSS 提供现代化交互界面，并通过 Python Sidecar 进程提供本地 AI 模型推理能力。

## 功能特性

- **视频解析与下载**：支持抖音、B站、YouTube 等多平台视频链接解析，自动提取视频/音频/封面/字幕/弹幕
- **语音转录（ASR）**：支持 SenseVoice、Paraformer、Qwen3-ASR 三种本地模型，流式与非流式两种模式
- **文本向量化与语义搜索**：内置 bge-base-zh-v1.5、Qwen3-Embedding-0.6B 嵌入模型，支持对转录文本进行分块向量化存储和语义检索
- **多模型 AI 对话**：接入 OpenAI、Anthropic、Google Gemini、DeepSeek、智谱AI、Moonshot、通义千问、火山引擎、SiliconFlow、Groq、Together AI、Ollama 等 12+ AI 提供商，支持流式响应
- **MCP 协议支持**：支持通过 MCP（Model Context Protocol）协议接入外部工具，扩展 AI 对话能力
- **技能系统**：支持从 GitHub 安装或上传 ZIP 包导入自定义技能，增强 AI 助手能力
- **语音输入与输出**：支持语音输入转录和 TTS 语音合成

## 技术栈

| 层级 | 技术 | 说明 |
|------|------|------|
| 后端 | Rust + Axum 0.7 | 高性能异步 Web 框架 |
| 数据库 | SQLite + SQLx 0.8 | 嵌入式数据库，WAL 模式 |
| 前端 | React 18 + TypeScript | SPA 单页应用 |
| 构建工具 | Vite 5 | 快速开发与构建 |
| 样式 | Tailwind CSS 3 | 原子化 CSS |
| 状态管理 | Zustand 5 | 轻量级状态管理 |
| ASR Sidecar | Python 3 + sherpa-onnx | 本地语音识别推理 |
| 嵌入模型 | SentenceTransformers + PyTorch | 本地向量模型推理 |
| 视频解析 | yt-dlp + 自研抖音解析器 | 多平台视频提取 |
| 音频处理 | ffmpeg | 音频提取与转码 |

## 项目结构

```
All-MediaManger/
├── backend-rust/                 # Rust 后端服务
│   ├── src/
│   │   ├── main.rs              # 应用入口
│   │   ├── config/              # 应用配置
│   │   ├── errors/              # 统一错误处理
│   │   ├── models/              # 数据模型与数据库
│   │   │   ├── database.rs      # SQLite 连接池与迁移
│   │   │   ├── ai_model.rs      # AI 模型配置模型
│   │   │   ├── chat_history.rs  # 聊天历史模型
│   │   │   ├── mcp_config.rs    # MCP 配置模型
│   │   │   ├── skill_config.rs  # 技能配置模型
│   │   │   └── video_record.rs  # 视频解析记录模型
│   │   ├── routers/             # API 路由
│   │   │   ├── video.rs         # 视频解析与转录路由
│   │   │   ├── chat.rs          # AI 对话路由
│   │   │   ├── ai_model.rs      # AI 模型管理路由
│   │   │   ├── mcp.rs           # MCP 配置路由
│   │   │   └── skill.rs         # 技能管理路由
│   │   └── services/            # 业务服务
│   │       ├── ai_providers/    # AI 提供商抽象
│   │       │   ├── base.rs      # Provider trait 定义
│   │       │   ├── registry.rs  # 提供商注册表
│   │       │   ├── openai_provider.rs   # OpenAI 兼容实现
│   │       │   ├── anthropic_provider.rs # Anthropic 实现
│   │       │   ├── gemini_provider.rs   # Google Gemini 实现
│   │       │   └── http_client.rs       # HTTP 客户端
│   │       ├── asr/             # 语音识别服务
│   │       │   ├── asr_service.rs       # ASR 调用服务
│   │       │   ├── embedding_service.rs # 嵌入向量服务
│   │       │   └── text_refine_service.rs # 文本精炼服务
│   │       ├── video_parser/    # 视频解析器
│   │       │   ├── douyin_parser.rs     # 抖音解析器
│   │       │   ├── ytdlp_parser.rs      # yt-dlp 通用解析器
│   │       │   └── url_extractor.rs     # URL 提取与平台检测
│   │       ├── mcp_client.rs    # MCP 客户端
│   │       └── skill_service.rs # 技能服务
│   ├── sidecar/                 # Python ASR Sidecar
│   │   ├── transcribe_sidecar.py  # 转录 HTTP 服务
│   │   ├── download_qwen3_asr.py  # Qwen3 模型下载
│   │   └── data/models/           # AI 模型存储
│   ├── Cargo.toml               # Rust 依赖配置
│   └── data/                    # 运行时数据
│       ├── app.db               # SQLite 数据库
│       ├── downloads/           # 下载文件
│       └── uploads/             # 上传文件
├── frontend/                     # React 前端
│   ├── src/
│   │   ├── App.tsx             # 路由配置
│   │   ├── main.tsx            # 应用入口
│   │   ├── components/
│   │   │   └── Layout.tsx      # 布局组件
│   │   ├── pages/
│   │   │   ├── VideoParser.tsx # 视频解析页面
│   │   │   ├── AIChat.tsx      # AI 对话页面
│   │   │   └── settings/
│   │   │       ├── AIModelConfig.tsx  # AI 模型配置
│   │   │       ├── MCPManager.tsx     # MCP 管理
│   │   │       └── SkillManager.tsx   # 技能管理
│   │   ├── services/
│   │   │   └── api.ts          # API 请求封装
│   │   ├── stores/
│   │   │   └── index.ts        # Zustand 状态管理
│   │   └── styles/
│   │       └── globals.css     # 全局样式
│   ├── vite.config.ts          # Vite 配置
│   └── package.json            # 前端依赖
└── .pids/                       # 进程 PID 文件
```

## 系统架构

```
┌─────────────────────────────────────────────────────────────┐
│                      前端 (React + Vite)                      │
│   VideoParser  │  AIChat  │  AIModelConfig  │  SkillManager  │
└──────────────────────────┬──────────────────────────────────┘
                           │ HTTP / SSE
┌──────────────────────────▼──────────────────────────────────┐
│                后端 API 服务 (Rust + Axum :8000)               │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌───────┐ ┌───────┐ │
│  │  Video   │ │   Chat   │ │ AI Model │ │  MCP  │ │ Skill │ │
│  │  Router  │ │  Router  │ │  Router  │ │Router │ │Router │ │
│  └────┬─────┘ └────┬─────┘ └────┬─────┘ └───┬───┘ └───┬───┘ │
│       │            │            │             │         │     │
│  ┌────▼─────┐ ┌────▼─────┐ ┌───▼────┐  ┌────▼───┐ ┌───▼───┐ │
│  │  Video   │ │   AI     │ │  AI    │  │  MCP   │ │ Skill │ │
│  │  Parser  │ │ Provider │ │ Model  │  │ Client │ │Service│ │
│  └────┬─────┘ │ Registry │ └────────┘  └────────┘ └───────┘ │
│       │       └────┬─────┘                                   │
│  ┌────▼─────┐ ┌────▼──────────────────────────────────────┐  │
│  │  ASR /   │ │  OpenAI │ Anthropic │ Gemini │ DeepSeek  │  │
│  │ Embedding│ │  智谱   │ Moonshot  │ 通义   │ 火山引擎  │  │
│  │ Service  │ │  ...等 12+ 提供商                          │  │
│  └────┬─────┘ └─────────────────────────────────────────┘  │
│       │                                                     │
│  ┌────▼──────────────────────────────────────────────────┐  │
│  │              SQLite 数据库 (WAL 模式)                   │  │
│  └───────────────────────────────────────────────────────┘  │
└──────────────────────────┬──────────────────────────────────┘
                           │ HTTP :8765
┌──────────────────────────▼──────────────────────────────────┐
│            Python Sidecar (转录 & 嵌入推理服务)                │
│  ┌──────────────┐  ┌──────────────────┐  ┌────────────────┐  │
│  │  ASR 模型     │  │  Embedding 模型   │  │  模型下载器    │  │
│  │  SenseVoice  │  │  bge-base-zh-v1.5│  │  HuggingFace  │  │
│  │  Paraformer  │  │  Qwen3-Embedding  │  │  ModelScope   │  │
│  │  Qwen3-ASR   │  │                  │  │                │  │
│  └──────────────┘  └──────────────────┘  └────────────────┘  │
└─────────────────────────────────────────────────────────────┘
```

## 快速开始

### 环境要求

- **Rust** 1.75+（后端编译）
- **Node.js** 18+（前端开发）
- **Python** 3.10+（ASR Sidecar）
- **ffmpeg**（音频提取）
- **yt-dlp**（视频下载，需在 PATH 中）

### 安装依赖

```bash
# 后端依赖
cd backend-rust
cargo build --release

# 前端依赖
cd frontend
npm install

# Python Sidecar 依赖
pip install sherpa-onnx sentence-transformers torch transformers
```

### 配置模型

将 ASR 模型和 Embedding 模型放置到以下目录：

```
backend-rust/sidecar/data/models/
├── sensevoice/           # SenseVoice ASR 模型
│   ├── model.onnx
│   └── tokens.txt
├── paraformer/           # Paraformer ASR 模型
│   ├── model.int8.onnx
│   └── tokens.txt
├── qwen3_asr/            # Qwen3-ASR 模型
│   ├── conv_frontend.onnx
│   ├── encoder.int8.onnx
│   ├── decoder.int8.onnx
│   └── tokenizer/
├── bge-base-zh-v1.5/     # BGE 中文嵌入模型
└── Qwen3-Embedding-0.6B/ # Qwen3 嵌入模型
```

也可以通过前端"AI 模型配置"页面在线下载模型（支持 HuggingFace / ModelScope）。

### 启动服务

```bash
# 1. 启动 Python ASR Sidecar（端口 8765）
cd backend-rust/sidecar
python transcribe_sidecar.py

# 2. 启动 Rust 后端（端口 8000）
cd backend-rust
cargo run --release

# 3. 启动前端开发服务器（端口 3000）
cd frontend
npm run dev
```

打开浏览器访问 `http://localhost:3000` 即可使用。

### 环境变量

| 变量名 | 默认值 | 说明 |
|--------|--------|------|
| `HOST` | `0.0.0.0` | 后端监听地址 |
| `PORT` | `8000` | 后端监听端口 |
| `DATA_DIR` | `./data` | 数据目录 |
| `DATABASE_URL` | `sqlite:./data/app.db` | 数据库连接字符串 |
| `TRANSCRIBE_SIDECAR_PORT` | `8765` | ASR Sidecar 端口 |
| `TRANSCRIBE_SIDECAR_TOKEN` | `transcribe-sidecar-token` | Sidecar 认证 Token |
| `ASR_MODEL_DIR` | `./data/models/asr` | ASR 模型目录 |
| `EMBEDDING_MODEL_DIR` | `./data/models/embedding` | 嵌入模型目录 |
| `SKILLS_DIR` | `./data/skills` | 技能目录 |

## API 文档

### 视频解析 API (`/api/video`)

| 方法 | 路径 | 说明 |
|------|------|------|
| POST | `/parse` | 解析视频链接，提取元数据 |
| POST | `/download` | 下载视频 |
| POST | `/formats` | 获取可用下载格式 |
| GET | `/downloads` | 列出已下载文件 |
| GET | `/download-file/:filename` | 下载已保存的文件 |
| DELETE | `/delete-file/:filename` | 删除已下载文件 |
| POST | `/transcribe` | 非流式语音转录 |
| POST | `/transcribe-stream` | SSE 流式语音转录 |
| GET | `/cookies` | 获取抖音 Cookies |
| POST | `/cookies` | 保存抖音 Cookies |
| GET | `/cookies-from-browser` | 从浏览器提取 Cookies |
| POST | `/cookies-from-browser` | 保存从浏览器提取的 Cookies |
| GET | `/asr-models` | 列出可用 ASR 模型 |
| GET | `/asr-health` | ASR 服务健康检查 |
| GET | `/embedding-models` | 列出可用嵌入模型 |
| POST | `/embed` | 计算并存储文本嵌入 |
| POST | `/semantic-search` | 语义搜索 |
| DELETE | `/embedding/:id` | 删除嵌入记录 |
| DELETE | `/embeddings/by-video/:video_id` | 按视频删除嵌入 |

### AI 对话 API (`/api/chat`)

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/history` | 获取聊天历史 |
| DELETE | `/history` | 清空聊天历史 |
| DELETE | `/history/:id` | 删除单条消息 |
| DELETE | `/history/batch` | 批量删除消息 |
| POST | `/send` | 发送消息（SSE 流式响应） |
| POST | `/save-message` | 保存消息到历史 |
| GET | `/context` | 获取当前对话上下文 |
| GET | `/mcp-tools` | 获取 MCP 可用工具列表 |
| POST | `/execute-tool` | 执行 MCP 工具 |
| POST | `/transcribe-audio` | 语音输入转录 |
| POST | `/tts` | 文本转语音 |
| POST | `/execute-code` | 执行代码 |

### AI 模型管理 API (`/api/ai-model`)

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/providers` | 列出所有 AI 提供商 |
| GET | `/providers/:id/models` | 获取指定提供商的模型列表 |
| POST | `/test-connection` | 测试模型连接 |
| GET | `/configs` | 获取模型配置列表 |
| POST | `/configs` | 创建模型配置 |
| PUT | `/configs/:id` | 更新模型配置 |
| DELETE | `/configs/:id` | 删除模型配置 |
| GET | `/active-models` | 获取已激活的模型 |
| GET | `/builtin-models` | 获取内置模型列表 |
| POST | `/download-model` | 下载模型 |
| GET | `/download-status/:task_id` | 查询下载进度 |

### MCP 管理 API (`/api/mcp`)

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/list` | 列出所有 MCP 配置 |
| POST | `/add-json` | 添加 JSON 配置的 MCP |
| POST | `/add-npm` | 添加 NPM 包 MCP |
| PUT | `/:id/toggle` | 启用/禁用 MCP |
| DELETE | `/:id` | 删除 MCP |
| GET | `/config-all` | 获取所有已激活的 MCP 配置 |

### 技能管理 API (`/api/skill`)

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/list` | 列出所有技能 |
| POST | `/add` | 从 GitHub 添加技能 |
| POST | `/upload-zip` | 上传 ZIP 包安装技能 |
| PUT | `/:id/toggle` | 启用/禁用技能 |
| DELETE | `/:id` | 删除技能 |
| GET | `/:id/detail` | 获取技能详情 |

### ASR Sidecar API (`:8765`)

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/health` | 健康检查 + 模型状态 |
| GET | `/models` | 列出 ASR 模型 |
| GET | `/embedding-models` | 列出嵌入模型 |
| GET | `/builtin-models` | 列出所有内置模型 |
| POST | `/transcribe` | 非流式转录 |
| POST | `/transcribe-stream` | SSE 流式转录 |
| POST | `/extract-audio` | 从视频提取音频 |
| POST | `/embed` | 计算文本嵌入 |
| POST | `/download-model` | 下载模型 |
| GET | `/download-status/:id` | 查询下载进度 |

## 数据库设计

### 数据表结构

| 表名 | 说明 |
|------|------|
| `ai_model_configs` | AI 模型配置（提供商、API Key、模型 ID 等） |
| `skill_configs` | 技能配置（名称、来源、版本等） |
| `mcp_configs` | MCP 配置（安装类型、JSON 配置等） |
| `chat_histories` | 聊天历史记录 |
| `video_parse_records` | 视频解析记录（URL、标题、作者、字幕等） |
| `transcription_embeddings` | 转录文本嵌入向量存储 |
| `app_settings` | 应用设置键值对 |

## 支持的 AI 提供商

| 提供商 | 标识 | 说明 |
|--------|------|------|
| 内置模型 | `builtin` | 本地 ASR/Embedding 模型 |
| OpenAI | `openai` | GPT 系列 |
| Anthropic | `anthropic` | Claude 系列 |
| Google Gemini | `gemini` | Gemini 系列 |
| DeepSeek | `deepseek` | DeepSeek 系列 |
| 智谱AI | `zhipu` | GLM 系列 |
| Moonshot | `moonshot` | Kimi 系列 |
| 通义千问 | `qwen` | Qwen 系列 |
| 火山引擎 | `volcengine` | 豆包系列 |
| SiliconFlow | `siliconflow` | 多模型聚合平台 |
| Groq | `groq` | 高速推理 |
| Together AI | `together` | 开源模型托管 |
| Ollama | `ollama` | 本地模型运行 |

## 支持的 ASR 模型

| 模型 | 类型 | 说明 |
|------|------|------|
| SenseVoice | ASR | 阿里通义 SenseVoice 语音识别 |
| Paraformer-zh | ASR | 阿里通义 Paraformer 中文语音识别 |
| Qwen3-ASR | ASR | Qwen3 语音识别模型（int8 量化） |

## 支持的嵌入模型

| 模型 | 维度 | 说明 |
|------|------|------|
| bge-base-zh-v1.5 | 768 | 中文文本嵌入模型 |
| Qwen3-Embedding-0.6B | 1024 | Qwen3 嵌入模型 |

## 开发说明

### 后端开发

```bash
cd backend-rust
cargo check          # 类型检查
cargo build          # 编译
cargo run            # 开发模式运行
cargo build --release  # 生产构建（启用 LTO 优化）
```

### 前端开发

```bash
cd frontend
npm run dev    # 开发服务器 (端口 3000)
npm run build  # 生产构建
npm run preview  # 预览构建结果
```

### Vite 开发代理

前端开发服务器已配置代理，所有 `/api` 请求自动转发到 `http://localhost:8000`，SSE 流式请求（`/api/video/transcribe-stream`）已禁用缓冲。

## 许可证

本项目仅供个人学习和使用。
