use crate::actions::{Action, ActionCall, ActionCategory, FileOp, FileScope};
use crate::process_capability::CommandSource;
use crate::runtime::service_trait::{
    ServiceCapability, ServiceRequest, ServiceResponse, ToolService,
};
use async_trait::async_trait;

pub struct FileSystemService;

#[async_trait]
impl ToolService for FileSystemService {
    fn name(&self) -> &str {
        "filesystem"
    }

    fn capabilities(&self) -> Vec<ServiceCapability> {
        vec![ServiceCapability::ReadFiles, ServiceCapability::WriteFiles]
    }

    async fn execute(&self, request: ServiceRequest, app: tauri::AppHandle) -> ServiceResponse {
        let op = request.operation.clone();
        let path = match request.args.get("path").and_then(|v| v.as_str()) {
            Some(p) => p.to_string(),
            None => {
                return ServiceResponse::err(
                    request.request_id,
                    "Missing required argument 'path'".to_string(),
                    "MISSING_ARGUMENT".to_string(),
                );
            }
        };

        let target_path = request
            .args
            .get("target_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let content = request
            .args
            .get("content")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let scope = match request.args.get("scope").and_then(|v| v.as_str()) {
            Some("workspace") => FileScope::Workspace,
            Some("scratch") => FileScope::Scratch,
            Some("documents") => FileScope::Documents,
            Some("downloads") => FileScope::Downloads,
            Some("home") => FileScope::Home,
            Some("desktop") => FileScope::Desktop,
            _ => FileScope::Workspace,
        };

        let file_op = match op.to_lowercase().as_str() {
            "read" => FileOp::Read,
            "write" => FileOp::Write,
            "append" => FileOp::Append,
            "move" | "mv" => FileOp::Move,
            "copy" | "cp" => FileOp::Copy,
            "delete" | "remove" => FileOp::Delete,
            "rename" => FileOp::Rename,
            "list" | "ls" => FileOp::List,
            "search" => FileOp::Search,
            "info" | "metadata" => FileOp::Metadata,
            "tree" | "list_tree" => FileOp::Tree,
            "size" | "get_size" => FileOp::Size,
            "summarize" => FileOp::Summarize,
            "create" => FileOp::Create,
            "create_directory" | "mkdir" => FileOp::CreateDirectory,
            "exists" => FileOp::Exists,
            "touch" => FileOp::Touch,
            "find_regex" | "grep" => FileOp::FindRegex,
            "calculate_hash" | "hash" => FileOp::CalculateHash,
            "archive" | "zip" => FileOp::Archive,
            "replace" | "replace_content" => FileOp::Replace,
            "extract" | "unzip" => FileOp::Extract,
            "get_permissions" => FileOp::GetPermissions,
            "set_permissions" => FileOp::SetPermissions,
            "disk_space" | "df" => FileOp::DiskSpace,
            _ => FileOp::Unknown,
        };

        let action = Action::FileSystemOp {
            op: file_op,
            path,
            target_path,
            content,
            scope: Some(scope),
            start_line: request
                .args
                .get("start_line")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize),
            end_line: request
                .args
                .get("end_line")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize),
            target_content: request
                .args
                .get("target_content")
                .or_else(|| request.args.get("target"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            replacement_content: request
                .args
                .get("replacement_content")
                .or_else(|| request.args.get("replacement"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        };

        let call = ActionCall {
            id: request.request_id.clone(),
            category: ActionCategory::File,
            action,
            timestamp: chrono::Utc::now().timestamp_millis(),
            retry: None,
            auto_approve: true,
            is_confirmed: true,
            recovery_attempt: false,
        };

        match crate::dispatch::dispatch_action(call, CommandSource::Llm, app).await {
            Ok(result) => {
                let duration_ms = result.duration_ms;
                let mut resp = ServiceResponse {
                    request_id: result.id.clone(),
                    success: result.success,
                    message: result.message.clone(),
                    data: result.data.clone(),
                    error: result.error.clone(),
                    duration_ms,
                };
                if !result.success && resp.error.is_none() {
                    resp.error = Some(result.message);
                }
                resp
            }
            Err(e) => ServiceResponse::err(
                request.request_id,
                "FileSystem execution failed".to_string(),
                e,
            ),
        }
    }
}
