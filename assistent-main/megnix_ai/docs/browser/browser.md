# Default Browser Control

Purpose: Control the user's active default browser (Edge, Chrome, Brave, Opera, Vivaldi, Arc) using text-only commands and compact numbered DOM snapshots—works with text-only local models (no vision required).

## Workflow
1. Check/open a site with `navigate` or `search` (falls back to launching Windows default browser even if the extension isn't installed).
2. Call `snapshot` to read the page title, URL, selected text, visible text, and numbered interactive elements (`[e1]`, `[e2]`, ...).
3. Interact using `click`, `type`, `select_text`, `get_selection`, `scroll`, `list_tabs`, `switch_tab`, `new_tab`, `close_tab`, `back`, `forward`, `reload`, or `screenshot` (saves PNG to disk so it can be attached/sent via Gmail/Telegram/WhatsApp).
4. After clicking or navigating, call `snapshot` again to confirm the new page state.

## Command Format
`<cmd>{"action": "browser_control", "cmd": "<command>", "selector": "<e1 or tabId>", "value": "<text/url/query>", "params": {...}}</cmd>`

## Commands
| `cmd` | Purpose | Params |
|------|---------|--------|
| `status` | Check if browser extension bridge is connected | None |
| `navigate` | Open URL in active tab (or default browser fallback) | `value`: `https://...` |
| `search` | Search Google in active tab (or default browser fallback) | `value`: query |
| `snapshot` | Read text + numbered elements (`[e1]..[eN]`) + selected text | None |
| `click` | Click element ref (`e3`) or visible button/link text | `selector`: `"e3"` or `value`: `"Reply"` |
| `type` | Type into input ref (`e2`); set `params.submit: true` to press Enter | `selector`: `"e2"`, `value`: text |
| `select_text` | Highlight/select exact phrase on the page | `value`: phrase |
| `get_selection` | Read text currently highlighted by the user | None |
| `scroll` | Scroll page | `value`: `down` / `up` / `top` / `bottom` |
| `screenshot` | Save visible tab PNG to disk (for sending/sharing) | None |
| `list_tabs` | List open browser tabs with IDs | None |
| `switch_tab` | Focus tab by ID or title/URL keyword | `selector`: tabId or `value`: keyword |
| `new_tab` | Open a new tab | `value`: URL |
| `close_tab` | Close active or specific tab | optional `selector`: tabId |
| `back` / `forward` / `reload` | Browser history navigation | None |

## Example
```
<cmd>{"action": "browser_control", "cmd": "snapshot"}</cmd>
<cmd>{"action": "browser_control", "cmd": "click", "selector": "e4"}</cmd>
<cmd>{"action": "browser_control", "cmd": "type", "selector": "e2", "value": "ayush", "params": {"submit": true}}</cmd>
<cmd>{"action": "browser_control", "cmd": "screenshot"}</cmd>
```
