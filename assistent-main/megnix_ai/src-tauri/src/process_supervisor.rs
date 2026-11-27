use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use sysinfo::{Pid, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, Mutex};
use tokio::time::timeout;
use uuid::Uuid;

#[derive(Debug)]
enum ProcessControl {
    Kill,
    Pause,
    Resume,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Agency {
    UserDirected,
    AiGenerated,
    SystemAutomation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProcessReason {
    UserCancel,
    Crash,
    PolicyBlock,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IntegrityStatus {
    Ok,
    Compromised,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessExitPayload {
    pub uuid: String,
    pub job_id: String,
    pub command_id: String,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub reason: ProcessReason,
    pub integrity: IntegrityStatus,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcessOutputPayload {
    pub uuid: String,
    pub job_id: String,
    pub command_id: String,
    pub timestamp: String,
    pub stream: u8, // 1 = stdout, 2 = stderr
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResourceUpdatePayload {
    pub uuid: String,
    pub job_id: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ManagedProcessStatus {
    Starting,
    Running,
    Paused,
    Exited,
}

/// How this session was created — spawned by us or adopted from user's environment.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SessionType {
    /// We own this process (piped stdin/stdout/stderr)
    Spawned,
    /// External terminal we attached to (Win32 I/O via SendInput/ReadBuffer)
    Adopted { pid: u32, start_time: u64 },
}

impl Default for SessionType {
    fn default() -> Self {
        SessionType::Spawned
    }
}

/// Signals detected from terminal output lines.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OutputSignal {
    /// Error or failure detected in output
    Error { message: String },
    /// Shell prompt detected — command finished, terminal is ready
    ShellReady,
    /// Terminal is waiting for user input (y/n, password, etc.)
    AwaitingInput { prompt: String },
    /// Progress indicator detected
    Progress { message: String },
}

/// Structured execution state — lets the AI reason about terminal state
/// instead of parsing raw text buffers.
#[derive(Debug, Clone, Serialize, Default)]
pub struct ExecutionState {
    /// Whether a command is currently running
    pub is_running: bool,
    /// Exit code of the last completed command
    pub exit_code: Option<i32>,
    /// The command string currently being executed
    pub current_command: Option<String>,
    /// Last detected shell prompt (e.g. "PS C:\Users>", "$")
    pub last_prompt: Option<String>,
    /// Last detected error message
    pub last_error: Option<String>,
    /// Timestamp of the most recent output line
    pub last_output_time: Option<String>,
    /// Whether the terminal is waiting for user input
    pub awaiting_input: bool,
    /// Accumulated signals from the current command's output
    pub recent_signals: Vec<OutputSignal>,
    /// History of all typed commands in this session
    pub command_history: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagedProcessSnapshot {
    pub uuid: String,
    pub job_id: String,
    pub command_id: String,
    pub agency: Agency,
    pub pid: Option<u32>,
    pub cmd_str: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub title: String,
    pub status: ManagedProcessStatus,
    pub started_at: String,
    pub last_update: String,
    pub output_tail: String,
    pub session_type: SessionType,
    pub execution_state: ExecutionState,
    pub purpose: Option<String>,
}

pub struct ManagedProcess {
    pub uuid: String,
    pub job_id: String,
    pub command_id: String,
    pub agency: Agency,
    pub pid: Option<u32>,
    pub cmd_str: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub title: String,
    pub status: ManagedProcessStatus,
    pub started_at: String,
    pub last_update: String,
    pub output_tail: String,
    pub session_type: SessionType,
    pub execution_state: ExecutionState,
    /// Purpose tag for session reuse (e.g. "powershell", "npm", "git")
    pub purpose: Option<String>,
    control_tx: mpsc::Sender<ProcessControl>,
    stdin_tx: mpsc::Sender<String>,
}

pub struct ProcessSupervisor {
    pub processes: Arc<Mutex<HashMap<String, ManagedProcess>>>,
    pub sys: Arc<Mutex<System>>,
}

impl ProcessSupervisor {
    pub fn new() -> Self {
        Self {
            processes: Arc::new(Mutex::new(HashMap::new())),
            sys: Arc::new(Mutex::new(System::new_all())),
        }
    }

    pub async fn kill_session(&self, uuid: &str) -> Result<(), String> {
        let processes = self.processes.lock().await;
        if let Some(proc) = processes.get(uuid) {
            let _ = proc.control_tx.send(ProcessControl::Kill).await;
            Ok(())
        } else {
            Err("Session not found".to_string())
        }
    }

    pub async fn kill_session_by_pid(&self, pid: u32) -> Result<(), String> {
        let processes = self.processes.lock().await;
        if let Some(proc) = processes.values().find(|p| p.pid == Some(pid)) {
            let _ = proc.control_tx.send(ProcessControl::Kill).await;
            Ok(())
        } else {
            Err("Session with PID not found".to_string())
        }
    }

    pub async fn spawn<R: tauri::Runtime>(
        &self,
        app: AppHandle<R>,
        job_id: String,
        command_id: String,
        cmd_str: String,
        args: Vec<String>,
        agency: Agency,
        cwd: Option<String>,
    ) -> Result<String, String> {
        let uuid = Uuid::new_v4().to_string();
        let (control_tx, mut control_rx) = mpsc::channel::<ProcessControl>(8);
        let (stdin_tx, mut stdin_rx) = mpsc::channel::<String>(32);
        let started_at = chrono::Utc::now().to_rfc3339();
        let title = command_title(&cmd_str, &args, cwd.as_deref());

        let managed = ManagedProcess {
            uuid: uuid.clone(),
            job_id: job_id.clone(),
            command_id: command_id.clone(),
            agency,
            pid: None,
            cmd_str: cmd_str.clone(),
            args: args.clone(),
            cwd: cwd.clone(),
            title: title.clone(),
            status: ManagedProcessStatus::Starting,
            started_at: started_at.clone(),
            last_update: started_at,
            output_tail: String::new(),
            session_type: SessionType::Spawned,
            execution_state: ExecutionState {
                is_running: true,
                current_command: Some(cmd_str.clone()),
                ..Default::default()
            },
            purpose: None,
            control_tx,
            stdin_tx,
        };

        self.processes.lock().await.insert(uuid.clone(), managed);

        let processes_clone = self.processes.clone();
        let sys_clone = self.sys.clone();
        let app_clone = app.clone();
        let uuid_clone = uuid.clone();

        // Emit SPAWNED
        let _ = app.emit(
            "process_spawned",
            serde_json::json!({
                "uuid": uuid_clone,
                "jobId": job_id,
                "commandId": command_id,
                "cmd_str": cmd_str.clone(),
                "cwd": cwd.clone().unwrap_or_else(|| ".".to_string()),
                "title": title
            }),
        );

        let job_id_spawn = job_id.clone();
        let command_id_spawn = command_id.clone();

        tokio::spawn(async move {
            let str_args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
            let path_buf = cwd.as_ref().map(std::path::Path::new);

            let mut child =
                match crate::executor::sandboxed_launcher::SandboxedProcessLauncher::launch_tokio(
                    &cmd_str, &str_args, path_buf, None,
                ) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("[PROCESS SUPERVISOR] Sandbox launch failed: {}", e);
                        let _ = app_clone.emit(
                            "process_exit",
                            ProcessExitPayload {
                                uuid: uuid_clone.clone(),
                                job_id: job_id_spawn.clone(),
                                command_id: command_id_spawn.clone(),
                                exit_code: None,
                                signal: None,
                                reason: ProcessReason::Crash,
                                integrity: IntegrityStatus::Ok,
                            },
                        );
                        processes_clone.lock().await.remove(&uuid_clone);
                        return;
                    }
                };

            let pid = child.id().unwrap() as i32; // sysinfo uses i32 mostly
            let start_time = chrono::Utc::now().to_rfc3339();
            {
                let mut processes = processes_clone.lock().await;
                if let Some(managed) = processes.get_mut(&uuid_clone) {
                    managed.pid = Some(pid as u32);
                    managed.status = ManagedProcessStatus::Running;
                    managed.last_update = start_time.clone();
                }
            }

            // Emit RUNNING
            let _ = app_clone.emit(
                "process_running",
                serde_json::json!({
                    "uuid": uuid_clone,
                    "pid": pid,
                    "startTime": start_time
                }),
            );

            // --- SPAWN TELEMETRY (Scoped to Child Life) ---
            let sys_telemetry = sys_clone; // Needed from outer scope
            let uuid_tel = uuid_clone.clone();
            let job_tel = job_id_spawn.clone();
            let app_tel = app_clone.clone();
            let pid_tel = Pid::from(pid as usize);

            let (telemetry_stop_tx, mut telemetry_stop_rx) = mpsc::channel::<()>(1);

            tokio::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_millis(1000));
                let mut polling_rate = 1000;

                // Reset system refresh for this PID to ensure accurate delta
                {
                    let mut sys = sys_telemetry.lock().await;
                    sys.refresh_processes(ProcessesToUpdate::Some(&[pid_tel]));
                }

                loop {
                    tokio::select! {
                        _ = telemetry_stop_rx.recv() => {
                            break;
                        }
                        _ = interval.tick() => {
                            let (cpu, mem) = {
                                let mut sys = sys_telemetry.lock().await;
                                // In sysinfo 0.31, refresh_processes is the correct way to refresh specific processes
                                sys.refresh_processes(ProcessesToUpdate::Some(&[pid_tel]));
                                if let Some(proc) = sys.process(pid_tel) {
                                    (proc.cpu_usage(), proc.memory())
                                } else {
                                    (0.0, 0)
                                }
                            };

                            let _ = app_tel.emit("resource_update", ResourceUpdatePayload {
                                uuid: uuid_tel.clone(),
                                job_id: job_tel.clone(),
                                cpu_percent: cpu,
                                memory_bytes: mem,
                                timestamp: chrono::Utc::now().to_rfc3339(),
                            });

                            // Adaptive Polling: Backoff if load > 10%
                            let new_rate = if cpu > 10.0 { 2000 } else { 1000 };
                            if new_rate != polling_rate {
                                polling_rate = new_rate;
                                interval = tokio::time::interval(Duration::from_millis(polling_rate));
                                // Fast-forward first tick
                                interval.tick().await;
                            }
                        }
                    }
                }
                println!("[TELEMETRY] Stopping for {}", uuid_tel);
            });
            // ----------------------------------------------

            let stdout = child.stdout.take().unwrap();
            let stderr = child.stderr.take().unwrap();
            let mut stdin = child.stdin.take();

            let app_stdin = app_clone.clone();
            let uuid_stdin = uuid_clone.clone();
            tokio::spawn(async move {
                while let Some(text) = stdin_rx.recv().await {
                    let Some(writer) = stdin.as_mut() else {
                        let _ = app_stdin.emit(
                            "process_control_error",
                            serde_json::json!({
                                "uuid": uuid_stdin.clone(),
                                "operation": "stdin",
                                "error": "Process stdin is not available"
                            }),
                        );
                        break;
                    };
                    if let Err(err) = writer.write_all(text.as_bytes()).await {
                        let _ = app_stdin.emit(
                            "process_control_error",
                            serde_json::json!({
                                "uuid": uuid_stdin.clone(),
                                "operation": "stdin",
                                "error": err.to_string()
                            }),
                        );
                        break;
                    }
                    let _ = writer.flush().await;
                }
            });

            let mut stdout_reader = BufReader::new(stdout).lines();
            let mut stderr_reader = BufReader::new(stderr).lines();

            let app_out = app_clone.clone();
            let uuid_out = uuid_clone.clone();
            let mut integrity = IntegrityStatus::Ok;
            let mut final_code = None;
            let mut final_signal = None;
            let exit_reason;

            loop {
                tokio::select! {
                    command = control_rx.recv() => {
                        match command {
                            Some(ProcessControl::Kill) => {
                                println!("[SUPERVISOR] Killing process {}", uuid_clone);
                                exit_reason = ProcessReason::UserCancel;
                                let _ = child.kill().await;
                                integrity = IntegrityStatus::Compromised;
                                final_signal = Some("SIGKILL".to_string());
                                break;
                            }
                            Some(ProcessControl::Pause) => {
                                if let Some(pid) = child.id() {
                                    match suspend_process_tree(pid) {
                                        Ok(()) => {
                                            let mut processes = processes_clone.lock().await;
                                            if let Some(managed) = processes.get_mut(&uuid_clone) {
                                                managed.status = ManagedProcessStatus::Paused;
                                                managed.last_update = chrono::Utc::now().to_rfc3339();
                                            }
                                            let _ = app_clone.emit(
                                                "process_paused",
                                                serde_json::json!({
                                                    "uuid": uuid_clone,
                                                    "pid": pid,
                                                    "timestamp": chrono::Utc::now().to_rfc3339()
                                                }),
                                            );
                                        }
                                        Err(err) => {
                                            let _ = app_clone.emit(
                                                "process_control_error",
                                                serde_json::json!({
                                                    "uuid": uuid_clone,
                                                    "operation": "pause",
                                                    "error": err
                                                }),
                                            );
                                        }
                                    }
                                }
                            }
                            Some(ProcessControl::Resume) => {
                                if let Some(pid) = child.id() {
                                    match resume_process_tree(pid) {
                                        Ok(()) => {
                                            let mut processes = processes_clone.lock().await;
                                            if let Some(managed) = processes.get_mut(&uuid_clone) {
                                                managed.status = ManagedProcessStatus::Running;
                                                managed.last_update = chrono::Utc::now().to_rfc3339();
                                            }
                                            let _ = app_clone.emit(
                                                "process_resumed",
                                                serde_json::json!({
                                                    "uuid": uuid_clone,
                                                    "pid": pid,
                                                    "timestamp": chrono::Utc::now().to_rfc3339()
                                                }),
                                            );
                                        }
                                        Err(err) => {
                                            let _ = app_clone.emit(
                                                "process_control_error",
                                                serde_json::json!({
                                                    "uuid": uuid_clone,
                                                    "operation": "resume",
                                                    "error": err
                                                }),
                                            );
                                        }
                                    }
                                }
                            }
                            None => {}
                        }
                    }
                    res = stdout_reader.next_line() => {
                        if let Ok(Some(line)) = res {
                            let signals = remember_output(&processes_clone, &uuid_out, &line).await;
                            let current_command_id = {
                                let processes = processes_clone.lock().await;
                                processes.get(&uuid_out).map(|p| p.command_id.clone()).unwrap_or_else(|| command_id_spawn.clone())
                            };
                            let _ = app_out.emit("process_output", ProcessOutputPayload {
                                uuid: uuid_out.clone(),
                                job_id: job_id_spawn.clone(),
                                command_id: current_command_id.clone(),
                                timestamp: chrono::Utc::now().to_rfc3339(),
                                stream: 1,
                                text: line.clone(),
                            });
                            let formatted_line = format!("{}\n", line);
                            let _ = app_out.emit(
                                "command-stdout",
                                serde_json::json!({
                                    "command_name": current_command_id,
                                    "chunk": formatted_line
                                }),
                            );
                            // Emit structured signals for AI real-time reaction
                            if !signals.is_empty() {
                                let _ = app_out.emit("terminal_signal", serde_json::json!({
                                    "uuid": uuid_out,
                                    "signals": signals,
                                    "timestamp": chrono::Utc::now().to_rfc3339(),
                                }));
                            }
                        }
                    }
                    res = stderr_reader.next_line() => {
                        if let Ok(Some(line)) = res {
                            let signals = remember_output(&processes_clone, &uuid_out, &line).await;
                            let current_command_id = {
                                let processes = processes_clone.lock().await;
                                processes.get(&uuid_out).map(|p| p.command_id.clone()).unwrap_or_else(|| command_id_spawn.clone())
                            };
                            let _ = app_out.emit("process_output", ProcessOutputPayload {
                                uuid: uuid_out.clone(),
                                job_id: job_id_spawn.clone(),
                                command_id: current_command_id.clone(),
                                timestamp: chrono::Utc::now().to_rfc3339(),
                                stream: 2,
                                text: line.clone(),
                            });
                            let formatted_line = format!("{}\n", line);
                            let _ = app_out.emit(
                                "command-stderr",
                                serde_json::json!({
                                    "command_name": current_command_id,
                                    "chunk": formatted_line
                                }),
                            );
                            if !signals.is_empty() {
                                let _ = app_out.emit("terminal_signal", serde_json::json!({
                                    "uuid": uuid_out,
                                    "signals": signals,
                                    "timestamp": chrono::Utc::now().to_rfc3339(),
                                }));
                            }
                        }
                    }
                    status = child.wait() => {
                        match status {
                            Ok(s) => {
                                final_code = s.code();
                                exit_reason = if final_code == Some(0) { ProcessReason::Unknown } else { ProcessReason::Crash };
                            }
                            Err(_) => {
                                exit_reason = ProcessReason::Crash;
                            }
                        }
                        break;
                    }
                }
            }

            // Final wait to ensure exit and clean up
            let _ = child.wait().await;

            // KILL TELEMETRY
            let _ = telemetry_stop_tx.send(()).await;

            let _ = app_clone.emit(
                "process_exit",
                ProcessExitPayload {
                    uuid: uuid_clone.clone(),
                    job_id: job_id_spawn.clone(),
                    command_id: command_id_spawn.clone(),
                    exit_code: final_code,
                    signal: final_signal,
                    reason: exit_reason,
                    integrity,
                },
            );
            {
                let mut processes = processes_clone.lock().await;
                if let Some(managed) = processes.get_mut(&uuid_clone) {
                    managed.status = ManagedProcessStatus::Exited;
                    managed.last_update = chrono::Utc::now().to_rfc3339();
                    managed.execution_state.is_running = false;
                    managed.execution_state.exit_code = final_code;
                    managed.execution_state.awaiting_input = false;
                    managed.execution_state.current_command = None;
                }
            }
        });

        Ok(uuid)
    }

    pub async fn kill(&self, uuid: &str) -> Result<(), String> {
        let processes = self.processes.lock().await;
        if let Some(managed) = processes.get(uuid) {
            let _ = managed.control_tx.send(ProcessControl::Kill).await;
            Ok(())
        } else {
            Err("Process not found".to_string())
        }
    }

    pub async fn pause(&self, uuid: &str) -> Result<(), String> {
        let processes = self.processes.lock().await;
        if let Some(managed) = processes.get(uuid) {
            match managed.status {
                ManagedProcessStatus::Exited => Err("Process has already exited".to_string()),
                ManagedProcessStatus::Paused => Ok(()),
                _ => {
                    let _ = managed.control_tx.send(ProcessControl::Pause).await;
                    Ok(())
                }
            }
        } else {
            Err("Process not found".to_string())
        }
    }

    pub async fn resume(&self, uuid: &str) -> Result<(), String> {
        let processes = self.processes.lock().await;
        if let Some(managed) = processes.get(uuid) {
            match managed.status {
                ManagedProcessStatus::Exited => Err("Process has already exited".to_string()),
                ManagedProcessStatus::Running => Ok(()),
                _ => {
                    let _ = managed.control_tx.send(ProcessControl::Resume).await;
                    Ok(())
                }
            }
        } else {
            Err("Process not found".to_string())
        }
    }

    pub async fn write_stdin(&self, uuid: &str, text: String) -> Result<(), String> {
        let mut processes = self.processes.lock().await;
        if let Some(managed) = processes.get_mut(uuid) {
            match managed.status {
                ManagedProcessStatus::Exited => Err("Process has already exited".to_string()),
                _ => {
                    let clean_cmd = text.trim().to_string();
                    if !clean_cmd.is_empty() {
                        managed.execution_state.command_history.push(clean_cmd);
                    }
                    managed
                        .stdin_tx
                        .send(text)
                        .await
                        .map_err(|_| "Process stdin channel is closed".to_string())
                }
            }
        } else {
            Err("Process not found".to_string())
        }
    }

    pub async fn snapshot(&self) -> Vec<ManagedProcessSnapshot> {
        self.processes
            .lock()
            .await
            .values()
            .map(|managed| ManagedProcessSnapshot {
                uuid: managed.uuid.clone(),
                job_id: managed.job_id.clone(),
                command_id: managed.command_id.clone(),
                agency: managed.agency.clone(),
                pid: managed.pid,
                cmd_str: managed.cmd_str.clone(),
                args: managed.args.clone(),
                cwd: managed.cwd.clone(),
                title: managed.title.clone(),
                status: managed.status.clone(),
                started_at: managed.started_at.clone(),
                last_update: managed.last_update.clone(),
                output_tail: managed.output_tail.clone(),
                session_type: managed.session_type.clone(),
                execution_state: managed.execution_state.clone(),
                purpose: managed.purpose.clone(),
            })
            .collect()
    }

    /// Find an idle session that matches the given purpose, or create a new one.
    /// This prevents spawning a new terminal for every single command.
    pub async fn get_or_create_session<R: tauri::Runtime>(
        &self,
        app: AppHandle<R>,
        purpose: &str,
    ) -> Result<String, String> {
        // 1. Look for an idle Spawned session with matching purpose
        {
            let processes = self.processes.lock().await;
            for managed in processes.values() {
                if managed.session_type == SessionType::Spawned
                    && managed.status == ManagedProcessStatus::Running
                    && !managed.execution_state.is_running
                    && !managed.execution_state.awaiting_input
                    && managed.purpose.as_deref() == Some(purpose)
                {
                    eprintln!(
                        "[SESSION] Reusing idle session {} for purpose '{}'",
                        managed.uuid, purpose
                    );
                    return Ok(managed.uuid.clone());
                }
            }
        }

        // 2. No idle session found — spawn a new one
        let shell = if purpose.contains("python") {
            "python".to_string()
        } else {
            "powershell.exe".to_string()
        };

        let uuid = self
            .spawn(
                app,
                format!("session-{}", purpose),
                format!("auto-{}", uuid::Uuid::new_v4()),
                shell,
                vec![],
                Agency::AiGenerated,
                None,
            )
            .await?;

        // Tag the session with its purpose
        {
            let mut processes = self.processes.lock().await;
            if let Some(managed) = processes.get_mut(&uuid) {
                managed.purpose = Some(purpose.to_string());
            }
        }

        eprintln!(
            "[SESSION] Created new session {} for purpose '{}'",
            uuid, purpose
        );
        Ok(uuid)
    }

    /// Adopt an external physical terminal into the supervisor registry.
    /// This makes physical terminals show up in the same session list as spawned ones.
    pub async fn adopt_terminal(
        &self,
        pid: u32,
        title: String,
        cwd: Option<String>,
        start_time: u64,
    ) -> String {
        let uuid = uuid::Uuid::new_v4().to_string();
        let now = chrono::Utc::now().to_rfc3339();

        // Adopted sessions use dummy channels (we don't control their stdin/lifecycle)
        let (control_tx, _control_rx) = mpsc::channel::<ProcessControl>(1);
        let (stdin_tx, _stdin_rx) = mpsc::channel::<String>(1);

        let managed = ManagedProcess {
            uuid: uuid.clone(),
            job_id: format!("adopted-{}", pid),
            command_id: format!("physical-{}", pid),
            agency: Agency::UserDirected,
            pid: Some(pid),
            cmd_str: title.clone(),
            args: vec![],
            cwd,
            title,
            status: ManagedProcessStatus::Running,
            started_at: now.clone(),
            last_update: now,
            output_tail: String::new(),
            session_type: SessionType::Adopted { pid, start_time },
            execution_state: ExecutionState {
                is_running: true,
                ..Default::default()
            },
            purpose: None,
            control_tx,
            stdin_tx,
        };

        self.processes.lock().await.insert(uuid.clone(), managed);
        eprintln!(
            "[SESSION] Adopted physical terminal PID {} (start_time {}) as session {}",
            pid, start_time, uuid
        );
        uuid
    }

    /// Check if a terminal PID is already adopted.
    pub async fn is_adopted(&self, pid: u32, start_time: u64) -> bool {
        self.processes.lock().await.values().any(|m| {
            matches!(&m.session_type, SessionType::Adopted { pid: p, start_time: st } if *p == pid && *st == start_time)
        })
    }

    /// Garbage-collect idle and dead sessions.
    /// Returns UUIDs of removed sessions.
    pub async fn gc_idle_sessions(&self, max_idle_secs: u64) -> Vec<String> {
        let now = chrono::Utc::now();
        let mut to_remove = Vec::new();

        {
            let processes = self.processes.lock().await;
            for (uuid, managed) in processes.iter() {
                // Skip actively running sessions
                if managed.execution_state.is_running {
                    continue;
                }

                // Check idle time based on last_update
                if let Ok(last) = chrono::DateTime::parse_from_rfc3339(&managed.last_update) {
                    let idle_secs = (now - last.with_timezone(&chrono::Utc))
                        .num_seconds()
                        .unsigned_abs();
                    if idle_secs > max_idle_secs {
                        to_remove.push(uuid.clone());
                        continue;
                    }
                }

                // For adopted sessions, check if the PID still exists and is the same process
                if let SessionType::Adopted { pid, start_time } = &managed.session_type {
                    let mut sys = self.sys.lock().await;
                    let pid_val = sysinfo::Pid::from(*pid as usize);
                    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[pid_val]));
                    if let Some(proc) = sys.process(pid_val) {
                        if proc.start_time() != *start_time {
                            to_remove.push(uuid.clone());
                        }
                    } else {
                        to_remove.push(uuid.clone());
                    }
                }

                // Exited sessions older than idle timeout → remove
                if managed.status == ManagedProcessStatus::Exited {
                    to_remove.push(uuid.clone());
                }
            }
        }

