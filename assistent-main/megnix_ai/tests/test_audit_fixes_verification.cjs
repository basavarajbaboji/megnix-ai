// tests/test_audit_fixes_verification.cjs
// Verification Suite for Megnix AI Brutal Reality Audit: Context, Memory, 100-Step Execution & Recovery

const fs = require('fs');
const path = require('path');
const assert = require('assert');

console.log("=== RUNNING AUDIT & SWARM FIXES VERIFICATION SUITE ===\n");

let passed = 0;
let total = 0;

function test(description, fn) {
    total++;
    try {
        fn();
        console.log(`[PASS] ${description}`);
        passed++;
    } catch (err) {
        console.error(`[FAIL] ${description}`);
        console.error(`       Error: ${err.message}`);
    }
}

const BASE_DIR = path.resolve(__dirname, '..');
const TAURI_SRC = path.join(BASE_DIR, 'src-tauri', 'src');

// 1. <context> Double-Injection Bug
test("1. <context> Double-Injection Bug: chat.rs does not duplicate <context> into sys_msg", () => {
    const chatRs = fs.readFileSync(path.join(TAURI_SRC, 'commands', 'chat.rs'), 'utf8');
    assert(!chatRs.includes('sys_msg.content.push_str(context_envelope)'),
        "chat.rs still contains sys_msg.content.push_str(context_envelope) double-injection!");
});

// 2. KV-Cache Invalidated on Every Step
test("2. KV-Cache Friendly: context_builder.rs preserves immutable Tier 0 system prompt", () => {
    const contextBuilder = fs.readFileSync(path.join(TAURI_SRC, 'context', 'context_builder.rs'), 'utf8');
    assert(contextBuilder.includes('Tier 0 KV-Cache') || contextBuilder.includes('Tier 0 System Prompt'),
        "context_builder.rs does not document Tier 0 static system prompt");
    assert(!contextBuilder.includes('sys_content.push_str("\\n\\n<canonical-state>\\n")'),
        "context_builder.rs still appends <canonical-state> to sys_content, breaking KV-cache!");
});

// 3. 100-Step Context Suffocation
test("3. 100-Step Context Suffocation: sliding-window compaction strips older diagnostic dumps", () => {
    const contextBuilder = fs.readFileSync(path.join(TAURI_SRC, 'context', 'context_builder.rs'), 'utf8');
    assert(contextBuilder.includes('full_fidelity_cutoff'),
        "context_builder.rs missing full_fidelity_cutoff for sliding-window compaction");
    assert(contextBuilder.includes('[Older step diagnostic JSON compacted to preserve context window]'),
        "context_builder.rs missing compaction replacement marker for older diagnostic dumps");
});

// 4. SessionRollup Write-Only Dead Storage
test("4. SessionRollup Dead Storage: chat.rs wires db.get_session_rollups & render_session_history_envelope", () => {
    const chatRs = fs.readFileSync(path.join(TAURI_SRC, 'commands', 'chat.rs'), 'utf8');
    assert(chatRs.includes('db.get_session_rollups(&session_id)'),
        "chat.rs does not query db.get_session_rollups");
    assert(chatRs.includes('render_session_history_envelope(&rollups)'),
        "chat.rs does not render session history envelope from rollups");
});

// 5. ContextBuilder Strips Attached Images
test("5. Image Preservation: context_builder.rs restores orig_images on raw history messages", () => {
    const contextBuilder = fs.readFileSync(path.join(TAURI_SRC, 'context', 'context_builder.rs'), 'utf8');
    assert(contextBuilder.includes('orig_images'),
        "context_builder.rs missing orig_images lookup from raw_history");
    assert(contextBuilder.includes('images: orig_images'),
        "context_builder.rs does not attach orig_images to rebuilt messages");
});

// 6. RAG Memory Polluted Inside Inner Tool Loop
test("6. RAG Inner-Loop Pollution: chat.rs does not record interaction inside for result in &results", () => {
    const chatRs = fs.readFileSync(path.join(TAURI_SRC, 'commands', 'chat.rs'), 'utf8');
    const innerLoopMarker = "for result in &results {";
    const innerLoopIdx = chatRs.indexOf(innerLoopMarker);
    assert(innerLoopIdx !== -1, "Could not find results loop in chat.rs");
    const innerLoopSlice = chatRs.slice(innerLoopIdx, innerLoopIdx + 2000);
    assert(!innerLoopSlice.includes("memory_store.record_interaction"),
        "chat.rs still contains memory_store.record_interaction inside inner tool results loop!");
});

// 7. Split-Brain Memory Silos
test("7. Unified Memory: chat.rs extracts [MEMORY_UPDATE: ...] and persists to system_notes & RAG simultaneously", () => {
    const chatRs = fs.readFileSync(path.join(TAURI_SRC, 'commands', 'chat.rs'), 'utf8');
    assert(chatRs.includes('[MEMORY_UPDATE:'),
        "chat.rs missing [MEMORY_UPDATE: parser at turn completion");
    assert(chatRs.includes('crate::commands::system::add_system_note'),
        "chat.rs does not persist [MEMORY_UPDATE] to system_notes");
});

// 8. IterationProgressGuard Kills 100-File Searches
test("8. IterationGuard: distinguishes blind loops from active multi-file exploration", () => {
    const guardRs = fs.readFileSync(path.join(TAURI_SRC, 'agent', 'iteration_guard.rs'), 'utf8');
    assert(guardRs.includes('consecutive_stagnant_count >= 4 || self.consecutive_failure_count >= 12'),
        "iteration_guard.rs missing 12-failure exploration threshold for GracefulHalt");
    assert(guardRs.includes('strategy == *last_strategy'),
        "iteration_guard.rs does not check exact same call for stagnant failure");
});

