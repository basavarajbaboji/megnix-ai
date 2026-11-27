# OneDrive

Purpose: Search, list, upload, download, move, copy, share, and manage files on Microsoft OneDrive.

## Rules
- Search files (`onedrive_search`) before targeting file IDs.
- Confirm before deleting files (`onedrive_delete`).

## Registered Backend Tools (10 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `onedrive_search` | Read | Search files by query | `query` (string) |
| `onedrive_recent` | Read | List recent OneDrive files | None |
| `onedrive_upload` | Confirm | Upload file content | `name`, `content` (strings) |
| `onedrive_delete` | Confirm | Trash or delete file | `item_id` (string) |
| `onedrive_create_folder` | Confirm | Create new folder | `name` (string) |
| `onedrive_get_metadata` | Read | Get file/folder metadata | `item_id` (string) |
| `onedrive_download` | Read | Download file content text | `item_id` (string) |
| `onedrive_copy` | Confirm | Copy file in OneDrive | `item_id` (string) |
| `onedrive_move` | Confirm | Move file to target folder | `item_id`, `folder_id` (strings) |
| `onedrive_share` | Confirm | Share file with email address | `item_id`, `email` (strings) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"onedrive_search","params":{"query":"Q3 Report"}}</cmd>
```
