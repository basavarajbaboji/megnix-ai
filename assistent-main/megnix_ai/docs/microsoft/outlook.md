# Outlook

Purpose: Search, read, send, draft, archive, flag, and manage emails & categories on Microsoft Outlook.

## Rules
- Confirm recipient, subject, and body before `outlook_send_email` or `outlook_delete_email`.
- Prefer `outlook_create_draft` for complex message staging.

## Registered Backend Tools (10 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `outlook_search_emails` | Read | Search emails by query | `query` (string) |
| `outlook_get_email_details` | Read | Read email body & headers | `message_id` (string) |
| `outlook_send_email` | Confirm | Send email message or reply | `to`, `subject`, `body` (strings) |
| `outlook_create_draft` | Write | Stage draft email | `to`, `subject`, `body` (strings) |
| `outlook_delete_email` | Confirm | Delete or trash email | `message_id` (string) |
| `outlook_get_thread` | Read | Fetch full conversation thread | `thread_id` (string) |
| `outlook_archive_email` | Write | Move message to archive folder | `message_id` (string) |
| `outlook_mark_as_read` | Write | Mark message read or unread | `message_id` (string), `is_read` (bool) |
| `outlook_flag_email` | Write | Flag email for follow-up | `message_id` (string) |
| `outlook_list_categories` | Read | List Outlook master categories | None |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"outlook_send_email","params":{"to":"boss@acme.com","subject":"Update","body":"Project on track."}}</cmd>
```
