// src-tauri/src/path/parser.rs
use crate::path::errors::{PathError, PathResult};
use once_cell::sync::Lazy;
use regex::{Captures, Regex};
use std::path::Path;

static PERCENT_ENV_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"%([A-Za-z_][A-Za-z0-9_]*)%").unwrap());

pub fn expand_raw_input(input: &str) -> PathResult<String> {
    expand_raw_input_with_cwd(input, None)
}

pub fn expand_raw_input_with_cwd(input: &str, effective_cwd: Option<&Path>) -> PathResult<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }

    // 1. Expand Windows-style %VAR% tokens (%cd%, %USERPROFILE%, %TEMP%, %APPDATA%, etc.)
    let percent_expanded = PERCENT_ENV_REGEX
        .replace_all(trimmed, |caps: &Captures| {
            let var_name = &caps[1];
            if var_name.eq_ignore_ascii_case("cd") {
                effective_cwd
                    .map(|p| p.to_string_lossy().to_string())
                    .or_else(|| {
                        std::env::current_dir()
                            .ok()
                            .map(|p| p.to_string_lossy().to_string())
                    })
                    .unwrap_or_else(|| ".".to_string())
            } else if let Ok(val) = std::env::var(var_name) {
                val
            } else {
                caps[0].to_string()
            }
        })
        .to_string();

    // 2. Expand ~ and Unix-style $VAR / ${VAR} via shellexpand
    let expanded = shellexpand::full(&percent_expanded)
        .map_err(|e| PathError::ExpansionError(e.to_string()))?;

    Ok(expanded.into_owned())
}
