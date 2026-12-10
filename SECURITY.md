# Security Policy

## Supported Versions

PulseForge is pre-1.0; security fixes land on the latest `main` release line.

| Version | Supported |
| --- | --- |
| 0.6.x | ✅ |
| < 0.6 | ❌ |

## Reporting a Vulnerability

Please **do not open a public issue** for a security problem.

Report it privately through GitHub Security Advisories:

1. Go to <https://github.com/SudhirDevOps1/PulseForge/security/advisories/new>
2. Describe the issue, the affected version/commit, and reproduction steps.
3. Include logs or a proof of concept if you have them - but never real user data.

You can expect an acknowledgement within 72 hours, a triage decision shortly after, and a coordinated disclosure once a fix is available. Credit is given in the advisory unless you prefer to stay anonymous.

## Scope

Areas of particular interest:

- The WakaTime-compatible loopback server (`127.0.0.1:7777`) - DNS rebinding, CORS, body limits.
- The local query API (`127.0.0.1:5001`, opt-in via `PULSEFORGE_LOCAL_API=1`).
- Encrypted backup export/import (AES-256-GCM + PBKDF2).
- Tauri IPC command surface and capability permissions.
- Markdown/Mermaid/OCR rendering (XSS).
- Dangerous URL schemes and external link opening.

## Security Design Notes

- The loopback servers bind strictly to `127.0.0.1` and validate `Host`/`Origin` headers.
- Backups use AES-256-GCM with PBKDF2-HMAC-SHA256 (100,000 iterations), a random 16-byte salt and a 12-byte IV.
- `style-src 'unsafe-inline'` is required by the bundled Tailwind/inline-style UI; `script-src` stays strict (`'self'`).
- `withGlobalTauri` is disabled so the IPC surface is only reachable through the bundled module imports.
- No telemetry: the app does not send analytics or crash reports anywhere.
