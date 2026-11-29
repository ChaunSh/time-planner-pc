# Schedule Exceptions

Course Planner keeps the recurring `class_sessions` rule unchanged when a single meeting changes.
A `schedule_exceptions` row references a class session and one original occurrence date.

## Types

| Type | Effect in the calendar |
|---|---|
| `cancelled` | Removes the occurrence. |
| `moved` | Removes the original occurrence and renders the replacement date/time/room. |
| `makeup` | Keeps the original occurrence and renders an additional occurrence. |

## Fields

- `id` UUID
- `class_session_id` FK, cascades when the course/session is deleted
- `original_date` `YYYY-MM-DD`
- `exception_type` `cancelled` / `moved` / `makeup`
- `new_date`, `new_start_time`, `new_end_time`, `new_classroom` for moved/makeup
- `note`
- timestamps

`UNIQUE(class_session_id, original_date)` prevents duplicate exceptions for one occurrence.

Course edits preserve the IDs of retained class sessions and update them in place. Exceptions
therefore survive editing a course's name, room or time. Removing a session deletes only that
session's exceptions. Creating a new session starts with no exceptions.

## Validation

- Original date must be `YYYY-MM-DD`.
- Moved/make-up require a new date and valid start/end times; end must be after start.
- Unknown types are rejected.
- Note and classroom length limits are enforced.
- Original recurring rule is never rewritten.

## UI

The course card exposes **Schedule exceptions**. The dialog lets the user choose a class session,
the original date (defaults to the next matching weekday), cancellation/move/make-up, replacement
date/time/room and a note. Existing exceptions are listed and can be deleted.

## Calendar projection

`courseSessionsToCalendarEvents(courses, semester, exceptions)` first expands normalized teaching
weeks, then applies exceptions by `sessionId + originalDate`. Moved/make-up entries are added with
the same course styling; exceptions remain non-editable through the personal-event dialog.

## Verification

- Backend tests: create cancelled + moved exceptions, duplicate rejection, list, delete.
- Running app: week 13 cancellation produced 0 courses; week 14 moved produced 1; week 15 makeup
  produced 2 (normal + extra). Test rows were removed.
- Exception dialog rendered session picker, original date, type options and note.
