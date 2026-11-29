# Canvas Calendar Feed

## Scope

Canvas is used only as a deadline source. Course Planner does not import Canvas courses,
authenticate to Canvas, or submit assignments. The feed is a Canvas Calendar Feed (`.ics`).

## Secure URL lifecycle

1. The user enters the feed URL on Windows.
2. Rust validates an absolute `https://` URL with a host and no embedded username/password.
3. The URL is written to **Windows Credential Manager** through `keyring`:
   - service: `Course Planner`
   - user: `canvas-calendar-feed-url`
4. SQLite stores only `canvas_feed_last_sync` and `canvas_feed_refresh_minutes`.
5. `get_canvas_feed_status` returns `configured`, host, last-sync timestamp, refresh interval, and
   secure-storage availability. It never returns the URL.
6. Removing the feed deletes the credential and the last-sync timestamp.

The URL is never logged, never passed to the frontend after saving, never written to SQLite, and
never included in LAN synchronization payloads.

## Fetching

- Rust `reqwest` with rustls, 25-second timeout, 12 MiB response cap.
- Only `https://` is accepted.
- A non-ICS response (for example an expired/login page) fails with an actionable error.
- The response is passed to the same pure ICS parser used by pasted feeds.
- Import uses Canvas UID upsert, preserving manual submission status.
- A single-flight guard prevents concurrent manual and automatic refresh.

## Automatic and manual refresh

- Manual: **Sync now** on the Canvas page.
- Automatic on Windows: a background task starts after app startup, checks every minute, and syncs
  when `last_sync` is older than the configured interval (`15`, `30`, `60`, `120` minutes).
- `0` disables automatic refresh; manual sync still works.
- Success emits `canvas-feed-synced`; failure emits `canvas-feed-sync-failed` with a safe message.
- The Canvas page listens to `canvas-feed-synced` and reloads deadlines.

## Platform boundary

- Windows: URL configuration, secure storage, fetch, parse, import.
- Android: no URL configuration and no feed URL exposure. Android uses pasted ICS text.
- Parsed deadline records are ordinary synchronized schedule data; the URL is not.

## Verification

- URL validation tests: HTTPS accepted; HTTP, relative URLs, and userinfo rejected.
- Windows Credential Manager round-trip test: write, read, delete.
- Manual command verification through the WebView2 debug protocol: invalid URL rejected, credential
  configured, status returns only `127.0.0.1`, connection failure is actionable, credential removed.
- Canvas page feed card rendered on Windows with a password-type URL field.
