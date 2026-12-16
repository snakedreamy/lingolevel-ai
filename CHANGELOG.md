# Changelog

All notable changes to `lingolevel-ai` are documented in this file. Published release sections are append-only; newer releases are added at the top.

## [0.2.0] - 2026-12-16

### Highlights

- **Single-Binary Self-Hosted Backend (`Rust / Axum 0.8` + Embedded SPA & Curriculum)**:
  - Replaces the Node.js / Express runtime and server-side npm dependency tree with a single `#![forbid(unsafe_code)]` Rust executable (`lingolevel`) that embeds the built React SPA (`dist/`) and verified curriculum bundle (`backend/generated/curriculum.json`) at compile time (`backend/build.rs`).
  - Eliminates Node.js from production deployments and supports zero-disk-write `--read-only` `FROM scratch` containers (`USER 65532:65532`) with a built-in CLI probe (`lingolevel --healthcheck` against `GET /healthz`) and runtime version metadata (`lingolevel --version` and `/api/server-config`).
  - Uses clean, versioned browser-local storage keys (`lingolevel_system_learning`, `lingolevel_fill_blank_session`, `lingolevel_chat_session`, `lingolevel_prefs`, `lingolevel_theme`) without legacy compatibility shims.

### Breaking Changes (from `0.1.0`)

- **Production runtime & bind address**: Node.js (`npm start` / `dist/server.cjs`) is removed from production; run the self-contained `lingolevel` binary directly. `BIND_HOST` now defaults to loopback `127.0.0.1` instead of `0.0.0.0`.
- **Clean browser storage & strict API contracts**: Browser `localStorage` keys drop the legacy `_v1` suffix (`lingolevel_system_learning`, `lingolevel_fill_blank_session`, `lingolevel_chat_session`) and remove legacy ID-less analysis / `system`-role message shims; `POST /api/chat` rejects empty `messages: []` and `POST /api/fill-blank` requires an integer `count` (`3..=20`).
- **Security, Rate-Limiting & Protocol Hardening**:
  - Enforces strict `Content-Security-Policy` (`default-src 'self'; script-src 'self'; style-src 'self'`, zero `'unsafe-inline'` scripts via pre-paint `/theme.js`, plus sandboxed CSP on standalone `.svg` assets), `Permissions-Policy` (scoping `microphone=(self)` and `clipboard-write=(self)` while blocking unused device APIs), `X-Frame-Options: DENY`, and `Cross-Origin-Resource-Policy: same-origin`.
  - Adds Fetch Metadata (`Sec-Fetch-Site`) and `Origin` authority validation on `POST /api/*` to prevent cross-site / cross-port quota abuse against loopback or LAN deployments.
  - Hardens `TRUST_PROXY` CIDR client IP extraction (`backend/src/limiter.rs`) to scan `X-Forwarded-For` right-to-left from trusted peers without falling back to the proxy's own IP when untrusted clients prepend malformed values, while keeping AI study (`30 req/min`) and TTS (`120 req/min`) rate-limit pools isolated and aggregating IPv6 clients by `/56`.
  - Disables inherited environment proxies and HTTP redirects (`Policy::none()`) on outbound OpenAI-compatible, Anthropic Messages, and MiMo TTS clients, validates RIFF/WAVE audio chunks before forwarding `/api/tts` bytes, and emits secret-free diagnostic status logs.
- **Brand Identity, Teaching Data & Open-Source Governance**:
  - Updates the brand mark (`LingoLevel · 连笔 Li`) across the top navigation header (`AppShell.tsx`), vector/ICO favicons (`public/favicon.svg`, `public/favicon.ico`, `public/logo.svg`), PWA manifest (`public/manifest.webmanifest`), and adaptive light/dark README banners (`docs/images/`).
  - Separates interrupted SSE replies (`教师 · 回复中断`) from fallback replies (`教师 · 备用回复`), isolates `AskAssistant` drafts across workspace switches, and completes grammatical `imitation.example` / `translation` pairs across all 60 fallback fill-in-the-blank cards (`backend/src/fill_blank.rs`).
  - Adds bilingual documentation (`README.md` & `README.zh-CN.md`), `SECURITY.md`, `.github/CONTRIBUTING.md`, issue/PR templates, `deny.toml` (`cargo-deny`), `scripts/check-licenses.mjs`, Dependabot Cargo coverage, and multi-platform release + multi-arch `ghcr.io` workflows (`ci.yml`, `release.yml`).

## [0.1.0] - 2026-11-03

Initial public release under the `MIT` license (`TypeScript / Express + React / Vite`).

### Highlights

- Three browser-local study workspaces: 80-lesson systematic curriculum (`壹 · 课程`), 3–20 card AI cloze practice (`贰 · 填空`), and 7-level scenario-driven streaming conversation with real-time bilingual analysis (`叁 · 会话`) plus contextual tutor drawer (`答疑助手`).
- Server-owned OpenAI-compatible and Anthropic Messages adapters with browser-first Web Speech and optional MiMo server-side TTS fallback.
