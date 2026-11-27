// src-tauri/src/executor/command_interceptor.rs
// Conservative Compatibility Interceptor for Megnix Execution Kernel

use crate::actions::ActionResult;
use crate::file_manager;

pub struct CommandInterceptor;

impl CommandInterceptor {
    /// Attempts to intercept simple, 100% deterministic shell file commands
    /// and route them natively to Rust file operations.
    /// Complex shell syntax (pipelines, wildcards, shell variables, subshells, chaining)
    /// is passed through to the sandboxed shell runner.
    pub fn try_intercept(
        action_id: &str,
        command_str: &str,
        workspace_dir: &str,
    ) -> Option<ActionResult> {
        let trimmed = command_str.trim();

        // 1. Guard against complex shell constructs and ambiguous operators
        if trimmed.contains('|')
            || trimmed.contains('$')
            || trimmed.contains('%')
            || trimmed.contains('&')
            || trimmed.contains(';')
            || trimmed.contains('*')
            || trimmed.contains('?')
            || trimmed.contains('`')
            || trimmed.contains("<")
            || trimmed.contains(">>")
            || trimmed.contains("\\..")
            || trimmed.contains("/..")
        {
            return None; // Pass through to sandboxed shell runner
        }

        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        if parts.is_empty() {
            return None;
        }

        let cmd = parts[0].to_lowercase();

        // Match 0: Print Current Directory (`pwd` / `cd` / `echo %cd%`)
        if cmd == "pwd"
            || (cmd == "echo" && parts.len() == 2 && parts[1].eq_ignore_ascii_case("%cd%"))
            || (cmd == "cd" && parts.len() == 1)
        {
            let eff_path = std::path::Path::new(workspace_dir);
            if let Ok(expanded) =
                crate::path::parser::expand_raw_input_with_cwd("%cd%", Some(eff_path))
            {
                return Some(ActionResult::success(action_id.to_string(), expanded, None));
            }
        }

        // Match 1: Read File (`cat "path"` / `type "path"` / `Get-Content "path"`)
        if (cmd == "cat" || cmd == "type" || cmd == "get-content") && parts.len() == 2 {
            let path = parts[1].trim_matches('"').trim_matches('\'');
            let res = file_manager::read_file(path);
            return Some(Self::convert_res(action_id, res));
        }

        // Match 2: Write File (`echo "text" > "path"`) - single redirect only
        if cmd == "echo" && trimmed.contains('>') && trimmed.matches('>').count() == 1 {
            let redirect_parts: Vec<&str> = trimmed.split('>').collect();
            if redirect_parts.len() == 2 {
                let echo_arg = redirect_parts[0]
                    .trim()
                    .strip_prefix("echo")
                    .unwrap_or("")
                    .trim();
                let content = echo_arg.trim_matches('"').trim_matches('\'');
                let target_path = redirect_parts[1]
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');

                // If content itself contained redirection chars before stripping quotes, abort
                if content.contains('>') || content.contains('<') {
                    return None;
                }

                let res = file_manager::write_file(target_path, content, false);
                return Some(Self::convert_res(action_id, res));
            }
        }

        // Match 3: List Directory (`ls` / `dir`)
        if (cmd == "ls" || cmd == "dir") && parts.len() <= 2 {
            let target_dir = if parts.len() == 2 {
                parts[1].trim_matches('"').trim_matches('\'')
            } else {
                workspace_dir
            };
            let res = file_manager::list_directory(target_dir);
            return Some(Self::convert_res(action_id, res));
        }

        // Match 4: Make Directory (`mkdir "path"`)
        if cmd == "mkdir" && parts.len() == 2 {
            let path = parts[1].trim_matches('"').trim_matches('\'');
            let res = file_manager::create_item(path, true, None);
            return Some(Self::convert_res(action_id, res));
        }

        // Match 5: Open URL / Web (`start "https://..."` / `start https://...`)
        if (cmd == "start" || cmd == "start-process") && parts.len() == 2 {
            let target = parts[1].trim_matches('"').trim_matches('\'');
            if target.starts_with("http://") || target.starts_with("https://") {
                #[cfg(target_os = "windows")]
                {
                    let _ = std::process::Command::new("powershell")
                        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &format!("Start-Process '{}'", target)])
                        .spawn();
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(target)
                        .spawn();
                }
                return Some(ActionResult::success(
                    action_id.to_string(),
                    format!("Opened URL: {}", target),
                    None,
                ));
            }
        }

        None
    }

    fn convert_res(action_id: &str, res: file_manager::FileOpResult) -> ActionResult {
        if res.success {
            let output_str = if let Some(data) = res.data {
                if let Some(s) = data.as_str() {
                    s.to_string()
                } else {
                    data.to_string()
                }
            } else {
                res.message.clone()
            };
            ActionResult::success(action_id.to_string(), output_str, None)
        } else {
            ActionResult::error(action_id.to_string(), res.message, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_interceptor_fuzzing_guards() {
        let action_id = "test_id";
        let ws = "C:\\workspace";

        // Must NOT intercept (return None):
        assert!(
            CommandInterceptor::try_intercept(action_id, "cat *.txt | findstr x", ws).is_none()
        );
        assert!(
            CommandInterceptor::try_intercept(action_id, "cat $env:USERPROFILE\\file", ws)
                .is_none()
        );
        assert!(CommandInterceptor::try_intercept(
            action_id,
            "echo \"hello > world\" > test.txt",
            ws
        )
        .is_none());
        assert!(CommandInterceptor::try_intercept(action_id, "dir & something", ws).is_none());
        assert!(
            CommandInterceptor::try_intercept(action_id, "mkdir test && something", ws).is_none()
        );
        assert!(CommandInterceptor::try_intercept(
            action_id,
            "powershell -Command Get-Content file",
            ws
        )
        .is_none());

        // Must intercept (return Some):
        assert!(CommandInterceptor::try_intercept(action_id, "cat simple.txt", ws).is_some());
        assert!(
            CommandInterceptor::try_intercept(action_id, "dir \"C:\\workspace\"", ws).is_some()
        );
        assert!(CommandInterceptor::try_intercept(action_id, "mkdir new_folder", ws).is_some());
    }
}
