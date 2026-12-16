# Contributing to LingoLevel AI

Thank you for your interest in **LingoLevel AI**!

LingoLevel AI is a single-binary self-hosted English learning coach (`Rust/Axum + React/TypeScript`) shared under the [MIT License](../LICENSE).

## Scope & Architecture Boundaries

To keep the codebase cohesive, fast, and zero-database:

- **Single source of truth for curriculum**: All 80 concepts and lessons live in `src/data/` and are validated and exported to `backend/generated/curriculum.json` during `npm run build`, then embedded directly into the Rust binary at compile time. Never maintain a duplicate curriculum file by hand.
- **Browser-local state & zero database**: Learning progress, cloze snapshots, and the active conversation turn live strictly in bounded browser `localStorage` (`version: 1` schemas). Multi-user accounts, server-side databases, and cloud sync are out of scope.
- **Strict security posture**: `#![forbid(unsafe_code)]`, zero inline scripts (`Content-Security-Policy: script-src 'self'`), server-only API keys, no outbound HTTP redirects carrying credentials, and same-origin `Origin` / Fetch Metadata enforcement on `POST /api/*`.

## Reporting Bugs or Security Issues

- **Reproducible bugs**: Open a [Bug Report](https://github.com/snakedreamy/lingolevel-ai/issues/new?template=bug_report.yml) with minimal reproduction steps, `lingolevel --version`, and sanitized configuration details. **Never paste real API keys or `.env.local` secrets.**
- **Security vulnerabilities**: Do **not** open a public issue. Follow [SECURITY.md](../SECURITY.md) to report privately via GitHub Security Advisories.

## Local Verification Before Submitting a Pull Request

Keep diffs minimal, focused, and free of unrelated dependencies. Every change must pass the full verification suite locally with zero warnings:

```bash
npm ci --ignore-scripts
npm run lint:licenses
npm run lint
npm test
npm run build

cargo fmt --manifest-path backend/Cargo.toml -- --check
RUSTFLAGS="-D warnings" cargo clippy --manifest-path backend/Cargo.toml --all-targets --locked
RUSTFLAGS="-D warnings" cargo test --manifest-path backend/Cargo.toml --locked
RUSTFLAGS="-D warnings" cargo build --manifest-path backend/Cargo.toml --release --locked

python3 tests/smoke.py --binary backend/target/release/lingolevel
```
