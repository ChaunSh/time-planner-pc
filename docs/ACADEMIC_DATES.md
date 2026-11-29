# Academic Dates and Holidays

Course Planner stores semester-level academic dates separately from calendar events and course
sessions.

## Kinds

| Kind | Purpose |
|---|---|
| `holiday` | Suppresses normal course occurrences on those dates. |
| `special_teaching` | Overrides a holiday for that date and keeps/creates teaching. |
| `exam` | Exam period; rendered as an all-day calendar event. |
| `academic` | Other academic date; rendered as an all-day event. |

## Data

`semester_dates`:

- `id` UUID
- `semester_id` FK, cascades with the semester
- `kind`
- `start_date`, `end_date` (`YYYY-MM-DD`)
- `title`, `notes`
- timestamps

## Calendar behavior

1. Recurring course sessions are expanded by teaching weeks.
2. An occurrence is skipped when its date is a holiday, unless the same date is also a
   `special_teaching` date.
3. Every academic date range is projected as one all-day calendar item per day.
4. Holiday items use the error color family; special teaching uses tertiary; exam uses existing exam
   styling.
5. Explicit schedule exceptions (moved/make-up) still render on their chosen dates.

## UI and validation

Semester cards expose **Academic dates**. The dialog supports holiday, special teaching day, exam
period and academic date, a date range, title and notes. Ranges must be valid and end on/after start;
titles are required.

## Verification

- Backend test: holiday and exam creation, list, invalid range rejection, delete.
- Running app: a holiday removed the Monday course and displayed the holiday chip; adding a special
  teaching day on the same date restored the course while keeping both academic chips.
- Dialog rendered all four types and the date/title/notes fields.
