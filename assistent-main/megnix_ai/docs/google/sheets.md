# Google Sheets

Purpose: Read, write, append, format, clear, and manage worksheet tabs and cell values in Google Spreadsheets.

## Rules
- Use A1 notation for ranges (e.g. `Sheet1!A1:B10`).
- Confirm before `update_sheet`, `clear_sheet_values`, or `delete_sheet_tab`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `get_spreadsheet` | Read | Fetch workbook metadata | `spreadsheet_id` (string) |
| `get_sheet_values` | Read | Read cell range values | `spreadsheet_id`, `range` (strings) |
| `get_sheet_tab_names` | Read | List tab names | `spreadsheet_id` (string) |
| `create_spreadsheet` | Confirm | Create new workbook | `title` (string) |
| `update_sheet` | Confirm | Overwrite cell range | `spreadsheet_id`, `range` (strings), `values` (2D array) |
| `append_sheet_rows` | Confirm | Append rows | `spreadsheet_id`, `range` (strings), `values` (2D array) |
| `clear_sheet_values` | Confirm | Clear cell range | `spreadsheet_id`, `range` (strings) |
| `add_sheet_tab` | Confirm | Add worksheet tab | `spreadsheet_id`, `tab_title` (strings) |
| `delete_sheet_tab` | Confirm | Delete worksheet tab | `spreadsheet_id`, `sheet_id` (strings) |
| `format_sheet_range` | Confirm | Apply cell styles | `spreadsheet_id`, `range` (strings) |

## Custom Tools (for unlisted operations)

For any Sheets operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"sheets","operation":"spreadsheets.batchUpdate","parameters":{"spreadsheetId":"abc123","requests":[{"updateCells":{}}]}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"get_sheet_values","params":{"spreadsheet_id":"1BxiMVs0XRA5","range":"Sheet1!A1:C10"}}</cmd>
```
