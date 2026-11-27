# Microsoft PowerPoint

Purpose: Create, read, add, reorder, edit slide text, duplicate slides, and format PowerPoint presentations on OneDrive.

## Rules
- Read presentation (`office_get_presentation`) before modifying slide content.
- Confirm before creating (`office_create_presentation`) or deleting slides.

## Registered Backend Tools (10 Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `office_create_presentation` | Confirm | Create PowerPoint `.pptx` deck | `name` (string) |
| `office_get_presentation` | Read | Read slides & element IDs | `presentation_id` (string) |
| `office_add_slide` | Confirm | Insert new slide | `presentation_id` (string) |
| `office_delete_slide` | Confirm | Delete slide | `presentation_id`, `slide_id` (strings) |
| `office_update_slide_text` | Confirm | Edit text inside shape/slide | `presentation_id`, `slide_id`, `text` (strings) |
| `office_duplicate_slide` | Confirm | Duplicate slide | `presentation_id`, `slide_id` (strings) |
| `office_insert_slide_shape` | Confirm | Insert text box or shape | `presentation_id`, `slide_id` (strings) |
| `office_reorder_slides` | Confirm | Reorder presentation slides | `presentation_id` (string), `slide_ids` (array) |
| `office_get_slide_details` | Read | Fetch single slide info | `presentation_id`, `slide_id` (strings) |
| `office_format_slide_background` | Confirm | Set background color/theme | `presentation_id`, `slide_id` (strings) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"office_create_presentation","params":{"name":"Pitch_Deck.pptx"}}</cmd>
```
