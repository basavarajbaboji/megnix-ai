# WhatsApp

Purpose: Send messages, media, and documents, search contacts, manage groups, scan unread messages, and perform bulk broadcast messaging through a linked WhatsApp Web session.

## Data availability

Message and unread-message tools return only the recent messages observed while the desktop app is connected. They do not download the complete WhatsApp history, and this recent in-memory cache is cleared when the app restarts.

## Rules
- Confirm recipient and content before `whatsapp.send_message`, `whatsapp.send_media`, `whatsapp.send_group_message`, or `whatsapp.send_bulk_messages`.
- For bulk messaging, verify that phone numbers are registered on WhatsApp using `whatsapp.check_number_registered` first.

## Registered Backend Tools (12 Supported Tools)

Call format: `<cmd>{"action":"connector_op","connector_id":"whatsapp","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `whatsapp.get_chats` | Read | List recent conversations with unread badges & last message | Optional `limit` (int, default: 20) |
| `whatsapp.get_messages` | Read | Fetch recent messages observed in this app session for a chat or group | `recipient` (string phone, name, or JID); optional `limit` (int, default: 20) |
| `whatsapp.get_unread_messages` | Read | Fetch unread messages observed during the active app session | Optional `limit_per_chat` (int, default: 5) |
| `whatsapp.search_contacts` | Read | Search contacts by name, alias, or phone number | `query` (string) |
| `whatsapp.check_number_registered` | Read | Verify if phone number(s) are registered on WhatsApp | `phones` (array of strings) |
| `whatsapp.send_message` | Confirm | Send 1-on-1 text message to a contact or phone number | `recipient` (string), `text` (string) |
| `whatsapp.send_media` | Confirm | Send image, PDF, invoice, or document with optional caption | `recipient` (string), `path` (string); optional `caption`, `file_name` |
| `whatsapp.send_bulk_messages` | Confirm | Send personalized messages to multiple recipients with anti-ban delay | `messages` (array of `{"recipient": string, "text": string}`); optional `delay_ms` (int) |
| `whatsapp.get_group_info` | Read | Fetch group metadata, participants, admins, and description | `group` (string name or JID) |
| `whatsapp.send_group_message` | Confirm | Send message to a WhatsApp group | `group` (string name or JID), `text` (string) |
| `whatsapp.archive_chat` | Write | Archive or unarchive a chat | `recipient` (string), `archive` (boolean) |
| `whatsapp.pin_chat` | Write | Pin or unpin a chat | `recipient` (string), `pin` (boolean) |

## Examples

### 1. Send a direct text message:
```
<cmd>{"action":"connector_op","connector_id":"whatsapp","op":"whatsapp.send_message","params":{"recipient":"+1234567890","text":"Hello, here is the update you requested."}}</cmd>
```

### 2. Send an invoice or PDF document:
```
<cmd>{"action":"connector_op","connector_id":"whatsapp","op":"whatsapp.send_media","params":{"recipient":"Alex Smith","path":"C:/invoices/INV-1002.pdf","caption":"Here is your invoice for this month."}}</cmd>
```

### 3. Check unread messages:
```
<cmd>{"action":"connector_op","connector_id":"whatsapp","op":"whatsapp.get_unread_messages","params":{"limit_per_chat":5}}</cmd>
```

### 4. Send bulk notifications:
```
<cmd>{"action":"connector_op","connector_id":"whatsapp","op":"whatsapp.send_bulk_messages","params":{"messages":[{"recipient":"+1234567890","text":"Hi Alice, meeting is at 3 PM"},{"recipient":"+1987654321","text":"Hi Bob, meeting is at 3 PM"}],"delay_ms":3000}}</cmd>
```
