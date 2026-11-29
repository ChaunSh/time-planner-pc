# Synchronization Core

This document covers the device-independent merge layer. Network discovery, pairing, TLS transport
and UI are implemented on top of this layer in the next Phase 5 step.

## Scope

Synchronized entities:

- Semesters
- Courses and class sessions
- Personal calendar events and completion state
- Canvas deadlines and manual submission state
- Schedule exceptions
- Semester holidays / academic dates

Never included:

- Email bodies, headers, attachments or accounts
- OAuth tokens, API keys or Canvas feed URLs
- Raw AI prompts/responses
- Windows-private databases or files

## Bundle

`SyncBundle` carries the current schema version, generation time, entity arrays and deletion
tombstones. `export_sync_bundle_since(cursor)` filters entities by RFC 3339 `updated_at` and
tombstones by `deleted_at`. The Tauri commands are:

- `export_sync_bundle`
- `export_sync_bundle_since`
- `merge_sync_bundle`

Both operate only on the shared schedule database.

## Merge policy

- Entity identity is the stable UUID.
- Courses are merged as an aggregate with their sessions; retained session IDs are updated in place,
  so their schedule exceptions remain attached.
- Canvas deadlines are matched by `canvas_uid` to avoid duplicate feed rows.
- Last-write-wins uses RFC 3339 `updated_at`.
- If the local record is newer, the incoming record is skipped and recorded as a conflict; local user
  changes are not silently overwritten.
- Incoming records referencing a missing semester/session are skipped rather than creating dangling
  references.
- Deletions are recorded in `sync_deletions` as tombstones. A tombstone is ignored when the local
  record has a newer update; otherwise the local record is removed and the tombstone is retained for
  propagation.
- The merge is transactional and returns inserted/updated/skipped/deleted counts plus conflict
  messages.

## Verification

- 27 Rust tests pass.
- A source database exported semesters, courses/sessions, events, exceptions and academic dates into
  a target database.
- Merging the same bundle is idempotent (all records skipped).
- Event deletion and semester deletion tombstones propagated; target rows were removed.
- A newer local semester name survived an older remote bundle.

## Still required for the full LAN acceptance

1. Android secure token storage and server transport.
2. mDNS discovery and QR-code pairing.
3. Incremental cursor sync rather than full snapshots.
4. Explicit replay nonce and mutual-device authentication.
5. Conflict-review UI.

Windows manual-IP pairing, certificate pinning, bearer sessions and HTTPS transport are documented in
[LAN_SYNC.md](LAN_SYNC.md).
