use crate::runtime::state_machine::SessionMode;
use crate::runtime::ResponseMode;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum SkillType {
    UI,
    PDF,
    General,
}

impl SkillType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SkillType::UI => "ui",
            SkillType::PDF => "pdf",
            SkillType::General => "general",
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct IntentResult {
    pub mode: ResponseMode,
    pub session_mode: SessionMode,
    pub skill: Option<SkillType>,
    pub confidence: f32,
    pub lease: u32,
}

pub struct UnifiedIntentArbiter;

impl UnifiedIntentArbiter {
    pub fn resolve(prompt: &str) -> IntentResult {
        let p = prompt.to_lowercase();

        // TEMP_PHASE1: Simple robust regex heuristics
        let skill = if p.contains("pdf") || p.contains("report") || p.contains("document") {
            Some(SkillType::PDF)
        } else if p.contains("html")
            || p.contains("ui")
            || p.contains("css")
            || p.contains("canvas")
            || p.contains("website")
            || p.contains("design")
        {
            Some(SkillType::UI)
        } else {
            None
        };

        // Determine ResponseMode and SessionMode
        let (mode, session_mode) = if p.contains("/plan")
            || p.contains("create a plan")
            || p.contains("implement a large")
            || p.contains("refactor")
        {
            (ResponseMode::Planning, SessionMode::Planned)
        } else if p.contains("/direct") || p.contains("run tests") || p.contains("execute command")
        {
            (ResponseMode::ToolExecution, SessionMode::Direct)
        } else {
            match &skill {
                Some(SkillType::UI) | Some(SkillType::PDF) => {
                    (ResponseMode::Coding, SessionMode::Adaptive)
                }
                _ => (ResponseMode::Conversational, SessionMode::Adaptive),
            }
        };

        IntentResult {
            mode,
            session_mode,
            skill,
            confidence: 1.0,
            lease: 3, // lease = 3 turns before cooldown
        }
    }

    pub fn debug(result: &IntentResult) -> String {
        format!(
            "IntentArbiterResolved {{ mode: {:?}, session_mode: {:?}, skill: {:?}, confidence: {}, lease: {} }}",
            result.mode, result.session_mode, result.skill, result.confidence, result.lease
        )
    }
}