        // Remove them
        if !to_remove.is_empty() {
            let mut processes = self.processes.lock().await;
            for uuid in &to_remove {
                processes.remove(uuid);
                eprintln!("[SESSION GC] Removed idle/dead session {}", uuid);
            }
        }

        to_remove
    }
}

/// Start the session garbage collector as a background task.
/// Runs every 60 seconds, removes sessions idle for more than `idle_timeout_secs`.
pub fn start_session_gc<R: tauri::Runtime + 'static>(
    supervisor: Arc<Mutex<ProcessSupervisor>>,
    app: AppHandle<R>,
    idle_timeout_secs: u64,
) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            let sup = supervisor.lock().await;
            let removed = sup.gc_idle_sessions(idle_timeout_secs).await;
            drop(sup);

            for uuid in &removed {
                let _ = app.emit(
                    "session_expired",
                    serde_json::json!({
                        "uuid": uuid,
                        "reason": "idle_timeout",
                        "timestamp": chrono::Utc::now().to_rfc3339(),
                    }),
                );
            }
        }
    });
}

/// Detect structured signals from a terminal output line.
fn detect_output_signals(line: &str) -> Vec<OutputSignal> {
    let mut signals = Vec::new();
    let lower = line.to_lowercase();
    let trimmed = line.trim();

    // --- Error Detection ---
    let error_patterns = [
        "error",
        "err!",
        "failed",
        "failure",
        "fatal",
        "exception",
        "panic",
        "segfault",
        "denied",
        "not found",
        "cannot find",
        "no such file",
        "permission denied",
        "access denied",
    ];
    for pattern in &error_patterns {
        if lower.contains(pattern) {
            signals.push(OutputSignal::Error {
                message: trimmed.to_string(),
            });
            break;
        }
    }

    // --- Awaiting Input Detection ---
    let input_patterns = [
        "(y/n)",
        "(yes/no)",
        "[y/n]",
        "[yes/no]",
        "press any key",
        "press enter",
        "continue?",
        "password:",
        "passphrase:",
        "are you sure",
        "do you want to",
        "overwrite?",
        "proceed?",
    ];
    for pattern in &input_patterns {
        if lower.contains(pattern) {
            signals.push(OutputSignal::AwaitingInput {
                prompt: trimmed.to_string(),
            });
            break;
        }
    }

    // --- Shell Prompt Detection (command finished) ---
    let prompt_patterns = [
        "PS ", "PS>", "> ",   // PowerShell prompts
        "$ ",   // bash/zsh prompt
        "C:\\", // cmd.exe prompt
    ];
    if prompt_patterns.iter().any(|p| trimmed.starts_with(p))
        || (trimmed.ends_with('>') && trimmed.len() < 120)
        || (trimmed.ends_with("$ ") && trimmed.len() < 120)
    {
        signals.push(OutputSignal::ShellReady);
    }

    // --- Progress Detection ---
    let progress_patterns = [
        "downloading",
        "installing",
        "compiling",
        "building",
        "extracting",
        "linking",
        "resolving",
        "fetching",
        "progress",
        "...",
    ];
    if progress_patterns.iter().any(|p| lower.contains(p)) {
        signals.push(OutputSignal::Progress {
            message: trimmed.to_string(),
        });
    }

    signals
}

