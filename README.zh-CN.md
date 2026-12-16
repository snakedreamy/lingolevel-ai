<!-- markdownlint-disable first-line-h1 no-inline-html -->

&nbsp;
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
    <img alt="LingoLevel AI" src="docs/images/banner-light.svg" width="380">
  </picture>
</p>
<h3 align="center">面向中文学习者的自托管单二进制 AI 英语教练 —— 80 课系统语法课程、自适应填空训练与实时流式对话旁批</h3>
<p align="center">
  单二进制内嵌前端（<code>#![forbid(unsafe_code)]</code>）· 生产零 Node 依赖 · 零数据库 · 密钥仅驻服务端 · 严格同源 CSP
</p>
<p align="center">
  <a href="./README.md">English</a> | <strong>简体中文</strong>
</p>
<p align="center">
  <a href="https://github.com/snakedreamy/lingolevel-ai/releases">
    <img src="https://img.shields.io/github/v/release/snakedreamy/lingolevel-ai?label=Release&color=17573E" alt="最新版本">
  </a>
  <a href="https://github.com/snakedreamy/lingolevel-ai/actions/workflows/ci.yml">
    <img src="https://github.com/snakedreamy/lingolevel-ai/actions/workflows/ci.yml/badge.svg" alt="CI 状态">
  </a>
  <a href="https://github.com/snakedreamy/lingolevel-ai/pkgs/container/lingolevel-ai">
    <img src="https://img.shields.io/badge/GHCR-linux%2Famd64%20%7C%20arm64-242739" alt="GHCR 多架构容器">
  </a>
  <a href="./LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-8A6D3B" alt="开源协议: MIT">
  </a>
</p>
<br/>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/preview-learning-dark.png">
    <img alt="LingoLevel AI 系统课程工作区" src="docs/images/preview-learning-light.png" width="960">
  </picture>
</p>
<table align="center">
  <tr>
    <td align="center" width="33%">
      <img alt="LingoLevel AI 自适应填空练习" src="docs/images/preview-fillblank-dark.png" width="310"><br/>
      <sub><strong>自适应填空（<code>贰 · 填空</code>）</strong> — 3–20 题分级完形、句子成分拆解与步骤化仿写</sub>
    </td>
    <td align="center" width="33%">
      <img alt="LingoLevel AI 流式对话与旁批" src="docs/images/preview-chat-dark.png" width="310"><br/>
      <sub><strong>流式会话（<code>叁 · 会话</code>）</strong> — SSE 逐字流式回复与中英翻译/语法纠错旁批</sub>
    </td>
    <td align="center" width="33%">
      <img alt="LingoLevel AI 上下文答疑助手" src="docs/images/preview-ask-dark.png" width="310"><br/>
      <sub><strong>答疑助手（<code>答疑助手</code>）</strong> — 点词、划句与课内练习上下文隔离答疑</sub>
    </td>
  </tr>
</table>
<hr/>

<!-- markdownlint-enable first-line-h1 no-inline-html -->

**LingoLevel AI** 将**80 课系统语法与表达课程**、**自适应语境填空训练**与**逐字流式英语对话及双语旁批**收敛进同一个零外部依赖的 Rust 单二进制可执行文件（`#![forbid(unsafe_code)]`）中。前端 React/TypeScript 构建产物、本地可变衬线字体（`Newsreader`）与经哈希校验的课程图谱在编译期完整内嵌——生产运行无需 Node.js、无需数据库、不写任何服务端磁盘文件，原生适配裸机 `systemd` 与 `--read-only` `FROM scratch` 极简容器。

