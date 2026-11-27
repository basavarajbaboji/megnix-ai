pub mod context_builder;
pub mod token_counter;


use crate::arbiter::IntentResult;
use crate::runtime::RuntimeState;
use sha2::{Digest, Sha256};

pub struct ContextCollector;

impl ContextCollector {
    pub fn collect(state: &RuntimeState, intent: &IntentResult, user_message: &str) -> String {
        // Collect simple compressed runtime state
        let skill_str = intent.skill.as_ref().map(|s| s.as_str()).unwrap_or("none");
        let mode_str = format!("{:?}", state.active_mode);

        format!(
            "active_skill=\"{}\"\nreasoning_mode=\"{}\"\nruntime_state={{\n  \"degraded_mode\": {},\n  \"unsafe_mode\": {},\n  \"workspace\": \"{}\"\n}}",
            skill_str,
            mode_str,
            state.degraded_mode,
            state.unsafe_mode,
            state.active_workspace.to_string_lossy().replace("\\", "\\\\")
        )
    }
}

pub struct PromptAssembler;

impl PromptAssembler {
    pub fn assemble(
        static_system_prompt: &str,
        dynamic_context_envelope: &str,
        user_message: &str,
    ) -> (String, String) {
        // Enforce the STATIC vs DYNAMIC prompt split!
        // System Prompt remains strictly static to enable local KV cache reuse.
        let static_prompt = static_system_prompt.trim().to_string();

        // Dynamic context is injected strictly as a prefix envelope in the user role
        let user_envelope = if dynamic_context_envelope.trim().is_empty() {
            user_message.to_string()
        } else {
            format!(
                "<context>\n{}\n</context>\n\n{}",
                dynamic_context_envelope, user_message
            )
        };

        (static_prompt, user_envelope)
    }

    pub fn fingerprint(prompt: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(prompt.as_bytes());
        let result = hasher.finalize();
        format!("{:x}", result)
    }
}
