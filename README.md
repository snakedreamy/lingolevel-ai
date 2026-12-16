<!-- markdownlint-disable first-line-h1 no-inline-html -->

&nbsp;
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/banner-dark.svg">
    <img alt="LingoLevel AI" src="docs/images/banner-light.svg" width="380">
  </picture>
</p>
<h3 align="center">Self-hosted AI English coach for Chinese learners — 80-lesson curriculum, adaptive cloze practice, and streaming conversation tutor in a single Rust binary</h3>
<p align="center">
  Single Binary (<code>#![forbid(unsafe_code)]</code>) · Zero Node Runtime · Zero Database · Server-Only API Keys · Strict CSP
</p>
<p align="center">
  <strong>English</strong> | <a href="./README.zh-CN.md">简体中文</a>
</p>
<p align="center">
  <a href="https://github.com/snakedreamy/lingolevel-ai/releases">
    <img src="https://img.shields.io/github/v/release/snakedreamy/lingolevel-ai?label=Release&color=17573E" alt="Latest Release">
  </a>
  <a href="https://github.com/snakedreamy/lingolevel-ai/actions/workflows/ci.yml">
    <img src="https://github.com/snakedreamy/lingolevel-ai/actions/workflows/ci.yml/badge.svg" alt="CI Status">
  </a>
  <a href="https://github.com/snakedreamy/lingolevel-ai/pkgs/container/lingolevel-ai">
    <img src="https://img.shields.io/badge/GHCR-linux%2Famd64%20%7C%20arm64-242739" alt="GHCR Multi-Arch Container">
  </a>
  <a href="./LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-8A6D3B" alt="License: MIT">
  </a>
</p>
<br/>
<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/preview-learning-dark.png">
    <img alt="LingoLevel AI Systematic Curriculum Workspace" src="docs/images/preview-learning-light.png" width="960">
  </picture>
</p>
<table align="center">
  <tr>
    <td align="center" width="33%">
      <img alt="LingoLevel AI Cloze Practice" src="docs/images/preview-fillblank-dark.png" width="310"><br/>
      <sub><strong>Cloze Practice (<code>贰 · 填空</code>)</strong> — 3–20 adaptive cards with chunk breakdown &amp; imitation guide</sub>
    </td>
    <td align="center" width="33%">
      <img alt="LingoLevel AI Streaming Conversation" src="docs/images/preview-chat-dark.png" width="310"><br/>
      <sub><strong>Streaming Dialogue (<code>叁 · 会话</code>)</strong> — Token-by-token SSE chat &amp; bilingual margin feedback</sub>
    </td>
    <td align="center" width="33%">
      <img alt="LingoLevel AI Contextual Tutor" src="docs/images/preview-ask-dark.png" width="310"><br/>
      <sub><strong>Ask Assistant (<code>答疑助手</code>)</strong> — Context-isolated word, sentence &amp; lesson explanations</sub>
    </td>
  </tr>
</table>
<hr/>

<!-- markdownlint-enable first-line-h1 no-inline-html -->

**LingoLevel AI** combines a structured **80-lesson English grammar & expression curriculum**, an **adaptive fill-in-the-blank trainer**, and a **real-time streaming conversation & margin-analysis coach** into one self-contained Rust executable (`#![forbid(unsafe_code)]`). The compiled React/TypeScript SPA, self-hosted variable serif fonts (`Newsreader`), and verified curriculum graph are embedded directly into the binary—requiring zero Node.js runtime in production, zero database, and zero server-side disk writes.

- [Why LingoLevel AI?](#why-lingolevel-ai)
- [Features](#features)
  - [Systematic Curriculum (`壹 · 课程`)](#systematic-curriculum-壹--课程)
  - [Adaptive Cloze Practice (`贰 · 填空`)](#adaptive-cloze-practice-贰--填空)
  - [Streaming Conversation & Margin Feedback (`叁 · 会话`)](#streaming-conversation--margin-feedback-叁--会话)
  - [Contextual Tutor & Speech Fallback (`答疑助手` & `/api/tts`)](#contextual-tutor--speech-fallback-答疑助手--apitts)
- [Getting Started](#getting-started)
  - [Option 1: Prebuilt Single Binary + `systemd`](#option-1-prebuilt-single-binary--systemd)
  - [Option 2: Multi-Arch `FROM scratch` Container (`ghcr.io` / Docker / Podman)](#option-2-multi-arch-from-scratch-container-ghcrio--docker--podman)
  - [Option 3: Build & Develop from Source](#option-3-build--develop-from-source)
- [Provider & Speech Configuration](#provider--speech-configuration)
- [Reverse Proxy & Public Deployment Hardening](#reverse-proxy--public-deployment-hardening)
- [Verification & Architecture](#verification--architecture)
- [FAQ](#faq)
- [License](#license)

---

## Why LingoLevel AI?

Open-ended AI chat interfaces often drift into repetitive small talk, hallucinate loose grammar explanations, or expose upstream API keys in browser settings. `LingoLevel AI` enforces four strict boundaries:

| Guarantee | How `LingoLevel AI` enforces it |
|---|---|
| **Single Self-Contained Binary** | `backend/build.rs` embeds the built SPA (`dist/`) and validated 80-lesson curriculum (`backend/generated/curriculum.json`) directly into `lingolevel`. Runs cleanly inside shell-less `FROM scratch` containers (`--read-only`, `USER 65532:65532`) with built-in `--healthcheck`. |
| **Server-Only Credentials** | API keys live strictly in `.env.local` or server environment variables and are never serialized by `GET /api/server-config`. Outbound `reqwest` clients disable inherited system proxies (`no_proxy()`) and reject HTTP redirects (`Policy::none()`) so keys never leak across redirects. |
| **Authoritative Rules, Bounded AI** | All 80 concepts, prerequisite chains, contrastive error pairs, and 322 calibration exercises are statically verified in `src/data/`. AI generates fresh practice within strict JSON schemas; malformed outputs never fabricate fake grades (`503` on failed open-answer evaluation, verified static fallback on generation failure). |
| **Same-Origin Hardening & Zero DB** | Served under `Content-Security-Policy: default-src 'self'; script-src 'self'` (zero inline scripts, zero CDN fonts) with `Sec-Fetch-Site` / `Origin` checks on `POST /api/*`. Study progress stays in versioned browser `localStorage` (`version: 1`). |

---

## Features

### Systematic Curriculum (`壹 · 课程`)

- **80 Verified Concepts & Lessons**: Organized across CEFR-aligned routes and domains (`A1` through advanced clause/discourse control), with prerequisite tracking and SHA-256 storage-key stability guards (`scripts/export-curriculum.ts`).
- **Four-Dimension Mastery Assessment**: Every lesson evaluates **Recognition (`识别`)**, **Understanding (`理解`)**, **Construction (`构建`)**, and **Application (`运用`)**. Choice, word-order, and short-input tasks are graded deterministically in the browser; open production (`apply`) is evaluated against the lesson rubric via `POST /api/learning-evaluate`.
- **Automatic Spaced Review**: Schedules 7-day, 3-day, or 1-day review intervals from per-dimension mastery scores without losing previously earned high watermarks.

### Adaptive Cloze Practice (`贰 · 填空`)

- **3–20 Cards Across 7 Levels**: Choose from Kindergarten (`幼儿园`), Primary Low/High (`小学低/高年级`), Junior/Senior High (`初中/高中`), College (`大学四六级`), to IELTS (`雅思与学术`), targeting **Vocabulary**, **Grammar**, or **Mixed** focus.
- **Chunk Breakdown & Imitation Guide**: Settled cards reveal IPA phonetics, part of speech, ordered sentence-chunk roles (`句子拆解`), 2–4 concrete sentence-rewriting steps (`仿写`), a model imitation pair, and common error cautions.
- **Deduplication & Verified 60-Card Backup Bank**: Tracks up to 100 recent completed sentences locally as an avoid-list, caps repeated grammar patterns per set, and completes partial batches from a level- and focus-matched static bank. Refreshing the page restores the exact active card index.

### Streaming Conversation & Margin Feedback (`叁 · 会话`)

- **Editorial Workbook Layout & Live SSE**: Conversation turns render like an annotated language workbook—token-by-token Server-Sent Events (`POST /api/chat`) stream in real time, clearly distinguishing normal replies (`教师`), interrupted streams (`教师 · 回复中断`), and offline fallbacks (`教师 · 备用回复`).
- **7 Levels & Role-Play Scenarios**: Practice free discussion (with rotating anti-cliché topic directions) or structured scenarios (*Ordering Coffee*, *Airport Check-in*, *Asking Directions*, *Hotel Reception*, *Job Interview*).
- **Real-Time Bilingual Margin Analysis (`POST /api/analyze`)**: Automatically evaluates each completed exchange in the side panel (or bottom drawer on mobile), returning idiomatic bilingual translation, a 0–100 grammar score with concrete corrections and polite native phrasing, assistant reply structure insights, 2–4 IPA vocabulary cards, and 3 progressive next-turn suggestions.

### Contextual Tutor & Speech Fallback (`答疑助手` & `/api/tts`)

- **Workspace-Isolated Ask Drawer**: Click any word in a dialogue bubble, select a sentence, or click *Ask Teacher* inside a lesson or cloze card to open a streaming Chinese tutor (`POST /api/ask`). Switching workspaces automatically closes the drawer and isolates drafts/history per scope.
- **Browser-First Speech + Optional MiMo WAV Fallback**: Uses native Web Speech synthesis (`en-US` / `en-GB`, `0.5x–1.5x` speed) first; when unavailable, falls back seamlessly to `POST /api/tts` (validating complete `RIFF/WAVE` chunks before playback). Voice input (`SpeechRecognition`) is built into the conversation composer on supported browsers.

---

## Getting Started

### Option 1: Prebuilt Single Binary + `systemd`

Download the release archive for your platform (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`, `aarch64-apple-darwin`, `x86_64-apple-darwin`, or `x86_64-pc-windows-msvc`) from [GitHub Releases](https://github.com/snakedreamy/lingolevel-ai/releases) and verify `SHA256SUMS.txt`:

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

Edit `/opt/lingolevel/.env.local` with your provider API key and models (see [Provider & Speech Configuration](#provider--speech-configuration)), then create `/etc/systemd/system/lingolevel.service`:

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

Open `http://127.0.0.1:59100`.

### Option 2: Multi-Arch `FROM scratch` Container (`ghcr.io` / Docker / Podman)

Published images (`linux/amd64` and `linux/arm64`) use a shell-less `FROM scratch` runtime (`USER 65532:65532`) compatible with `--read-only`:

```bash
cp .env.example .env.local
# Edit .env.local — do NOT wrap values in quotes when using --env-file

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

Or build the container image locally:

```bash
docker build -t lingolevel-ai .
docker run --rm --read-only --env-file .env.local -p 127.0.0.1:59100:59100 lingolevel-ai
```

### Option 3: Build & Develop from Source

**Prerequisites**: Node.js `>= 22.19` (Node 24 recommended) and Rust stable (`edition = 2024`, Rust `1.85+`).

```bash
npm ci --ignore-scripts --no-audit --no-fund
npm run build
cargo build --manifest-path backend/Cargo.toml --release --locked

cp .env.example .env.local
# Fill in PROVIDER, API_KEY, CHAT_MODEL, and ANALYZE_MODEL in .env.local
./backend/target/release/lingolevel
```

For frontend hot-reload during development, start the Rust backend on `127.0.0.1:59100` and run `npm run dev` (Vite proxies `/api` to `http://127.0.0.1:59100`).

---

## Provider & Speech Configuration

Configuration precedence: **process environment variables > `.env.local` > `.env`**. Only models listed in `*_CHAT_MODEL`, `*_ANALYZE_MODEL`, and the optional comma-separated `*_MODELS` allowlist are selectable in the UI.

### 1. OpenAI Official / DeepSeek / Groq / Local Ollama (`PROVIDER=openai`)

```ini
# OpenAI
PROVIDER=openai
OPENAI_API_KEY=sk-...
OPENAI_BASE_URL=https://api.openai.com/v1
OPENAI_CHAT_MODEL=gpt-4o-mini
OPENAI_ANALYZE_MODEL=gpt-4o-mini
OPENAI_MODELS=gpt-4o-mini,gpt-4.1-mini

# Or DeepSeek:
# OPENAI_BASE_URL=https://api.deepseek.com/v1
# OPENAI_CHAT_MODEL=deepseek-chat
# OPENAI_ANALYZE_MODEL=deepseek-chat

# Or Self-hosted Ollama (local HTTP):
# OPENAI_API_KEY=ollama
# OPENAI_BASE_URL=http://127.0.0.1:11434/v1
# OPENAI_CHAT_MODEL=llama3.1
# OPENAI_ANALYZE_MODEL=llama3.1
```

### 2. Anthropic Claude (`PROVIDER=anthropic`)

```ini
PROVIDER=anthropic
ANTHROPIC_API_KEY=sk-ant-...
ANTHROPIC_BASE_URL=https://api.anthropic.com
ANTHROPIC_CHAT_MODEL=claude-sonnet-4-5
ANTHROPIC_ANALYZE_MODEL=claude-haiku-4-5
ANTHROPIC_MODELS=claude-sonnet-4-5,claude-haiku-4-5
```

### 3. Optional Server-Side Speech Fallback (`TTS_PROVIDER=mimo`)

```ini
TTS_PROVIDER=mimo
MIMO_TTS_API_KEY=sk-...
MIMO_TTS_BASE_URL=https://api.xiaomimimo.com/v1
MIMO_TTS_MODEL=mimo-v2.5-tts
MIMO_TTS_VOICE_ZH=冰糖
MIMO_TTS_VOICE_EN_US=Mia
MIMO_TTS_VOICE_EN_GB=Mia
```

### Runtime Parameters Reference

| Variable | Default | Description |
|---|---|---|
| `BIND_HOST` / `PORT` | `127.0.0.1` / `59100` | TCP bind IP and port (`0.0.0.0` inside containers). |
| `TRUST_PROXY` | *(empty)* | Comma-separated trusted proxy IPs/CIDRs (e.g. `127.0.0.1,::1`). Never trusts `X-Forwarded-*` when empty. |
| `OPENAI_PROXY` / `ANTHROPIC_PROXY` / `MIMO_TTS_PROXY` | *(empty)* | Explicit per-service outbound proxy (`http://`, `https://`, `socks5://`, `socks5h://`). System proxy env vars are ignored. |
| `REQUEST_TIMEOUT_MS` | `180000` | End-to-end upstream LLM request deadline in milliseconds. |
| `MAX_OUTPUT_TOKENS` | `32768` | Maximum tokens requested per upstream completion. |
| `MAX_CONTEXT_MESSAGES` | `12` | Recent dialogue messages forwarded as conversational memory. |
| `FILL_BLANK_BATCH_SIZE` / `FILL_BLANK_ATTEMPTS` | `10` / `2` | Card generation batch size and structured-output validation retries. |
| `TTS_MAX_TEXT_CHARS` / `TTS_TIMEOUT_MS` | `5000` / `30000` | UTF-16 length cap and timeout for `POST /api/tts`. |

---

## Reverse Proxy & Public Deployment Hardening

`lingolevel` is designed for single-learner local or private-network (`Tailscale` / `WireGuard`) use and **does not include built-in user login**. Its built-in rate limiters (`30 req/min` across AI study routes, `120 req/min` for `/api/tts`, IPv6 `/56` aggregation) protect against accidental loops, **not** unauthenticated internet traffic.

Before exposing `lingolevel` on a public domain:

1. Keep `BIND_HOST=127.0.0.1` so the raw port cannot bypass your proxy.
2. Terminate HTTPS and enforce authentication at your reverse proxy (e.g., Caddy `basic_auth`, Authelia, or Cloudflare Access), and disable response buffering for SSE (`/api/chat`, `/api/ask`).
3. Set `TRUST_PROXY=127.0.0.1,::1` (matching your exact proxy IP/CIDR) so rate limiting and HTTPS `Origin` scheme validation inspect the proxy's forwarded headers securely.

Example **Caddyfile**:

```caddyfile
lingo.example.com {
    basic_auth {
        learner $2a$14$REPLACE_WITH_CADDY_HASH_PASSWORD_OUTPUT
    }
    reverse_proxy 127.0.0.1:59100
}
```

---

## Verification & Architecture

```text
lingolevel-ai/
├── backend/                    # Single-binary Rust/Axum server (#![forbid(unsafe_code)])
│   ├── build.rs                # Embeds dist/**, curriculum.json, and git short commit
│   ├── Cargo.toml
│   └── src/
│       ├── main.rs             # CLI (--version, --healthcheck), /healthz, CSP & security headers
│       ├── assets.rs           # Zero-copy embedded SPA & sandboxed SVG asset server
│       ├── config.rs           # .env.local/.env/env validation & sanitized PublicConfig
│       ├── limiter.rs          # Same-origin Origin/Fetch-Metadata guard, CIDR proxy chain & quotas
│       ├── routes.rs           # /api/{server-config,chat,ask,analyze,fill-blank,learning-*,tts}
│       ├── lessons.rs          # Curriculum DAG loader, practice prompt & rubric validation
│       ├── fill_blank.rs       # Cloze normalization, deduplication & 60-card fallback bank
│       ├── prompts.rs          # 7-level speaking personas, scenarios & contextual tutor prompts
│       └── provider/           # OpenAI-compatible, Anthropic Messages, SSE parser & MiMo WAV TTS
├── src/                        # React 19 + TypeScript + Tailwind CSS v4 SPA
│   ├── components/             # AppShell, SystemLearning, FillBlankPractice, ChatWorkspace, AskAssistant
│   ├── data/                   # Single source of truth: 80 concepts, 80 lessons, levels & scenarios
│   ├── hooks/                  # Versioned localStorage session & preference hooks
│   └── lib/                    # Same-origin SSE client, Markdown sanitizer, speech & fallback TTS
├── scripts/
│   ├── export-curriculum.ts    # Validates curriculum graph & SHA-256 ID digest -> curriculum.json
│   └── check-licenses.mjs      # Verifies permissive npm dependency licenses
└── tests/
    ├── smoke.py                # Zero-external-call loopback mock server & 8-endpoint HTTP smoke test
    └── browser_smoke.py        # Playwright Chromium E2E suite (1366px desktop & 390px mobile)
```

Run the full local verification suite (uses only a local loopback mock model—never reads `.env.local` or consumes real API quota):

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
# Optional full headless Chromium desktop + mobile E2E:
python3 tests/smoke.py --binary backend/target/release/lingolevel --browser /usr/bin/google-chrome
```

---

## FAQ

- **Where is my learning progress stored?**
  All course progress, spaced-review dates, active cloze sets, and the current conversation snapshot are stored exclusively in your browser's `localStorage` under the current origin (`scheme + hostname + port`) with zero server-side database or cloud sync.
- **Why does a third-party transit relay return fallback replies (`教师 · 备用回复`)?**
  Some transit relays advertise Anthropic `/v1/messages` support while only routing OpenAI `/v1/chat/completions`, or issue HTTP redirects. Switch `PROVIDER=openai` with the relay's final `/v1` URL and OpenAI-format model IDs, and check `lingolevel` stderr logs for the exact static failure category (e.g. `upstream authorization failed` or `invalid structured reply`).
- **How do I check the deployed binary version or container health?**
  Run `lingolevel --version` (or inspect *Settings → 服务连接信息* in the web UI) and `lingolevel --healthcheck` (or `GET /healthz`).

---

## License

Released under the [MIT License](./LICENSE).