async fn remember_output(
    processes: &Arc<Mutex<HashMap<String, ManagedProcess>>>,
    uuid: &str,
    line: &str,
) -> Vec<OutputSignal> {
    const MAX_TAIL: usize = 16_384;
    const MAX_SIGNALS: usize = 50;
    let now = chrono::Utc::now().to_rfc3339();
    let signals = detect_output_signals(line);

    let mut processes = processes.lock().await;
    if let Some(managed) = processes.get_mut(uuid) {
        // Update output buffer
        managed.output_tail.push_str(line);
        managed.output_tail.push('\n');
        if managed.output_tail.len() > MAX_TAIL {
            let mut keep_from = managed.output_tail.len().saturating_sub(MAX_TAIL);
            while keep_from < managed.output_tail.len()
                && !managed.output_tail.is_char_boundary(keep_from)
            {
                keep_from += 1;
            }
            managed.output_tail = managed.output_tail[keep_from..].to_string();
        }
        managed.last_update = now.clone();

        // Update structured execution state from detected signals
        managed.execution_state.last_output_time = Some(now);
        for signal in &signals {
            match signal {
                OutputSignal::Error { message } => {
                    managed.execution_state.last_error = Some(message.clone());
                }
                OutputSignal::ShellReady => {
                    managed.execution_state.is_running = false;
                    managed.execution_state.awaiting_input = false;
                    managed.execution_state.last_prompt = Some(line.trim().to_string());
                }
                OutputSignal::AwaitingInput { .. } => {
                    managed.execution_state.awaiting_input = true;
                }
                OutputSignal::Progress { .. } => {
                    managed.execution_state.is_running = true;
                }
            }
        }
        // Keep recent signals bounded
        managed
            .execution_state
            .recent_signals
            .extend(signals.clone());
        if managed.execution_state.recent_signals.len() > MAX_SIGNALS {
            let drain_count = managed.execution_state.recent_signals.len() - MAX_SIGNALS;
            managed.execution_state.recent_signals.drain(..drain_count);
        }
    }

    signals
}

