# Gmail

Purpose: Manage Gmail inbox, drafts, labels, threads, and filters.

## Rules
- Confirm `to`, `subject`, `body` before `send_email` or `trash_email`.
- Prefer `create_draft` for complex messages.
- Call `search_emails` first to get message IDs before acting on them.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `search_emails` | Read | Search inbox | `query` (string) |
| `get_email_details` | Read | Full message body & headers | `message_id` (string) |
| `get_thread` | Read | Full conversation thread | `thread_id` (string) |
| `send_email` | Confirm | Send or reply | `to`, `subject`, `body` (strings); optional `thread_id` |
| `create_draft` | Write | Stage draft | `to`, `subject`, `body` (strings) |
| `trash_email` | Confirm | Move to trash | `message_id` (string) |
| `archive_email` | Write | Remove from inbox | `message_id` (string) |
| `star_email` | Write | Star/unstar | `message_id` (string), `starred` (bool) |
| `modify_email_labels` | Write | Add/remove labels | `message_id` (string); optional `add_labels`, `remove_labels` (arrays) |
| `manage_email_filters` | Confirm | List or create filters | `action` (string: "list" or "create") |

## Custom Tools (for unlisted operations)

For any Gmail operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_operations","params":{"service":"gmail","query":"batch delete"}}</cmd>
```

Then execute using the discovered operation name:

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"gmail","operation":"messages.batchDelete","parameters":{"ids":["id1","id2"]}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_emails","params":{"query":"is:unread","max_results":10}}</cmd>
```
