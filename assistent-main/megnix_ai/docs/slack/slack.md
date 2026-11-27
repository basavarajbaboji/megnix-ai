# Slack

Purpose: Post messages, read message history, list channels, and upload files in Slack.

## Registered Backend Tools (4 Supported Tools)

Call format: `<cmd>[{"action":"<tool_name>", ...}]</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `slack_list_channels` | Read | List channels in workspace | Optional `types` (string) |
| `slack_read_messages` | Read | Fetch messages from channel | `channel_id` (string), optional `limit` (int) |
| `slack_send_message` | Write | Post message to channel | `channel_id`, `text` (strings) |
| `slack_upload_file` | Write | Upload file to channels | `channels`, `file_path` (strings) |

## Example

```
<cmd>{"action":"slack_list_channels"}</cmd>
```