fn command_title(cmd: &str, args: &[String], cwd: Option<&str>) -> String {
    let joined = std::iter::once(cmd)
        .chain(args.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" ");
    let lower = joined.to_lowercase();
    let base = if lower.contains("cargo") {
        "Rust Build"
    } else if lower.contains("npm") || lower.contains("node") {
        "Node/NPM"
    } else if lower.contains("python") || lower.contains("py ") {
        "Python"
    } else if lower.contains("git") {
        "Git"
    } else if lower.contains("docker") {
        "Docker"
    } else if lower.contains("powershell") || lower.contains("pwsh") {
        "PowerShell"
    } else if lower.contains("cmd") {
        "Command Prompt"
    } else {
        cmd
    };

    match cwd.and_then(|path| std::path::Path::new(path).file_name()) {
        Some(folder) => format!("{} - {}", base, folder.to_string_lossy()),
        None => base.to_string(),
    }
}

#[cfg(target_os = "windows")]
fn suspend_process_tree(root_pid: u32) -> Result<(), String> {
    set_process_tree_suspended(root_pid, true)
}

#[cfg(target_os = "windows")]
fn resume_process_tree(root_pid: u32) -> Result<(), String> {
    set_process_tree_suspended(root_pid, false)
}

#[cfg(not(target_os = "windows"))]
fn suspend_process_tree(_root_pid: u32) -> Result<(), String> {
    Err("Pause is only implemented on Windows".to_string())
}

