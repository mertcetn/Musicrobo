# Security Policy

## Supported Versions

Musicrobo is currently in active pre-1.0 development on Windows. Security fixes
are applied to the latest revision on the default branch:

| Version | Supported |
| --- | --- |
| `0.1.x` / `master` (Windows 10 Build 20348+ & Windows 11) | Yes |
| Earlier revisions | No |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, submit a private report via GitHub Security Advisories:

- [Report a vulnerability privately](https://github.com/mertcetn/Musicrobo/security/advisories/new)

When reporting, please include:

- A clear description of the issue and potential impact
- Steps to reproduce or a minimal proof of concept
- Affected component (for example, `musicrobo-daemon`, `musicrobo-studio`, `musicrobo-lyrics`, or Style Script parser)
- Environment details (Windows version, commit hash, and relevant configuration)

### Response Expectations

- **Initial acknowledgment:** Within 72 hours (best effort for a maintainer-run open-source project)
- **Triage and update:** Within 7 days once reproduced
- **Disclosure:** Please allow reasonable time for a fix and release before public disclosure

## Security Boundaries and Trust Model

For context when reviewing or testing Musicrobo:

- **Windows Desktop & Media APIs:** `musicrobo-daemon` attaches a DirectComposition layer behind desktop icons (`Progman`/`WorkerW`), reads active media session metadata and thumbnails via Windows SMTC, and captures render audio via WASAPI Process Loopback.
- **External Network Requests:** Track metadata (artist, title, album, duration) is sent over HTTPS (`NativeTls` with platform root verification) to `https://api.lrcmux.dev/get` and, on fallback, `https://lrclib.net`. No API keys or accounts are required.
- **Local Files & Caching:** Configuration and presets live under `%APPDATA%\Musicrobo\`, and lyrics cache entries (`v4-*.json`) live under `%APPDATA%\Musicrobo\lyrics_cache\`.
- **Untrusted Input Handling:** Custom SVG documents are parsed locally via `usvg`/`resvg` without network resolution. Style Scripts run in a sandboxed expression evaluator (`musicrobo-core`).
- **Optional Local Sidecar:** If a user manually places `%APPDATA%\Musicrobo\aligner\musicrobo-aligner.exe`, `musicrobo-lyrics` invokes it locally for plain-lyrics alignment. Do not install untrusted binaries into that path.
