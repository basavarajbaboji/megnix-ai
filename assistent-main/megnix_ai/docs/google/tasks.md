# Google Tasks

Purpose: Manage Google Task lists, task items, due dates, completion status, and subtasks.

## Rules
- Default `list_id` is `@default` if user doesn't specify.
- Call `list_task_lists` first if no list ID is known.
- Confirm before `delete_task`, `delete_task_list`, or `clear_completed_tasks`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `list_task_lists` | Read | List all task lists | None |
| `list_tasks` | Read | List tasks in a list | `list_id` (string) |
| `get_task_details` | Read | Full task details | `task_id` (string) |
| `create_task` | Confirm | Create task | `list_id`, `title` (strings); optional `notes`, `due` |
| `update_task` | Write | Edit title/status | `task_id` (string) |
| `delete_task` | Confirm | Remove task | `task_id` (string) |
| `create_task_list` | Confirm | Create task list | `title` (string) |
| `delete_task_list` | Confirm | Delete task list | `list_id` (string) |
| `clear_completed_tasks` | Confirm | Clear done tasks | `list_id` (string) |
| `move_task` | Write | Reorder/move task | `task_id` (string) |

## Custom Tools (for unlisted operations)

For any Tasks operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"tasks","operation":"tasks.patch","parameters":{"tasklist":"@default","task":"123","due":"2026-08-05T00:00:00Z"}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"create_task","params":{"list_id":"@default","title":"Buy groceries","notes":"Milk, eggs, bread"}}</cmd>
```
