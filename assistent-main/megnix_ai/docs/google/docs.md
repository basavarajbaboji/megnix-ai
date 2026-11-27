# Google Docs

Purpose: Create, read, edit, append, replace text, and manage document elements in Google Docs.

## Rules
- Read document (`get_doc`) before performing text replacements.
- Confirm before `create_doc`, `append_doc_text`, `replace_doc_text`, `clear_doc_body`, or `delete_doc`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `get_doc` | Read | Read full document text | `document_id` (string) |
| `get_doc_metadata` | Read | Fetch title & element info | `document_id` (string) |
| `create_doc` | Confirm | Create new document | `title` (string) |
| `append_doc_text` | Confirm | Append text to body | `document_id`, `text` (strings) |
| `replace_doc_text` | Confirm | Find and replace text | `document_id`, `target_text`, `replacement_text` (strings) |
| `insert_doc_header` | Confirm | Add header text | `document_id`, `header_text` (strings) |
| `insert_doc_bullet_list` | Confirm | Insert bullet list | `document_id` (string), `items` (array) |
| `insert_doc_table` | Confirm | Insert table | `document_id` (string), `rows`, `columns` (ints) |
| `clear_doc_body` | Confirm | Clear all body text | `document_id` (string) |
| `delete_doc` | Confirm | Delete document | `document_id` (string) |

## Custom Tools (for unlisted operations)

For any Docs operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"docs","operation":"documents.batchUpdate","parameters":{"documentId":"abc123","requests":[{"updateTextStyle":{}}]}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"get_doc","params":{"document_id":"195ZPhMmTukScgLVM"}}</cmd>
```
