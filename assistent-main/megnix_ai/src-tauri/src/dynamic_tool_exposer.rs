// src-tauri/src/dynamic_tool_exposer.rs
// Dynamic Keyword-Based Tool Exposer for Megnix AI
// Exposes the `schedule_task` autonomous execution schema only when the user
// asks about scheduling, reminders, todos, recurrence, continuous loops, or rescheduling.

pub struct DynamicToolExposer;

impl DynamicToolExposer {
    /// Inspects the user's message (and recent conversation context) for scheduling keywords.
    /// If matched, returns the dynamic tool documentation schema; otherwise returns None.
    pub fn detect_and_expose(user_query: &str) -> Option<String> {
        let q = user_query.to_lowercase();

        let has_schedule_keyword = q.contains("remind")
            || q.contains("reminder")
            || q.contains("schedule")
            || q.contains("scheduled")
            || q.contains("todo")
            || q.contains("task")
            || q.contains("timer")
            || q.contains("alarm")
            || q.contains("recur")
            || q.contains("continuous")
            || q.contains("loop")
            || q.contains("postpone")
            || q.contains("prepone")
            || q.contains("snooze")
            || q.contains("reschedule")
            || q.contains("daily")
            || q.contains("every hour")
            || q.contains("every 2 hour")
            || q.contains("every 2h")
            || q.contains("every 24")
            || q.contains("every day")
            || q.contains("pending task")
            || q.contains("work report");

        if !has_schedule_keyword {
            return None;
        }

        Some(
r#"[DYNAMIC TOOL EXPOSURE: AUTONOMOUS SCHEDULES, CONTINUOUS LOOPS & REMINDERS (`schedule_task`)]
You have access to the local autonomous task execution engine. You can schedule one-off tasks, continuous recurring loops, postpone/prepone tasks, view pending tasks, and view execution history reports.

Operations for `schedule_task`:
1. Create One-off or Continuous Task:
   <cmd>[{"action": "schedule_task", "op": "create", "title": "...", "time": "...", "priority": "high|medium|low|critical", "situation": "...", "recurrence": "none|hourly|every_2h|every_6h|every_12h|daily|weekly"}]</cmd>
   - Recurrence values: "none" (default one-off), "hourly", "every_2h", "every_6h", "every_12h", "daily" (every 24 hours), "weekly", or "custom_minutes:N". Continuous tasks will never be deleted after running; they automatically advance to the next interval!
   - Time: Use Current Local Date & Time from [DEVICE & TEMPORAL CONTEXT] to resolve relative times to ISO 8601 timestamps (e.g. 2026-09-15T14:00:00+05:30).
   - Priority: "critical" | "high" | "medium" | "low".
   - Situation: Exact situational background or autonomous instructions for what to do when triggered.
2. Reschedule (Postpone / Prepone):
   <cmd>[{"action": "schedule_task", "op": "postpone", "id": "task-id", "new_time": "2026-09-15T15:00:00+05:30", "reason": "user in meeting"}]</cmd>
   <cmd>[{"action": "schedule_task", "op": "prepone", "id": "task-id", "new_time": "2026-09-15T13:30:00+05:30", "reason": "schedule moved earlier"}]</cmd>
3. List Tasks:
   <cmd>[{"action": "schedule_task", "op": "list"}]</cmd>
4. Cancel / Delete:
   <cmd>[{"action": "schedule_task", "op": "cancel", "id": "task-id"}]</cmd>
5. Complete:
   <cmd>[{"action": "schedule_task", "op": "complete", "id": "task-id"}]</cmd>
6. View Execution History & Work Reports:
   <cmd>[{"action": "schedule_task", "op": "history", "id": "optional-task-id"}]</cmd>

AUTONOMOUS EXECUTION FLOW:
When the scheduled time arrives, the system dispatches the task autonomously to you. You do not ask the user for confirmation; you execute the task and situation, produce a clear finished work report, and for continuous loops, the next cycle is scheduled automatically.
"#.to_string()
        )
    }
}
