# Discord

Purpose: Manage Discord messages, DM conversations, user profiles, connected accounts, servers, and channels.

## Registered Backend Tools (11 Supported Tools)

Call format: `<cmd>[{"action":"<tool_name>", ...}]</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `discord_get_me` | Read | Get authenticated user profile details | None |
| `discord_list_guilds` | Read | List servers / guilds the user belongs to | None |
| `discord_list_channels` | Read | List channels or DM conversations | Optional `guild_id` (string) |
| `discord_read_messages` | Read | Fetch message history from a channel or DM | `channel_id` (string), optional `limit` (int) |
| `discord_send_message` | Write | Send text message to a channel or DM | `channel_id`, `content` (strings) |
| `discord_delete_message` | Write | Delete a message by ID | `channel_id`, `message_id` (strings) |
| `discord_add_reaction` | Write | Add emoji reaction to a message | `channel_id`, `message_id`, `emoji` (strings) |
| `discord_get_user_connections` | Read | Fetch user's linked accounts (GitHub, YouTube, etc.) | None |
| `discord_get_user_profile` | Read | Fetch profile of a specific Discord user | `user_id` (string) |
| `discord_get_channel_info` | Read | Get channel details, topic, and metadata | `channel_id` (string) |
| `discord_create_dm` | Write | Open/create direct message DM conversation | `recipient_id` (string) |

## Example

```
<cmd>{"action":"discord_get_me"}</cmd>
```
