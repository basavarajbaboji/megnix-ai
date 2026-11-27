# Microsoft Teams

Purpose: List chats, post messages, reply, manage team members, pin messages, and control presence on Microsoft Teams.

## Rules
- Confirm recipient/channel and message text before `teams_send_message` or `teams_delete_message`.

## Registered Backend Tools (10 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `teams_list_chats` | Read | List user chats & channels | None |
| `teams_send_message` | Confirm | Post message to chat/channel | `content` (string); optional `chat_id` or `team_id`+`channel_id` |
| `teams_get_messages` | Read | Fetch recent chat messages | `chat_id` (string) |
| `teams_reply` | Confirm | Reply to message in chat | `chat_id`, `text` (strings) |
| `teams_create_chat` | Confirm | Create new 1:1 or group chat | `params` (object payload) |
| `teams_delete_message` | Confirm | Delete posted message | `chat_id`, `message_id` (strings) |
| `teams_list_members` | Read | List members of a Team | `team_id` (string) |
| `teams_send_file` | Confirm | Share file in Teams channel | `chat_id`, `path` (strings) |
| `teams_pin_message` | Confirm | Pin message in chat | `chat_id`, `message_id` (strings) |
| `teams_set_status` | Write | Set Teams presence status | `status_text` (string) |

## Example

```
<cmd>{"action":"connector_op","connector_id":"microsoft-default","op":"teams_send_message","params":{"chat_id":"chat123","text":"Team sync starting in 5 minutes."}}</cmd>
```
