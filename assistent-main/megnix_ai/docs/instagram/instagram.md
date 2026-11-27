# Instagram

Purpose: Read and send Direct Messages (DMs), search users and profiles, view recent posts and timeline feeds, post comments, like media, and broadcast direct messages on Instagram.

## Rules
- Confirm recipient and message content before `instagram.send_direct_message`, `instagram.send_direct_media`, `instagram.send_bulk_direct_messages`, `instagram.post_comment`, or `instagram.like_post`.
- When sending DMs to a username, the tool automatically resolves usernames (e.g., `john_doe`) to internal numeric IDs.

## Registered Backend Tools (12 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"instagram","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `instagram.get_direct_inbox` | Read | List recent DM conversations with participant details and last messages | Optional `limit` (int, default: 20) |
| `instagram.get_thread_messages` | Read | Fetch message history from an Instagram DM thread | `thread_id` (string); optional `limit` (int, default: 20) |
| `instagram.get_unread_messages` | Read | Summarize unread messages across active DM threads | Optional `limit_per_thread` (int, default: 5) |
| `instagram.send_direct_message` | Confirm | Send a direct message to a user (by username) or thread | `recipient` (string username or thread_id), `text` (string) |
| `instagram.send_direct_media` | Confirm | Send a photo/image directly in DM | `recipient` (string), `file_path` (string); optional `caption` |
| `instagram.search_users` | Read | Search Instagram users and profiles by keyword or username | `query` (string) |
| `instagram.get_user_profile` | Read | Fetch full profile info, bio, followers, following, and verified badge | `username` (string) |
| `instagram.get_user_posts` | Read | Fetch recent posts, captions, like/comment counts for a user | `username` (string); optional `limit` (int, default: 12) |
| `instagram.get_feed_timeline` | Read | Fetch recent timeline feed posts from followed accounts | Optional `limit` (int, default: 20) |
| `instagram.post_comment` | Confirm | Post a comment on an Instagram post/media | `media_id` (string), `text` (string) |
| `instagram.like_post` | Confirm | Like or unlike an Instagram post | `media_id` (string); optional `action` ("like" or "unlike", default: "like") |
| `instagram.send_bulk_direct_messages` | Confirm | Broadcast DM to multiple users with anti-spam jitter delay | `recipients` (array of username strings), `text` (string); optional `delay_seconds` (int, default: 3) |

## Examples

### 1. Send an Instagram DM:
```
<cmd>{"action":"connector_op","connector_id":"instagram","op":"instagram.send_direct_message","params":{"recipient":"alex_smith","text":"Hey Alex! Here is the info you requested."}}</cmd>
```

### 2. Search a user and view profile:
```
<cmd>{"action":"connector_op","connector_id":"instagram","op":"instagram.get_user_profile","params":{"username":"natgeo"}}</cmd>
```

### 3. Check recent direct inbox:
```
<cmd>{"action":"connector_op","connector_id":"instagram","op":"instagram.get_direct_inbox","params":{"limit":10}}</cmd>
```

### 4. Post a comment on a media post:
```
<cmd>{"action":"connector_op","connector_id":"instagram","op":"instagram.post_comment","params":{"media_id":"3104928172948291023","text":"Amazing shot! Love the lighting."}}</cmd>
```
