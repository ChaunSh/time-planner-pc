# Windows Mail Service IPC

## Purpose

Microsoft 365 email is processed by a separate Windows process. The WebView never receives email
bodies, attachments or OAuth tokens. The service is intended to be the only component that owns the
mail account and the local email cache.

## Transport

- Named Pipe, one instance per Tauri app launch:
  `\\.\pipe\courseplanner-mail-<uuid>`
- `PipeOptions.CurrentUserOnly`.
- JSON Lines: one request per connection, one response, then close.
- Request limit: 1 MiB.
- Protocol version: `1`.
- Service version: `0.1.0`.

Request:

```json
{ "id": "uuid", "method": "health", "params": {} }
```

Success:

```json
{ "id": "uuid", "ok": true, "result": { } }
```

Failure:

```json
{ "id": "uuid", "ok": false, "error": "message" }
```

## Methods

| Method | Purpose |
| --- | --- |
| `health` | Protocol/service version and active pipe name |
| `get_config` | Public client ID, tenant, redirect URI, retention settings |
| `set_config` | Validate and persist the public client configuration |
| `auth_status` | Configured/authenticated/account state |
| `start_auth` | MSAL device-code sign-in; returns user code and verification URL |
| `sign_out` | Remove cached accounts |
| `sync_now` | IMAP envelope metadata for the ten most recent Inbox messages |
| `get_retention` | Email days, raw AI days, automatic cleanup |
| `set_retention` | Validate and persist retention (1–3650 days) |
| `get_sync_status` | Background interval, last/next sync, in-progress state |
| `set_sync_interval` | Validate and persist 1–1440 minute background interval |
| `cleanup` | Delete cached envelope metadata/body older than the email retention window |
| `cache_stats` | Cached email count, last sync and last cleanup |
| `list_cached_emails` | Cached envelope metadata for the AI review page |
| `read_cached_email` | Body text for a cached UID (returned only to the Rust backend) |
| `shutdown` | Graceful service stop |

## Background sync

- Startup delay then a repeating loop with a configurable 1–1440 minute interval (default 15).
- Only runs when a public client is configured and MSAL has an account.
- Sync is serialized with a semaphore; concurrent IPC `sync_now` calls do not overlap.
- After a successful sync, automatic cleanup runs at most once every 24 hours when enabled.
- Failures are caught and retried at the next interval.
- `get_sync_status` exposes `intervalMinutes`, `lastSyncAt`, `nextSyncAt`, `inProgress`, `configured`.

## Storage

- Settings: `%LOCALAPPDATA%\CoursePlannerMail\settings.json`
- MSAL token cache: `%LOCALAPPDATA%\CoursePlannerMail\msal.cache`, DPAPI-encrypted for the current
  Windows user. The cache survives service restarts; no token is sent to the webview.
- Email cache: `%LOCALAPPDATA%\CoursePlannerMail\mail.db` (SQLite, WAL), envelope metadata plus
  plain-text body for the ten most recent Inbox messages fetched during `sync_now`. Bodies are capped
  at 100,000 characters; HTML fallback is stored only if no text body exists.
- `read_cached_email` returns a body only to the Rust backend, never directly to the webview.
- Cleanup deletes cached metadata/body older than the configured retention window and records
  `last_cleanup_at`.
- Logs never include email content, tokens or full authentication messages.

## Current limitations

This round implements the process boundary, lifecycle, health, configuration, MSAL device-code
authentication, DPAPI token persistence, IMAP Inbox metadata/body-text caching, scheduled background
sync, cache statistics, retention cleanup and cached-email AI analysis. **Attachments, HTML rendering,
body search and raw-AI retention cleanup are not implemented yet.** The UI says when a mailbox is not
signed in and never claims that a mailbox is connected without a real account.

A real Microsoft 365 sign-in could not be executed in the build environment because no tenant/client
ID or account credentials were provided. The unauthenticated/error paths, seeded-cache AI pipeline
and cache/retention behavior were verified; live IMAP delivery remains to be tested with a configured
public client and account.

## Security notes

- Device-code login avoids collecting the Microsoft password in the app.
- IMAP uses OAuth2 (`SaslMechanismOAuth2`) with the access token in service memory.
- Only cached body text is returned to the Rust AI layer for extraction; it is never sent to the
  webview or LAN sync. The structured suggestions (not the body) reach the UI.
- Error responses expose Microsoft error codes but not tokens or credentials.
- Token persistence uses DPAPI `CurrentUser`; the cache is not readable by other Windows users.
- Token persistence must remain service-only; it must never be exposed through IPC or the webview.

## Tauri bridge

Commands:

- `start_mail_service`
- `stop_mail_service`
- `mail_service_status`
- `mail_service_call(method, params)`

The bridge launches the sidecar, waits for the pipe, performs health checks and proxies whitelisted
methods. The child process is killed when the app state is dropped.

## Deployment

`scripts/publish-mail-sidecar.ps1` publishes a self-contained single-file service into
`src-tauri/resources/mail-service/`. `tauri.windows.conf.json` includes it as a Windows-only bundle
resource; Android excludes it.

The bridge resolves, in order:

1. `COURSE_PLANNER_MAIL_SERVICE` environment variable;
2. `<resource_dir>/resources/mail-service/CoursePlanner.MailService.exe`;
3. `<resource_dir>/mail-service/CoursePlanner.MailService.exe`;
4. the exe directory candidates;
5. the development build path.

The unbundled release exe started the resource copy successfully. See [BUILDING.md](BUILDING.md).
No installer is produced until the whole goal is complete.
