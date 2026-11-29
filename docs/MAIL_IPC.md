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
| `get_retention` | Email days, raw AI days, automatic cleanup |
| `set_retention` | Validate and persist retention (1–3650 days) |
| `cleanup` | Cleanup entry point; currently reports no local email cache |
| `shutdown` | Graceful service stop |

## Storage

- Settings: `%LOCALAPPDATA%\CoursePlannerMail\settings.json`
- No OAuth tokens are stored yet.
- No email database exists yet.
- Logs never include email content.

## Current limitations

This round implements the process boundary, lifecycle, health, configuration, authentication status
and retention contract. **OAuth (MSAL), IMAP/Graph fetching, local email cache, attachments and
background cleanup of real email rows are not implemented yet.** The UI explicitly says OAuth/IMAP is
not implemented; it does not claim a connected mailbox.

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
