# LAN Pairing and Synchronization

## Current implementation (Windows)

- Manual peer address + port.
- mDNS advertisement of `_courseplanner._tcp.local.` with device ID, name and certificate
  fingerprint; discovery returns nearby devices for one-click address/port/fingerprint fill.
- HTTPS server on a free port from `47654` onward, bound to all interfaces.
- Self-signed device certificate generated with `rcgen`; private key stored in Windows Credential
  Manager.
- Six-digit one-time pairing code, five-minute expiry, ten-attempt limit.
- Pairing requires the client to paste the server certificate fingerprint; the client recomputes the
  SHA-256 over the certificate PEM returned by `/info` and compares it with the pasted value before
  submitting the code. It does not trust the server's advertised fingerprint string.
- Pairing returns a random sync token; only its SHA-256 hash is stored in SQLite. The client stores
  the token in Windows Credential Manager.
- Subsequent sync clients pin the server certificate and use `Authorization: Bearer <token>`.
- Endpoints:
  - `GET /info` — device ID/name, certificate and fingerprint (public).
  - `POST /pair` — code + client identity, returns token.
  - `POST /sync?since=<cursor>` — bearer-authenticated incremental `SyncBundle`; merges, returns
    changes after the cursor plus a new cursor.
- Each paired device stores a `sync_cursor`. The client sends records changed since `cursor - 5min`
  (clock-skew overlap) and stores the response bundle's `generatedAt` as the next cursor. The merge
  is idempotent, so overlap is safe.
- Body limit: 16 MiB.
- The server exchanges only the schedule `SyncBundle`; email, credentials and raw AI data are not in
  the type or database path.

## UI

Settings → **LAN synchronization**:

- edit device name
- start/stop the pairing server
- display addresses, port, full certificate fingerprint and pairing code
- pair by address, port, code and fingerprint
- discover nearby devices via mDNS and fill their address/port/fingerprint
- list paired devices, sync now, remove
- display last sync and merge counts

## Verification

- Server started with a generated certificate and one-time code.
- Python TLS client completed `/info`, `/pair` and `/sync`; bearer-authenticated sync round-trip
  succeeded.
- Tauri client paired with a Python HTTPS peer only when the correct certificate fingerprint was
  supplied; a wrong fingerprint was rejected.
- Tauri client sync imported the peer's schedule bundle.
- `export_sync_bundle_since` returned only the semester updated after the cursor; an unchanged event
  was not resent.
- mDNS discovery returned a test-advertised device with ID, name, address, port and fingerprint; the
  Settings UI rendered it and offered a one-click fill.
- All test peers, semesters and tombstones were removed.

## Still required

- Android secure token storage and server transport (currently Windows-only).
- QR-code pairing.
- Explicit replay nonce and mutual-device authentication.
- Conflict-review UI.
- Scheduled background sync.
