# AI Activity Review

## Scope

Windows-only. The AI feature extracts candidate calendar activities from text and requires explicit
per-item approval before anything is written to the calendar. It is not an autonomous agent.

Current inputs:

1. pasted email/message text;
2. cached Windows mail body selected from the AI page. The body is retrieved from the .NET sidecar
   by the Rust backend, sent to the configured AI provider, and never placed in the webview or LAN
   sync bundle.

## Provider

- OpenAI-compatible `POST {baseUrl}/chat/completions`.
- Base URL must be HTTPS; `http://localhost`/`127.0.0.1` is allowed for local testing.
- API key is stored in Windows Credential Manager (`Course Planner AI`), never in SQLite or the
  webview.
- Model is user-configurable.
- Request timeout: 60 seconds.
- Input limit: 20,000 characters.

## Output contract

The model must return JSON:

```json
{
  "activities": [
    {
      "title": "Project meeting",
      "description": "Discuss milestones",
      "location": "Room 3",
      "startAt": "2026-09-01T09:00:00+08:00",
      "endAt": "2026-09-01T10:00:00+08:00",
      "confidence": 0.9
    }
  ]
}
```

Validation:

- activities must be an array; at most 20 are used;
- title required;
- start/end must be RFC 3339;
- end must be after start;
- confidence is clamped to 0–1;
- no date is inferred from the model's imagination; the prompt requires explicit dates.

## Storage

Schema v9:

- `ai_activity_suggestions` — structured candidate activities and review state
  (`pending`/`accepted`/`rejected`), optional created `event_id`, timestamps.
- `ai_runs` — provider, model, purpose, prompt/response SHA-256 hashes, status and non-sensitive
  error code.

Raw prompt/response text is **not stored**. The audit trail stores hashes only. The pasted text is
sent to the configured provider for that request.

`cleanup_ai_data(retentionDays)` deletes reviewed suggestions and AI runs older than the retention
window; pending suggestions are never deleted by cleanup. The Settings “Clean up now” action calls
both mail-cache cleanup and this AI cleanup using the configured raw-AI retention days.

## Review

- Pending suggestions are listed with confidence and time range.
- “Add to calendar” creates a personal event, then marks the suggestion accepted with the event ID.
  If marking fails, the created event is deleted.
- “Reject” marks the suggestion rejected and creates no event.
- No AI result is added automatically.

## Privacy boundary

- Windows-only; Android has no AI page or commands.
- API key stays in Windows Credential Manager.
- Raw email bodies are not synced to Android.
- No raw AI text is sent through LAN sync (sync bundle contains schedule data only).
- No background AI classification yet.

## Verification

- 32 Rust tests pass, including JSON validation, URL safety and suggestion/audit storage.
- End-to-end with a local OpenAI-compatible mock:
  - configured a localhost provider and key;
  - analyzed text;
  - two suggestions were stored as pending;
  - accepting one created a calendar event and set `eventId`;
  - rejecting the other created no event;
  - audit run recorded success and hashes.
- Cached-email pipeline with a seeded SQLite body and the mock provider:
  - `list_cached_mail` returned the cached message with `hasBody: true`;
  - `analyze_cached_email` read the body through the mail service and produced two suggestions with
    `sourceKind: email` and the email UID as `sourceRef`;
  - accepting one created an event.
- A real OpenAI/Microsoft-hosted provider was not called; no external API key was used.
