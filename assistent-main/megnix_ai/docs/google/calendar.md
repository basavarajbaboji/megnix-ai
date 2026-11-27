# Google Calendar

Purpose: Manage Google Calendar events, schedules, RSVPs, and secondary calendars.

## Rules
- Use RFC3339 format for start/end times.
- Confirm before `delete_calendar_event` or `clear_primary_calendar`.
- List or search events before updating or deleting.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `list_upcoming_events` | Read | List upcoming schedule | optional `max_results` (int) |
| `get_calendar_event` | Read | Full event details | `event_id` (string) |
| `search_events` | Read | Search events by text | `query` (string) |
| `list_calendars` | Read | List all user calendars | None |
| `create_event` | Confirm | Create event | `summary`, `start`, `end` (strings); optional `description`, `attendees` (array) |
| `update_event` | Confirm | Edit/reschedule event | `event_id` (string) |
| `delete_calendar_event` | Confirm | Delete event | `event_id` (string) |
| `respond_to_event` | Confirm | RSVP accept/decline/tentative | `event_id`, `response` (strings) |
| `create_calendar` | Confirm | Create secondary calendar | `summary` (string) |
| `clear_primary_calendar` | Confirm | Clear all primary events | None |

## Custom Tools (for unlisted operations)

For any Calendar operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_operations","params":{"service":"calendar","query":"quick add"}}</cmd>
```

Then execute using the discovered operation name:

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"calendar","operation":"events.quickAdd","parameters":{"calendarId":"primary","text":"Doctor tomorrow 3pm"}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"create_event","params":{"summary":"Team Sync","start":"2026-08-01T10:00:00Z","end":"2026-08-01T11:00:00Z"}}</cmd>
```
