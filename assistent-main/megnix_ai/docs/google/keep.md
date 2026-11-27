# Google Keep

Purpose: Manage Google Keep notes, checklists, pinning, archiving, and label tags.

## Rules
- Search or list notes (`keep_search_notes` / `keep_list_notes`) before targeting note IDs.
- Confirm before `keep_delete_note`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `keep_list_notes` | Read | List Keep notes | None |
| `keep_get_note` | Read | Read note body/checklist | `note_id` (string) |
| `keep_search_notes` | Read | Search notes by query | `query` (string) |
| `keep_create_note` | Write | Create text note | `body` (string); optional `title` |
| `keep_update_note` | Write | Edit title or body | `note_id` (string) |
| `keep_delete_note` | Confirm | Delete/trash note | `note_id` (string) |
| `keep_archive_note` | Write | Archive note | `note_id` (string) |
| `keep_unarchive_note` | Write | Restore archived note | `note_id` (string) |
| `keep_pin_note` | Write | Pin note to top | `note_id` (string) |
| `keep_add_label` | Write | Add label tag | `note_id`, `label` (strings) |

## Custom Tools (for unlisted operations)

For any Keep operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"keep","operation":"notes.batchDelete","parameters":{"names":["notes/123","notes/456"]}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"keep_create_note","params":{"title":"Project Ideas","body":"1. Build AI agent framework"}}</cmd>
```
