# Telegram

Purpose: Send messages, photos, files, edit messages, delete messages, pin messages, and manage contacts on Telegram.

## Rules
- Confirm recipient and content before `telegram.send_message`, `telegram.send_photo`, `telegram.send_file`, or `telegram.delete_message`.

## Registered Backend Tools (10 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"telegram","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `telegram.get_chats` | Read | Get chat list | `limit` (int) |
| `telegram.get_messages` | Read | Fetch chat messages | `recipient` (string), `limit` (int) |
| `telegram.search_chats` | Read | Search chats by query | `query` (string) |
| `telegram.send_message` | Confirm | Send text message | `recipient`, `text` (strings) |
| `telegram.send_photo` | Confirm | Send photo with optional caption | `recipient`, `path` (strings); optional `caption` |
| `telegram.send_file` | Confirm | Send document or file | `recipient`, `path` (strings) |
| `telegram.delete_message` | Confirm | Delete message in chat | `recipient` (string), `message_id` (int) |
| `telegram.edit_message` | Confirm | Edit sent message text | `recipient` (string), `message_id` (int), `text` (string) |
| `telegram.pin_message` | Confirm | Pin message in chat | `recipient` (string), `message_id` (int) |
| `telegram.get_contacts` | Read | List Telegram contacts | None |

## Example

```
<cmd>{"action":"connector_op","connector_id":"telegram","op":"telegram.send_message","params":{"recipient":"John","text":"Hello!"}}</cmd>
```
