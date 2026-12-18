# YouTube

Purpose: Search YouTube videos, inspect metrics, manage comments, ratings, subscriptions, and playlists.

## Rules
- To open YouTube itself (e.g. `"open youtube"`), open `https://www.youtube.com` directly via system command (`start https://www.youtube.com`) without calling `youtube_search`.
- To find and open/play a specific video (e.g. `"play <topic> on youtube"`), call `youtube_search` first to get the exact video ID/URL (`https://www.youtube.com/watch?v=<videoId>`), then open that URL via system command (`start <url>`) instead of using web search.
- Search or fetch video details before posting comments or rating.
- Confirm before `youtube_post_comment`, `youtube_delete_comment`, or `youtube_create_playlist`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `youtube_search` | Read | Search YouTube videos | `query` (string) |
| `youtube_get_video_details` | Read | Views, duration, metadata | `video_id` (string) |
| `youtube_get_channel_stats` | Read | Channel subscribers & views | None |
| `youtube_list_comments` | Read | List video comments | `video_id` (string) |
| `youtube_post_comment` | Confirm | Post comment or reply | `video_id`, `comment_text` (strings); optional `parent_id` |
| `youtube_delete_comment` | Confirm | Delete comment | `comment_id` (string) |
| `youtube_rate_video` | Confirm | Like/dislike/clear | `video_id` (string), `rating` (like/dislike/none) |
| `youtube_subscribe_to_channel` | Confirm | Subscribe to channel | `channel_id` (string) |
| `youtube_create_playlist` | Confirm | Create playlist | `title` (string); optional `description`, `privacy_status` |
| `youtube_add_to_playlist` | Confirm | Add video to playlist | `playlist_id`, `video_id` (strings) |

## Custom Tools (for unlisted operations)

For any YouTube operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_operations","params":{"service":"youtube","query":"delete playlist"}}</cmd>
```

Then execute using the discovered operation name:

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"youtube","operation":"playlists.delete","parameters":{"id":"PL123"}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"youtube_search","params":{"query":"Rust programming"}}</cmd>
```
