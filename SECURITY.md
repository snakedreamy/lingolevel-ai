# Security Policy

## Supported Versions

Only the latest release on `main` receives security fixes:

| Version | Supported |
| ------- | --------- |
| `0.2.x` | Yes       |
| `< 0.2` | No        |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, open a private report via **[GitHub Security Advisories](https://github.com/snakedreamy/lingolevel-ai/security/advisories/new)** and include:

1. Affected version (`lingolevel --version` or the version shown under Settings → Server Info) and deployment topology (local loopback, LAN container, or HTTPS reverse proxy).
2. A minimal, self-contained proof of concept or reproduction steps (with all real API keys and tokens redacted).
3. Impact assessment (e.g., credential exposure, CSP bypass, cross-origin CSRF/quota abuse, or denial of service).

Reports are triaged on a best-effort basis.

## Operational Security Baseline

By design, the native `lingolevel` binary binds to `127.0.0.1:59100` without built-in multi-user authentication for zero-friction personal study on trusted loopback. Before exposing `lingolevel` beyond loopback or onto the public internet:

1. **Keep API keys strictly on the server** (`.env.local` or container runtime secrets). Never embed tokens in `*_BASE_URL` userinfo or query parameters (`lingolevel` rejects URLs containing credentials or query strings at startup).
2. **Terminate TLS and enforce authentication at your reverse proxy** (Caddy `basic_auth`, Authelia, Cloudflare Access, Tailscale, or WireGuard). Single-process per-IP rate limiting (`30 req/min` for AI study routes, `120 req/min` for TTS) mitigates accidental loops and local abuse, **not** unauthenticated public exposure of paid LLM keys.
3. **Configure `TRUST_PROXY` explicitly**: leave `TRUST_PROXY` empty unless running behind a reverse proxy that overwrites `X-Forwarded-For`, and list **only** the exact proxy IPs/CIDRs (e.g., `127.0.0.1,::1`).
