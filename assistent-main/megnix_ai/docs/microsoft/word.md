# Microsoft Word

Purpose: Create, read, edit, append text, replace text, format headers, and manage Word documents on OneDrive.

## Rules
- Read document (`office_get_document`) before replacing text.
- Confirm before creating (`office_create_document`) or deleting documents.

## Registered Backend Tools (10 Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `office_create_document` | Confirm | Create Word `.docx` file | `name`, `content` (strings) |
| `office_get_document` | Read | Read Word document content | `document_id` (string) |
| `office_append_text` | Confirm | Append text to Word doc | `document_id`, `text` (strings) |
| `office_replace_text` | Confirm | Find and replace text | `document_id`, `target_text`, `replacement_text` (strings) |
| `office_insert_header` | Confirm | Add header to Word doc | `document_id`, `header_text` (strings) |
| `office_insert_table` | Confirm | Insert table into document | `document_id` (string), `rows`, `columns` (ints) |
| `office_insert_bullet_list` | Confirm | Add bullet list items | `document_id` (string), `items` (array) |
| `office_get_metadata` | Read | Fetch document metadata | `document_id` (string) |
| `office_clear_body` | Confirm | Clear document body text | `document_id` (string) |
| `office_delete_document` | Confirm | Delete Word document | `document_id` (string) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"office_create_document","params":{"name":"Quarterly_Report.docx","content":"Financial summary."}}</cmd>
```
