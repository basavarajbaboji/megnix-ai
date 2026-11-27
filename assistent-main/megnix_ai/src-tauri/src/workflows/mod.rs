// src-tauri/src/workflows/mod.rs
pub mod inbox_assistant;
pub mod legacy;

pub use inbox_assistant::get_morning_brief;
pub use legacy::*;
