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
| `cleanup` | Delete cached envelope metadata older than the email retention window |
| `cache_stats` | Cached email count, last sync and last cleanup |
| `shutdown` | Graceful service stop |

## Storage

- Settings: `%LOCALAPPDATA%\CoursePlannerMail\settings.json`
- MSAL token cache: `%LOCALAPPDATA%\CoursePlannerMail\msal.cache`, DPAPI-encrypted for the current
  Windows user. The cache survives service restarts; no token is sent to the webview.
- Email cache: `%LOCALAPPDATA%\CoursePlannerMail\mail.db` (SQLite, WAL), currently envelope metadata
  only (UID, folder, subject, sender, received time, cached time).
- No email bodies or attachments are stored yet.
- Cleanup deletes cached metadata older than the configured retention window and records
  `last_cleanup_at`.
- Logs never include email content, tokens or full authentication messages.

## Current limitations

This round implements the process boundary, lifecycle, health, configuration, MSAL device-code
authentication, DPAPI token persistence, IMAP Inbox envelope-metadata caching, cache statistics and
retention cleanup for cached metadata. **Full email bodies, attachment download, body search,
background sync, AI classification and raw-AI retention cleanup are not implemented yet.** The UI
says when a mailbox is not signed in and never claims that a mailbox is connected without a real
account.

A real Microsoft 365 sign-in could not be executed in the build environment because no tenant/client
ID or account credentials were provided. The unauthenticated/error paths and the cache/retention
behavior were verified; successful tenant login and live IMAP delivery remain to be tested with a
configured public client and account.

## Security notes

- Device-code login avoids collecting the Microsoft password in the app.
- IMAP uses OAuth2 (`SaslMechanismOAuth2`) with the access token in service memory.
- Only envelope metadata (subject/from/date/UID) is returned to the UI; bodies are not read.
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

For now the bridge resolves:

1. `COURSE_PLANNER_MAIL_SERVICE` environment variable, or
2. the development build path
   `windows-mail-service/bin/Release/net10.0/CoursePlanner.MailService.exe`.

Final packaging must include the service as a Tauri sidecar/external binary and update the resolver.
No installer is produced until the whole goal is complete.
