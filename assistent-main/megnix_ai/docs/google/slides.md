# Google Slides

Purpose: Create presentations, add/reorder slides, edit text, duplicate slides, and format decks.

## Rules
- Read presentation (`get_presentation`) first to get slide/object IDs.
- Confirm before `create_presentation`, `delete_slide`, or `update_slide_text`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `get_presentation` | Read | Read slides & element IDs | `presentation_id` (string) |
| `get_slide_details` | Read | Single slide info | `presentation_id`, `slide_id` (strings) |
| `create_presentation` | Confirm | Create deck | `title` (string) |
| `add_slide` | Confirm | Insert new slide | `presentation_id` (string) |
| `delete_slide` | Confirm | Delete slide | `presentation_id`, `slide_id` (strings) |
| `update_slide_text` | Confirm | Edit text in shape | `presentation_id`, `object_id`, `text` (strings) |
| `duplicate_slide` | Confirm | Duplicate slide | `presentation_id`, `slide_id` (strings) |
| `insert_slide_shape` | Confirm | Insert text box/shape | `presentation_id`, `slide_id` (strings) |
| `reorder_slides` | Confirm | Reorder slides | `presentation_id` (string), `slide_ids` (array) |
| `format_slide_background` | Confirm | Set background | `presentation_id`, `slide_id` (strings) |

## Custom Tools (for unlisted operations)

For any Slides operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"slides","operation":"presentations.batchUpdate","parameters":{"presentationId":"abc123","requests":[{"createShape":{}}]}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"get_presentation","params":{"presentation_id":"1eR_p_mY3zQ"}}</cmd>
```