#[cfg(not(target_os = "windows"))]
fn resume_process_tree(_root_pid: u32) -> Result<(), String> {
    Err("Resume is only implemented on Windows".to_string())
}

#[cfg(target_os = "windows")]
fn set_process_tree_suspended(root_pid: u32, suspend: bool) -> Result<(), String> {
    use std::collections::HashSet;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, Thread32First, Thread32Next,
        PROCESSENTRY32W, TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32,
    };
    use windows::Win32::System::Threading::{
        OpenThread, ResumeThread, SuspendThread, THREAD_SUSPEND_RESUME,
    };

    let mut target_pids = HashSet::from([root_pid]);

    unsafe {
        let process_snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)
            .map_err(|e| format!("CreateToolhelp32Snapshot(process): {e}"))?;
        if process_snapshot == INVALID_HANDLE_VALUE {
            return Err("CreateToolhelp32Snapshot(process) returned invalid handle".to_string());
        }

        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };

        if Process32FirstW(process_snapshot, &mut entry).is_ok() {
            let mut changed = true;
            while changed {
                changed = false;
                loop {
                    if target_pids.contains(&entry.th32ParentProcessID)
                        && target_pids.insert(entry.th32ProcessID)
                    {
                        changed = true;
                    }
                    if Process32NextW(process_snapshot, &mut entry).is_err() {
                        break;
                    }
                }
                entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
                if Process32FirstW(process_snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(process_snapshot);

        let thread_snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)
            .map_err(|e| format!("CreateToolhelp32Snapshot(thread): {e}"))?;
        if thread_snapshot == INVALID_HANDLE_VALUE {
            return Err("CreateToolhelp32Snapshot(thread) returned invalid handle".to_string());
        }

        let mut thread = THREADENTRY32 {
            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut touched = 0usize;

        if Thread32First(thread_snapshot, &mut thread).is_ok() {
            loop {
                if target_pids.contains(&thread.th32OwnerProcessID) {
                    if let Ok(handle) =
                        OpenThread(THREAD_SUSPEND_RESUME, false, thread.th32ThreadID)
                    {
                        if suspend {
                            let _ = SuspendThread(handle);
                        } else {
                            loop {
                                let previous_count = ResumeThread(handle);
                                if previous_count <= 1 || previous_count == u32::MAX {
                                    break;
                                }
                            }
                        }
                        touched += 1;
                        let _ = CloseHandle(handle);
                    }
                }
                if Thread32Next(thread_snapshot, &mut thread).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(thread_snapshot);

        if touched == 0 {
            Err(format!(
                "No threads found for process tree rooted at {root_pid}"
            ))
        } else {
            Ok(())
        }
    }
}