- [解决什么问题](#解决什么问题)
- [功能概览](#功能概览)
  - [系统学习课程（`壹 · 课程`）](#系统学习课程壹--课程)
  - [自适应填空训练（`贰 · 填空`）](#自适应填空训练贰--填空)
  - [流式情景会话与实时旁批（`叁 · 会话`）](#流式情景会话与实时旁批叁--会话)
  - [上下文答疑与语音回退（`答疑助手` & `/api/tts`）](#上下文答疑与语音回退答疑助手--apitts)
- [快速安装与部署](#快速安装与部署)
  - [方式一：预编译单二进制 + `systemd`（推荐裸机 / 个人服务器）](#方式一预编译单二进制--systemd推荐裸机--个人服务器)
  - [方式二：多架构 `FROM scratch` 容器（`ghcr.io` / Docker / Podman）](#方式二多架构-from-scratch-容器ghcrio--docker--podman)
  - [方式三：从源码构建与本地开发](#方式三从源码构建与本地开发)
- [模型与语音提供商配置](#模型与语音提供商配置)
- [反向代理与公网部署加固](#反向代理与公网部署加固)
- [目录结构与本地完整验收](#目录结构与本地完整验收)
- [常见问题（FAQ）](#常见问题faq)
- [开源协议](#开源协议)

---

## 解决什么问题

直接用通用聊天框练英语，容易陷入重复的寒暄套话、模型临场编造语法规则，或需要在网页前端暴露上游 API Key。`LingoLevel AI` 通过四条硬边界解决这些问题：

| 核心边界 | 实现机制 |
|---|---|
| **零依赖单二进制交付** | `backend/build.rs` 在编译期将前端静态资源（`dist/`）与校验后的 80 课课程数据（`curriculum.json`）内嵌进单个 `lingolevel` 可执行文件；原生支持无 Shell 的 `FROM scratch` 只读容器（`USER 65532:65532`）与内置 `--healthcheck` 探针。 |
| **密钥严格驻留服务端** | API Key 仅从服务端环境变量或 `.env.local` 读取，`GET /api/server-config` 只返回白名单脱敏摘要；出站客户端显式禁用系统环境代理继承（`no_proxy()`）并拒绝一切 HTTP 重定向（`Policy::none()`），防止凭据随跳转泄露。 |
| **固定课程骨架 + 受控 AI 生成** | 80 个知识点、前置依赖关系、正误对比与 322 道固定校验题均维护于 `src/data/` 单一真源；AI 仅在严格结构校验下生成新练习与反馈，解析或上游失败时绝不伪造分数（开放题评分失败返回 `503`，生成失败回退固定校验题）。 |
| **同源安全加固与本地存档** | 全局强制 `Content-Security-Policy: default-src 'self'; script-src 'self'`（零内联脚本、零第三方字体 CDN），`POST /api/*` 校验 `Sec-Fetch-Site` 与 `Origin` 阻断跨站额度盗刷；学习进度按 `version: 1` 保存在浏览器本地 `localStorage`。 |

---

## 功能概览

### 系统学习课程（`壹 · 课程`）

- **80 课结构化语法与表达体系**：覆盖从基础句型骨架、时态语态到复合从句与学术表达的多条学习路线，构建期自动校验前置依赖有向无环图与存储 ID 摘要（`scripts/export-curriculum.ts`）。
- **四维掌握度评估**：每课围绕**识别（`recognition`）**、**理解（`understanding`）**、**构建（`construction`）**、**运用（`application`）**四项维度出题。选择、连词成句与短句输入在本地确定性判分；开放表达题通过 `POST /api/learning-evaluate` 严格对照本课规则评分并给出可模仿改写。
- **自动间隔复习计划**：按四维平均分与短板分自动排期 `7 天 / 3 天 / 1 天` 复习计划，并保留各维度历史最高得分。

### 自适应填空训练（`贰 · 填空`）

- **7 档难度 × 3–20 题自由组卷**：支持从幼儿园、小学低/高年级、初高中、大学四六级到雅思学术 7 个等级，按**词汇搭配**、**语法形式**或**综合混合**出题。
- **逐块句子拆解与步骤化仿写**：作答或揭晓答案后展示音标、词性、覆盖全句的有序成分拆解（`句子拆解`）、2–4 步替换造句指南（`仿写`）、配套仿写双语例句及易错提醒。
- **跨批次去重与 60 题分级备用题库**：本地保留最近 100 句已练句子作为避重列表，限制同一语法句式重复次数；上游模型不可用或条数不足时，按同难度、同训练重点从内置 60 张完备备用卡片补齐，刷新页面可无缝恢复当前题号。

### 流式情景会话与实时旁批（`叁 · 会话`）

- **讲义练习册版式与逐字 SSE 流**：采用带泥金轮次行号的教材版式，回复通过 `POST /api/chat` 逐字流式渲染，明确区分正常回复（`教师`）、中途断流（`教师 · 回复中断`）与离线兜底（`教师 · 备用回复`）。
- **自由讨论与高频情景扮演**：内置自由会话（自动轮换非套话话题方向）及咖啡点单、机场值机、问路导航、酒店前台、求职面试等主题场景。
- **实时双语旁批（`POST /api/analyze`）**：每轮对话完成后自动生成意译对照、0–100 分语法评分、错误修正与地道礼貌说法、AI 回复句法拆解、2–4 个核心词汇音标例句卡片，以及 3 条递进式下一句接话建议。

### 上下文答疑与语音回退（`答疑助手` & `/api/tts`）

- **工作区上下文隔离答疑抽屉**：点击 AI 回复中的任意单词、划选整句，或在课程与填空页点击“问老师”，即可唤起流式中文辅导抽屉（`POST /api/ask`）。切换顶部工作区时自动收起并隔离草稿与对话上下文。
- **浏览器优先朗读 + 可选 MiMo 服务端回退**：优先调用浏览器原生 Web Speech（支持美音 `US` / 英音 `UK` 及 `0.5x–1.5x` 语速）；当前浏览器不支持语音合成时自动回退至同源 `POST /api/tts`（服务端严格校验完整 `RIFF/WAVE` 音频帧后再下发）。输入框同时支持浏览器语音听写输入。

---

## 快速安装与部署

### 方式一：预编译单二进制 + `systemd`（推荐裸机 / 个人服务器）

从 [GitHub Releases](https://github.com/snakedreamy/lingolevel-ai/releases) 下载对应平台压缩包（`x86_64-unknown-linux-musl`、`aarch64-unknown-linux-musl`、`aarch64-apple-darwin`、`x86_64-apple-darwin` 或 `x86_64-pc-windows-msvc`）并校验 `SHA256SUMS.txt`：

```bash
VERSION="v0.2.0"
ARCH="x86_64-unknown-linux-musl"
curl -fLO "https://github.com/snakedreamy/lingolevel-ai/releases/download/${VERSION}/lingolevel-${VERSION}-${ARCH}.tar.gz"
curl -fLO "https://github.com/snakedreamy/lingolevel-ai/releases/download/${VERSION}/SHA256SUMS.txt"
grep "lingolevel-${VERSION}-${ARCH}.tar.gz" SHA256SUMS.txt | sha256sum -c -

tar -xzf "lingolevel-${VERSION}-${ARCH}.tar.gz"
cd "lingolevel-${VERSION}-${ARCH}"

sudo useradd --system --no-create-home --shell /usr/sbin/nologin lingolevel || true
sudo mkdir -p /opt/lingolevel
sudo install -m 0755 lingolevel /opt/lingolevel/lingolevel
sudo install -m 0640 -o root -g lingolevel .env.example /opt/lingolevel/.env.local
sudo chown -R root:lingolevel /opt/lingolevel
sudo chmod 0750 /opt/lingolevel
```

编辑 `/opt/lingolevel/.env.local` 填入模型提供商密钥与模型名，随后创建 `/etc/systemd/system/lingolevel.service`：

```ini
[Unit]
Description=LingoLevel AI Coach
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
User=lingolevel
Group=lingolevel
WorkingDirectory=/opt/lingolevel
ExecStart=/opt/lingolevel/lingolevel
Restart=on-failure
RestartSec=3

NoNewPrivileges=true
PrivateTmp=true
ProtectSystem=strict
ProtectHome=true
ProtectKernelTunables=true
ProtectControlGroups=true
RestrictSUIDSGID=true

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now lingolevel
```

浏览器打开 `http://127.0.0.1:59100`。

### 方式二：多架构 `FROM scratch` 容器（`ghcr.io` / Docker / Podman）

官方镜像（`linux/amd64` 与 `linux/arm64`）基于无 Shell 的 `FROM scratch` 构建（非特权用户 `65532:65532`），原生支持 `--read-only`：

```bash
cp .env.example .env.local
# 编辑 .env.local —— 注意传给 docker --env-file 的变量值不要加引号

docker run -d \
  --name lingolevel \
  --read-only \
  --cap-drop=ALL \
  --security-opt=no-new-privileges:true \
  --env-file .env.local \
  -p 127.0.0.1:59100:59100 \
  --restart unless-stopped \
  ghcr.io/snakedreamy/lingolevel-ai:latest
```

或直接从本地源码构建镜像：

```bash
docker build -t lingolevel-ai .
docker run --rm --read-only --env-file .env.local -p 127.0.0.1:59100:59100 lingolevel-ai
```

### 方式三：从源码构建与本地开发

**环境要求**：Node.js `>= 22.19`（推荐 Node 24）与 Rust stable（`edition = 2024`，Rust `1.85+`）。

```bash
npm ci --ignore-scripts --no-audit --no-fund
npm run build
cargo build --manifest-path backend/Cargo.toml --release --locked

cp .env.example .env.local
# 在 .env.local 中填写 PROVIDER、对应 API_KEY、CHAT_MODEL 与 ANALYZE_MODEL
./backend/target/release/lingolevel
```

本地前端热更新开发时，可先启动后端监听 `127.0.0.1:59100`，再运行 `npm run dev`（Vite 自动将 `/api` 代理至 `http://127.0.0.1:59100`）。修改 `src/data/` 课程数据后，重新执行 `npm run build` 并编译重启 Rust 进程即可，切勿手工维护第二份课程文件。

---

## 模型与语音提供商配置

配置读取优先级：**进程环境变量 > `.env.local` > `.env`**。前端“学习设置”仅允许切换服务端 `*_CHAT_MODEL`、`*_ANALYZE_MODEL` 与 `*_MODELS` 白名单内的模型 ID。

### 1. OpenAI 官方 / DeepSeek / Groq / 本地 Ollama（`PROVIDER=openai`）

```ini
PROVIDER=openai
OPENAI_API_KEY=sk-...
OPENAI_BASE_URL=https://api.openai.com/v1
OPENAI_CHAT_MODEL=gpt-4o-mini
OPENAI_ANALYZE_MODEL=gpt-4o-mini
OPENAI_MODELS=gpt-4o-mini,gpt-4.1-mini

# DeepSeek 示例：
# OPENAI_BASE_URL=https://api.deepseek.com/v1
# OPENAI_CHAT_MODEL=deepseek-chat
# OPENAI_ANALYZE_MODEL=deepseek-chat

# 本地 Ollama 示例：
# OPENAI_API_KEY=ollama
# OPENAI_BASE_URL=http://127.0.0.1:11434/v1
# OPENAI_CHAT_MODEL=llama3.1
# OPENAI_ANALYZE_MODEL=llama3.1
```

### 2. Anthropic Claude（`PROVIDER=anthropic`）

```ini
PROVIDER=anthropic
ANTHROPIC_API_KEY=sk-ant-...
ANTHROPIC_BASE_URL=https://api.anthropic.com
ANTHROPIC_CHAT_MODEL=claude-sonnet-4-5
ANTHROPIC_ANALYZE_MODEL=claude-haiku-4-5
ANTHROPIC_MODELS=claude-sonnet-4-5,claude-haiku-4-5
```

### 3. 可选服务端语音合成回退（`TTS_PROVIDER=mimo`）

```ini
TTS_PROVIDER=mimo
MIMO_TTS_API_KEY=sk-...
MIMO_TTS_BASE_URL=https://api.xiaomimimo.com/v1
MIMO_TTS_MODEL=mimo-v2.5-tts
MIMO_TTS_VOICE_ZH=冰糖
MIMO_TTS_VOICE_EN_US=Mia
MIMO_TTS_VOICE_EN_GB=Mia
```

---

## 反向代理与公网部署加固

`lingolevel` 面向单人自托管或组网隧道（`Tailscale` / `WireGuard`）设计，**不内置多用户账号登录**。服务端单进程速率限制（6 个 AI 学习接口共享 `30 次/分钟`、`/api/tts` 独立 `120 次/分钟`，IPv6 按 `/56` 聚合）仅用于防止异常循环请求，**不能替代公网访问鉴权**。

如需通过公网域名访问，请务必：

1. 保持 `BIND_HOST=127.0.0.1`，禁止绕过反向代理直连应用端口。
2. 在反向代理层终结 HTTPS 并开启身份认证（如 Caddy `basic_auth`、Authelia 或 Cloudflare Access），同时保持 SSE 流式响应不缓冲。
3. 仅将 `TRUST_PROXY` 设为实际反向代理的精确 IP 或 CIDR（例如 `TRUST_PROXY=127.0.0.1,::1`），使限流器与 HTTPS `Origin` 防降级校验安全解析转发头。

**Caddyfile** 示例：

```caddyfile
lingo.example.com {
    basic_auth {
        learner $2a$14$请替换为_caddy_hash_password_生成的哈希值
    }
    reverse_proxy 127.0.0.1:59100
}
```

---

## 目录结构与本地完整验收

完整验收脚本仅在本地回环地址启动确定性模拟上游服务与隔离临时进程，**不读取 `.env.local` 真实密钥，也不消耗任何外部模型额度**：

```bash
npm run lint:licenses
npm run lint
npm test
npm run build

cargo deny --manifest-path backend/Cargo.toml --config deny.toml check licenses bans sources
cargo fmt --manifest-path backend/Cargo.toml -- --check
RUSTFLAGS="-D warnings" cargo clippy --manifest-path backend/Cargo.toml --all-targets --locked
RUSTFLAGS="-D warnings" cargo test --manifest-path backend/Cargo.toml --locked
RUSTFLAGS="-D warnings" cargo build --manifest-path backend/Cargo.toml --release --locked

python3 tests/smoke.py --binary backend/target/release/lingolevel
# 可选：同时运行真实无头 Chrome 桌面端（1366px）与窄屏端（390px）全链路浏览器验收
python3 tests/smoke.py --binary backend/target/release/lingolevel --browser /usr/bin/google-chrome
```

---

## 常见问题（FAQ）

- **学习进度和会话记录保存在哪里？**
  课程掌握度、复习排期、当前填空进度与会话快照全部按源（`协议 + 主机名 + 端口`）保存在你当前浏览器的 `localStorage` 中，服务端无数据库、不落盘任何个人学习记录。
- **使用第三方中转服务时出现“备用回复”怎么排查？**
  部分中转站虽声称兼容双协议，实际只实现了 OpenAI `/v1/chat/completions`，或存在二次重定向（`lingolevel` 为保护密钥默认拒绝重定向）。请改用 `PROVIDER=openai`、填写最终无跳转的 `/v1` Base URL，并查看服务端标准错误输出的脱敏诊断分类（如 `upstream authorization failed` 或 `invalid structured reply`）。
- **如何在运行时确认当前二进制版本与健康状态？**
  命令行可执行 `lingolevel --version` 与 `lingolevel --healthcheck`；网页端打开“偏好设置 → 服务连接信息”即可看到当前服务端版本号与构建 Commit 短哈希。

---

## 开源协议

本项目基于 [MIT License](./LICENSE) 开源发布。
