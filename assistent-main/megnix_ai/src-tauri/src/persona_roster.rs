use crate::character_db::Character;

/// Native Roster Version - incrementing this forces an automatic atomic sync in SQLite
pub const ROSTER_VERSION: &str = "4.0";

/// Single source of truth for hardcoded plug-and-play default personas.
/// Add cards here one-by-one when instructed.
pub fn get_default_personas() -> Vec<Character> {
    vec![
        // Add new default personas here one by one
    ]
}
