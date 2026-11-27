// src-tauri/src/audit.rs
// Traceability & Logging Layer for megnix AI 12-Layer Pipeline
// Uses ExecutionContext for full ID lineage (chat → session → trace → action)

use crate::actions::{
    ActionCall, ActionResult, FileOp, HardwareTarget, ProcessOpType, SystemInfoTarget,
};
use crate::execution_context::ExecutionContext;
use crate::process_capability::CommandSource;
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct AuditTrace {
    pub ctx: ExecutionContext,
    pub start_time: SystemTime,
}

use std::fs::OpenOptions;
use std::io::Write;

/// Starts an audit trace using the ExecutionContext (full ID lineage).
pub fn start_with_context(ctx: ExecutionContext) -> AuditTrace {
    let log_msg = format!(
        "[{}][START] {} | Source: {:?}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        ctx.log_prefix(),
        ctx.source,
    );

    print!("{}", log_msg);
    let _ = append_to_audit_log(&log_msg);

    AuditTrace {
        ctx,
        start_time: SystemTime::now(),
    }
}

/// Legacy start — creates a minimal context for backward compatibility.
pub fn start(id: &str, source: CommandSource) -> AuditTrace {
    let ctx = ExecutionContext {
        chat_id: crate::execution_context::current_chat_id(),
        session_id: crate::execution_context::current_session_id(),
        trace_id: crate::execution_context::generate_trace_id(),
        action_id: if id.is_empty() {
            "anonymous".to_string()
        } else {
            id.to_string()
        },
        source,
        trust_score: 0.0,
        checkpoint_id: None,
    };
    start_with_context(ctx)
}

/// Finishes an audit trace and logs the terminal result with full context.
pub fn finish(trace: AuditTrace, result: &ActionResult) {
    let duration = SystemTime::now()
        .duration_since(trace.start_time)
        .unwrap_or_default();

    let log_msg = format!(
        "[{}][FINISH] {} | Success: {} | Duration: {:?} | Message: {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        trace.ctx.log_prefix(),
        result.success,
        duration,
        result.message,
    );

    print!("{}", log_msg);
    let _ = append_to_audit_log(&log_msg);
}

fn append_to_audit_log(msg: &str) -> std::io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("commands.audit.log")?;
    file.write_all(msg.as_bytes())
}
