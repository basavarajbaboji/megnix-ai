# Google Contacts

Purpose: Search, list, create, edit, delete, group, and manage contact profiles in Google Contacts.

## Rules
- Call `search_contacts` to find resource names before acting on contacts.
- Confirm before `create_contact`, `update_contact`, or `delete_contact`.

## Registered Tools

Call format: `<cmd>{"action":"connector_op","connector_id":"google","op":"<tool_name>","params":{...}}</cmd>`

| Tool | Safety | Purpose | Required Params |
|------|--------|---------|-----------------|
| `search_contacts` | Read | Search by name, phone number, email, or company | `query` (string) |
| `list_contacts` | Read | List recent connections | None |
| `get_contact_details` | Read | Fetch full contact profile & all phone numbers | `resource_name` (string) |
| `create_contact` | Confirm | Add new contact | `name` (string); optional `email`, `phone`, `organization` |
| `update_contact` | Confirm | Edit contact details | `resource_name` (string) |
| `delete_contact` | Confirm | Remove contact | `resource_name` (string) |

## Custom Tools (for unlisted operations)

For any Contacts operation **not listed above**, use `execute_operation`.
If the operation name is unknown, call `search_operations` first to discover it.

```
<cmd>{"action":"connector_op","connector_id":"google","op":"execute_operation","params":{"service":"contacts","operation":"contactGroups.create","parameters":{"contactGroup":{"name":"VIP Clients"}}}}</cmd>
```

## Example

```
<cmd>{"action":"connector_op","connector_id":"google","op":"search_contacts","params":{"query":"John Doe"}}</cmd>
```
