# OneNote

Purpose: Create, read, search, edit, append, copy, move, and manage OneNote notebooks, sections, and pages.

## Rules
- List notebooks (`onenote_list_notebooks`) or sections (`onenote_list_sections`) before creating pages.
- Confirm before deleting pages (`onenote_delete_page`).

## Registered Backend Tools (10 Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `onenote_list_notebooks` | Read | List all user notebooks | None |
| `onenote_list_sections` | Read | List sections inside notebook | None |
| `onenote_get_page` | Read | Read page content text | `page_id` (string) |
| `onenote_search_pages` | Read | Search OneNote pages | `query` (string) |
| `onenote_create_page` | Confirm | Create new page | `title`, `content` (strings); optional `section_id` |
| `onenote_create_section` | Confirm | Create new section | `name` (string) |
| `onenote_append_page_content` | Confirm | Append text to page | `page_id`, `content` (strings) |
| `onenote_copy_page` | Confirm | Copy page to section | `page_id`, `section_id` (strings) |
| `onenote_move_page` | Confirm | Move page to section | `page_id`, `section_id` (strings) |
| `onenote_delete_page` | Confirm | Delete OneNote page | `page_id` (string) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"onenote_create_page","params":{"title":"Meeting Notes","content":"Action items from team sync."}}</cmd>
```
