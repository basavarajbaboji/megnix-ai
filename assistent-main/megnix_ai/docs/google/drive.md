# Google Drive

Purpose: Search, upload, download, share, move, and organize files and folders on Google Drive.

## Rules
- Call `search_drive_files` to find file IDs before acting on them.
- Confirm before `delete_drive_file` or `share_drive_file`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `search_drive_files` | Read | Search files by name/query | optional `query` (string), `max_results` (int) |
| `get_file_metadata` | Read | File size, owner, MIME type | `file_id` (string) |
| `download_drive_file` | Read | Download/read file content | `file_id` (string) |
| `list_folder_contents` | Read | List files in folder | `folder_id` (string) |
| `upload_file` | Confirm | Upload text file | `name`, `content` (strings); optional `mime_type` |
| `create_drive_folder` | Confirm | Create folder | `name` (string) |
| `share_drive_file` | Confirm | Share with user | `file_id`, `email` (strings); optional `role` (reader/commenter/writer) |
| `copy_drive_file` | Confirm | Duplicate file | `file_id` (string) |
| `move_drive_file` | Confirm | Move to folder | `file_id`, `folder_id` (strings) |
| `delete_drive_file` | Confirm | Trash or delete | `file_id` (string); optional `permanent` (bool) |

## Custom Tools (for unlisted operations)

For any Drive operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_operations","params":{"service":"drive","query":"empty trash"}}</cmd>
```

Then execute using the discovered operation name:

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"drive","operation":"files.emptyTrash","parameters":{}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_drive_files","params":{"query":"Q3 Report"}}</cmd>
```