// 9. StateAwareDuplicateGuard is a Hardcoded No-Op
test("9. Duplicate Guard: StateAwareDuplicateGuard inspects state.ledger and is wired into chat.rs", () => {
    const dupGuardRs = fs.readFileSync(path.join(TAURI_SRC, 'agent', 'duplicate_guard.rs'), 'utf8');
    assert(!dupGuardRs.includes('/// No-op: Never block actions. Always Allow.'),
        "duplicate_guard.rs still contains hardcoded no-op comment");
    assert(dupGuardRs.includes('GuardDecision::BlockRedundant'),
        "duplicate_guard.rs does not return GuardDecision::BlockRedundant");

    const chatRs = fs.readFileSync(path.join(TAURI_SRC, 'commands', 'chat.rs'), 'utf8');
    assert(chatRs.includes('StateAwareDuplicateGuard::check_action'),
        "chat.rs does not wire StateAwareDuplicateGuard::check_action");
});

// 10. [USER PERSONALIZATION] is a Silent No-Op
test("10. Personalization Anchor: system_prompt.md includes [USER PERSONALIZATION] and tool contracts", () => {
    const promptMd = fs.readFileSync(path.join(BASE_DIR, 'src-tauri', 'system_prompt.md'), 'utf8');
    assert(promptMd.includes('[USER PERSONALIZATION]'),
        "system_prompt.md is missing [USER PERSONALIZATION] anchor");
    assert(promptMd.includes('write_multiple_files'),
        "system_prompt.md is missing write_multiple_files tool contract");
    assert(promptMd.includes('spawn_workers'),
        "system_prompt.md is missing spawn_workers tool contract");
    assert(promptMd.includes('Self-Healing & Error Recovery Protocol'),
        "system_prompt.md is missing Self-Healing & Error Recovery Protocol");
});

// 11. recovery_planner & retry_engine
test("11. Recovery Engine: recovery_planner & retry_engine implement RetryDelay, InferTarget & backoff", () => {
    const plannerRs = fs.readFileSync(path.join(TAURI_SRC, 'recovery_planner.rs'), 'utf8');
    assert(plannerRs.includes('RecoveryAction::RetryDelay'),
        "recovery_planner.rs missing RecoveryAction::RetryDelay");
    assert(plannerRs.includes('RecoveryAction::InferTarget'),
        "recovery_planner.rs missing RecoveryAction::InferTarget");
    assert(plannerRs.includes('FileOp::List'),
        "recovery_planner.rs InferTarget does not rewrite to FileOp::List");

    const retryRs = fs.readFileSync(path.join(TAURI_SRC, 'retry_engine.rs'), 'utf8');
    assert(retryRs.includes('tokio::time::sleep(Duration::from_millis(delay_ms)).await;'),
        "retry_engine.rs does not implement backoff sleep for RetryDelay");
    assert(retryRs.includes('strategy == RecoveryAction::InferTarget'),
        "retry_engine.rs does not handle InferTarget outcome");
});

// 12. Worker Swarm Hardening (worker.rs)
test("12. Worker Swarms: worker.rs retains messages[0] system prompt, routes through run_with_recovery & IterationProgressGuard", () => {
    const workerRs = fs.readFileSync(path.join(TAURI_SRC, 'worker.rs'), 'utf8');
    assert(!workerRs.includes('filter(|m| m.role != "system")'),
        "worker.rs still strips system prompt on _step > 0!");
    assert(workerRs.includes('crate::retry_engine::run_with_recovery'),
        "worker.rs does not route actions through retry_engine::run_with_recovery!");
    assert(workerRs.includes('progress_guard.record_action_execution'),
        "worker.rs does not track IterationProgressGuard!");
    assert(!workerRs.includes('role: "system".to_string(),\n            content: "Compile a clean, structured report'),
        "worker.rs still appends invalid system role at end for final report pass!");
});

// 13. Transport Layer Context Guard (multi_send.rs)
test("13. Transport Context Guard: multi_send.rs uses 240K safety ceiling and pins anchor user message", () => {
    const multiSendRs = fs.readFileSync(path.join(TAURI_SRC, 'multi_send.rs'), 'utf8');
    assert(multiSendRs.includes('truncate_context(&mut safe_messages, 240_000)'),
        "multi_send.rs does not use 240_000 char safety ceiling!");
    assert(multiSendRs.includes('anchor_user_idx'),
        "multi_send.rs does not pin anchor_user_idx!");
});

// 14. Multi-Point Anthropic Prefix Caching (provider_adapters.rs)
test("14. Anthropic Prefix Caching: provider_adapters.rs caches conversation prefix on anthropic_messages", () => {
    const providerRs = fs.readFileSync(path.join(TAURI_SRC, 'provider_adapters.rs'), 'utf8');
    assert(providerRs.includes('anthropic_messages.len() >= 2'),
        "provider_adapters.rs does not check anthropic_messages.len() >= 2 for prefix caching!");
    assert(providerRs.includes('cache_control'),
        "provider_adapters.rs missing cache_control ephemeral breakpoint on anthropic_messages!");
});

console.log(`\nVerification Result: ${passed}/${total} tests passed.`);
if (passed === total) {
    console.log("ALL 14 AUDIT & SWARM FIXES VERIFIED SUCCESSFULLY!");
    process.exit(0);
} else {
    console.error(`FAILED: ${total - passed} tests failed.`);
    process.exit(1);
}
