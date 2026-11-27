# Microsoft Excel

Purpose: Create, read, write, append, format, clear, and manage worksheets and cell values in Excel spreadsheets on OneDrive.

## Rules
- Use A1 notation for cell range references (e.g. `Sheet1!A1:B10`).
- Confirm before `office_update_spreadsheet` or `office_clear_spreadsheet_values`.

## Registered Backend Tools (10 Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `office_create_spreadsheet` | Confirm | Create Excel `.xlsx` file | `name` (string) |
| `office_get_spreadsheet` | Read | Read workbook metadata | `spreadsheet_id` (string) |
| `office_get_spreadsheet_values` | Read | Read cell range values | `spreadsheet_id`, `range` (strings) |
| `office_update_spreadsheet` | Confirm | Overwrite cell range values | `spreadsheet_id`, `range` (strings), `values` (2D array) |
| `office_append_spreadsheet_rows` | Confirm | Append rows to spreadsheet | `spreadsheet_id`, `range` (strings), `values` (2D array) |
| `office_clear_spreadsheet_values` | Confirm | Clear cell range values | `spreadsheet_id`, `range` (strings) |
| `office_add_spreadsheet_tab` | Confirm | Add worksheet tab | `spreadsheet_id`, `tab_name` (strings) |
| `office_delete_spreadsheet_tab` | Confirm | Delete worksheet tab | `spreadsheet_id`, `tab_name` (strings) |
| `office_list_spreadsheet_tabs` | Read | List worksheet tab names | `spreadsheet_id` (string) |
| `office_format_spreadsheet_range` | Confirm | Apply cell formatting/styles | `spreadsheet_id`, `range` (strings) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"office_create_spreadsheet","params":{"name":"Budget_2026.xlsx"}}</cmd>
```
