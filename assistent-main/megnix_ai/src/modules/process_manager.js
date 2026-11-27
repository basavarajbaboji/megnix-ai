/**
 * Process Manager & Control Plane Module
 * 
 * Authoritative supervisor for backend processes, terminal command execution,
 * process lifecycle events (spawned, running, output, pause, resume, exit, orphaned),
 * interactive stdin streaming, resource telemetry, and authoritative kill switches.
 */

// Safe fallback for terminal name resolver
function safeResolveTerminalName(cmd_str) {
  if (typeof window !== 'undefined' && typeof window.resolveTerminalName === 'function') {
    return window.resolveTerminalName(cmd_str);
  }
  if (!cmd_str) return 'Terminal';
  const parts = cmd_str.trim().split(/\s+/);
  return parts[0] || 'Terminal';
}

// IPC helper wrappers
async function invokeIPC(cmd, args = {}) {
  if (typeof window !== 'undefined' && typeof window.ipcInvoke === 'function') {
    return await window.ipcInvoke(cmd, args);
  }
  if (typeof window !== 'undefined' && window.__TAURI__?.core?.invoke) {
    return await window.__TAURI__.core.invoke(cmd, args);
  }
  console.warn(`[PROCESS] ipcInvoke not available for '${cmd}'`);
  return null;
}

async function listenIPC(eventName, handler) {
  if (typeof window !== 'undefined' && typeof window.listen === 'function') {
    return await window.listen(eventName, handler);
  }
  if (typeof window !== 'undefined' && window.__TAURI__?.event?.listen) {
    return await window.__TAURI__.event.listen(eventName, handler);
  }
  return () => {};
}

export const ProcessManager = (() => {
  let _activeUuid = null;
  let _activeJobId = null;
  let _isKillPending = false;
  let _unlisteners = [];
  let _resolvers = new Map(); // uuid -> { resolve, reject, output }
  let _processes = new Map(); // uuid -> durable process metadata and output tail

  return {
    get activeUuid() { return _activeUuid; },
    get isKillPending() { return _isKillPending; },
    get activeProcesses() { return Array.from(_processes.values()); },

    async init() {
      // Clear any previous listeners
      _unlisteners.forEach(un => {
        try { un(); } catch (e) {}
      });
      _unlisteners = [];

      // A: Process Spawned
      _unlisteners.push(await listenIPC('process_spawned', (event) => {
        const { uuid, jobId, commandId, cmd_str, cwd, title } = event.payload;
        console.log(`[PROCESS] Spawned: ${uuid} for Job: ${jobId}, Cmd: ${commandId}, Program: ${cmd_str}`);
        _activeUuid = uuid;
        _activeJobId = jobId;
        _isKillPending = false;
        _processes.set(uuid, {
          uuid,
          jobId,
          commandId,
          cmd: cmd_str,
          cwd,
          title: title || safeResolveTerminalName(cmd_str),
          pid: null,
          status: 'STARTING',
          output: "",
          startedAt: Date.now(),
          lastUpdate: Date.now()
        });

        // Reset terminal output buffer for this job
        if (!_resolvers.has(uuid)) {
          _resolvers.set(uuid, { resolve: null, reject: null, output: "" });
        } else {
          _resolvers.get(uuid).output = "";
        }

        // Update terminal title if we have an active job
        if (typeof window !== 'undefined' && window.currentJob && window.currentJob.titleEl) {
          const terminalName = safeResolveTerminalName(cmd_str);
          window.currentJob.titleEl.textContent = terminalName;
          window.currentJob.terminalName = terminalName;
        }

        // Dynamic Telemetry: Update Console Drawer Title and add separator for new task
        if (typeof document !== 'undefined') {
          const titleEl = document.getElementById('console-drawer-title');
          if (titleEl) {
            titleEl.textContent = `Console: ${title || cmd_str}`;
          }
          const logContainer = document.getElementById('drawer-terminal-log');
          if (logContainer) {
            const separator = document.createElement('div');
            separator.className = 'terminal-task-separator';
            separator.innerHTML = `<span class="separator-line"></span><span class="separator-label">▸ ${title || cmd_str}</span><span class="separator-line"></span>`;
            logContainer.appendChild(separator);
          }
        }

        // Append spawned HUD step
        if (typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
          window.appendHUDStep(jobId, `Spawning process: ${cmd_str}`, 'info');
        }
      }));

      // B: Process Running (THE TRUTH SIGNAL)
      _unlisteners.push(await listenIPC('process_running', (event) => {
        const { uuid, pid } = event.payload;
        const record = _processes.get(uuid);
        if (record) {
          record.pid = pid;
          record.status = 'RUNNING';
          record.lastUpdate = Date.now();
        }
        if (uuid !== _activeUuid) return;

        console.log(`[PROCESS] Running: ${uuid} (PID: ${pid})`);

        // Dynamic Telemetry: Update PID widget
        if (typeof document !== 'undefined') {
          const pidEl = document.getElementById('drawer-pid');
          if (pidEl) {
            pidEl.textContent = pid;
          }

          // Auto-expand Console Drawer if not muted
          const isMuted = typeof window !== 'undefined' && window.isConsoleMuted;
          if (!isMuted) {
            const drawer = document.getElementById('right-console-drawer');
            if (drawer) {
              drawer.classList.add('open');
            }
          }
        }

        // Append running HUD step
        if (record && record.jobId && typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
          window.appendHUDStep(record.jobId, `Process running (PID: ${pid})`, 'success');
        }

        try {
          const appState = typeof window !== 'undefined' ? window.AppState : null;
          const uiState = typeof window !== 'undefined' ? window.UI_STATE : null;
          if (appState && uiState) {
            appState.transition(uiState.EXECUTING, { processUuid: uuid, pid });
          }
        } catch (e) {
          console.error('[PROCESS] Transition to EXECUTING failed:', e.message);
        }
      }));

      // C: Process Output
      _unlisteners.push(await listenIPC('process_output', (event) => {
        const { uuid, text, stream, job_id, command_id } = event.payload;
        const record = _processes.get(uuid);
        if (record) {
          record.output = `${record.output || ""}${text}\n`.slice(-65536);
          record.lastUpdate = Date.now();
          record.status = record.status === 'STARTING' ? 'RUNNING' : record.status;
        }

        // Accumulate output for feedback loop
        if (_resolvers.has(uuid)) {
          const entry = _resolvers.get(uuid);
          if (entry.output !== undefined) {
            entry.output += text + "\n";
          }
        }

        if (uuid !== _activeUuid) return;

        // Append to console side-canvas drawer
        if (typeof window !== 'undefined' && typeof window.appendTerminalOutput === 'function') {
          window.appendTerminalOutput(text, stream === 2 ? 'stderr' : 'stdout');
        }
      }));

      _unlisteners.push(await listenIPC('process_paused', (event) => {
        const { uuid } = event.payload;
        const record = _processes.get(uuid);
        if (record) {
          record.status = 'PAUSED';
          record.lastUpdate = Date.now();
        }
        if (uuid === _activeUuid) {
          if (typeof window !== 'undefined' && typeof window.appendTerminalOutput === 'function') {
            window.appendTerminalOutput('\n[Process paused]\n', 'stdout');
          }
          if (record && record.jobId && typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
            window.appendHUDStep(record.jobId, `Process paused`, 'info');
          }
        }
      }));

      _unlisteners.push(await listenIPC('process_resumed', (event) => {
        const { uuid } = event.payload;
        const record = _processes.get(uuid);
        if (record) {
          record.status = 'RUNNING';
          record.lastUpdate = Date.now();
        }
        if (uuid === _activeUuid) {
          if (typeof window !== 'undefined' && typeof window.appendTerminalOutput === 'function') {
            window.appendTerminalOutput('\n[Process resumed]\n', 'stdout');
          }
          if (record && record.jobId && typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
            window.appendHUDStep(record.jobId, `Process resumed`, 'success');
          }
        }
      }));

      _unlisteners.push(await listenIPC('process_control_error', (event) => {
        const { uuid, operation, error } = event.payload;
        console.error(`[PROCESS] ${operation} failed for ${uuid}: ${error}`);
        if (uuid === _activeUuid) {
          if (typeof window !== 'undefined' && typeof window.appendTerminalOutput === 'function') {
            window.appendTerminalOutput(`\n[Process ${operation} failed: ${error}]\n`, 'stderr');
          }
          const record = _processes.get(uuid);
          if (record && record.jobId && typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
            window.appendHUDStep(record.jobId, `Control error during ${operation}: ${error}`, 'error');
          }
        }
      }));

      // D: Process Exit (THE FINALITY SIGNAL)
      _unlisteners.push(await listenIPC('process_exit', (event) => {
        const { uuid, exit_code, reason, integrity, job_id, command_id } = event.payload;
        const record = _processes.get(uuid);
        if (record) {
          record.status = 'EXITED';
          record.exitCode = exit_code;
          record.reason = reason;
          record.integrity = integrity;
          record.lastUpdate = Date.now();
        }

        console.log(`[PROCESS] Exit: ${uuid} (Code: ${exit_code}, Reason: ${reason}, Integrity: ${integrity})`);

        // Dynamic Telemetry: Update PID widget on exit
        if (typeof document !== 'undefined') {
          const pidEl = document.getElementById('drawer-pid');
          if (pidEl) {
            pidEl.textContent = '--';
          }
        }

        // Append exited HUD step
        if (record && record.jobId && typeof window !== 'undefined' && typeof window.appendHUDStep === 'function') {
          const stepMsg = `Process exited with code ${exit_code} (${reason || 'OK'})`;
          window.appendHUDStep(record.jobId, stepMsg, exit_code === 0 ? 'success' : 'error');
        }

        if (uuid === _activeUuid) {
          const appState = typeof window !== 'undefined' ? window.AppState : null;
          const uiState = typeof window !== 'undefined' ? window.UI_STATE : null;
          if (appState && uiState) {
            const nextState = exit_code === 0 ? uiState.SUCCESS : uiState.EXECUTION_FAILED;
            try {
              appState.transition(nextState, { exitCode: exit_code, reason });
            } catch (err) {
              appState.forceState(nextState, { exitCode: exit_code, reason });
            }
            setTimeout(() => {
              if (appState.state === nextState) {
                appState.transition(uiState.IDLE);
              }
            }, 2000);
          }
          if (typeof window !== 'undefined' && typeof window.finalizeTerminalJob === 'function') {
            window.finalizeTerminalJob(exit_code === 0 ? 0 : (exit_code || 1), {
              reason,
              integrity,
              interrupted: reason === 'USER_CANCEL'
            });
          }
        }

        // Resolve the wait promise
        if (_resolvers.has(uuid)) {
          const entry = _resolvers.get(uuid);
          if (entry.resolve) {
            entry.resolve({ exitCode: exit_code, reason, integrity, output: entry.output });
          }
          _resolvers.delete(uuid);
        }

        if (uuid === _activeUuid) {
          _activeUuid = null;
          _activeJobId = null;
        }
        _isKillPending = false;
      }));

      // E: Process Orphaned
      _unlisteners.push(await listenIPC('process_orphaned', (event) => {
        const { uuid, reason } = event.payload;
        if (uuid !== _activeUuid) return;

        console.error(`[PROCESS] Orphaned: ${uuid} (Reason: ${reason})`);
        if (_resolvers.has(uuid)) {
          _resolvers.get(uuid).reject(new Error(`ORPHANED: ${reason}`));
          _resolvers.delete(uuid);
        }
        _activeUuid = null;
      }));

      // F: Resource Updates (Phase 4)
      _unlisteners.push(await listenIPC('resource_update', (event) => {
        const { uuid, cpu_percent, memory_bytes } = event.payload;
        if (uuid !== _activeUuid) return;

        // Update side-canvas drawer telemetry widgets dynamically
        if (typeof window !== 'undefined' && typeof window.updateDrawerTelemetry === 'function') {
          window.updateDrawerTelemetry(cpu_percent, memory_bytes);
        }

        // Update HUD (only if defined)
        if (typeof window !== 'undefined' && typeof window.ResourceHUD !== 'undefined') {
          window.ResourceHUD.update(cpu_percent, memory_bytes);
        }
      }));
    }, // End init

    async requestKill(uuid = _activeUuid) {
      if (!uuid || _isKillPending) return;
      _isKillPending = true;

      try {
        await invokeIPC('kill_process', { uuid });
      } catch (e) {
        console.error('[PROCESS] Kill request failed:', e);
        _isKillPending = false;
      }
    },

    async requestPause(uuid = _activeUuid) {
      if (!uuid) return;
      await invokeIPC('pause_process', { uuid });
      const record = _processes.get(uuid);
      if (record) {
        record.status = 'PAUSED';
        record.lastUpdate = Date.now();
      }
    },

    async requestResume(uuid = _activeUuid) {
      if (!uuid) return;
      await invokeIPC('resume_process', { uuid });
      const record = _processes.get(uuid);
      if (record) {
        record.status = 'RUNNING';
        record.lastUpdate = Date.now();
      }
      return this.resume(uuid);
    },

    async sendInput(uuid = _activeUuid, text, options = {}) {
      if (!uuid) throw new Error('No managed process UUID selected');
      const payload = options.pressEnter === false ? String(text) : `${String(text)}\n`;
      await invokeIPC('write_process_stdin', { uuid, text: payload });
      const record = _processes.get(uuid);
      if (record) {
        record.lastInput = String(text);
        record.lastUpdate = Date.now();
      }
    },

    async createShell(options = {}) {
      const shell = options.shell || 'powershell';
      const args = options.args || ['-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass'];
      const randomId = typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : ('shell-' + Date.now());
      const uuid = await invokeIPC('spawn_process', {
        jobId: options.jobId || randomId,
        commandId: options.commandId || randomId,
        cmdStr: shell,
        args,
        agency: options.agency || 'USER_DIRECTED',
        cwd: options.cwd || null
      });
      return uuid;
    },

    resume(uuid) {
      if (!_processes.has(uuid)) {
        throw new Error(`Unknown process UUID: ${uuid}`);
      }
      _activeUuid = uuid;
      const record = _processes.get(uuid);
      _activeJobId = record.jobId || null;
      if (typeof window !== 'undefined' && typeof window.appendTerminalOutput === 'function') {
        window.appendTerminalOutput(`\n[Resumed ${record.title || uuid}]\n${record.output || ''}`, 'stdout');
      }
      return { ...record };
    },

    async refreshManagedProcesses() {
      try {
        const backendProcesses = await invokeIPC('list_managed_processes', {});
        for (const proc of backendProcesses || []) {
          const uuid = proc.uuid;
          const existing = _processes.get(uuid) || {};
          _processes.set(uuid, {
            ...existing,
            uuid,
            jobId: proc.job_id,
            commandId: proc.command_id,
            cmd: proc.cmd_str,
            cwd: proc.cwd,
            title: proc.title,
            pid: proc.pid,
            status: proc.status,
            output: proc.output_tail || existing.output || "",
            lastUpdate: Date.now()
          });
        }
        return Array.from(_processes.values());
      } catch (e) {
        console.warn('[PROCESS] Managed process refresh failed:', e);
        return Array.from(_processes.values());
      }
    },

    /**
     * Executes a sequence of commands as a single atomic job
     * @param {string} instruction - The natural language instruction
     * @param {Array} commands - Array of { name, arguments }
     */
    async executeJob(instruction, commands) {
      if (commands.length === 0) return;

      const primaryAgency = commands[0].agency || 'AI_GENERATED';
      const randomJobId = typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : ('job-' + Date.now());
      const jobId = randomJobId;

      let combinedFeedback = "";

      try {
        for (let i = 0; i < commands.length; i++) {
          if (_isKillPending || (typeof window !== 'undefined' && window.AppState?.state === window.UI_STATE?.PENDING_STOP)) {
            console.log('[PROCESS] executeJob aborted: cancellation requested by user');
            return;
          }
          const cmd = commands[i];
          const commandId = typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : ('cmd-' + Date.now());
          const agency = cmd.agency || primaryAgency;

          const result = await this.executeCommand(jobId, commandId, cmd, agency);

          const failed = result.exitCode !== 0 || result.success === false || result.reason === 'failure' || result.reason === 'ROUTER_FAILURE';
          const status = failed ? 'failed' : 'completed';
          combinedFeedback += `Command: ${cmd.name}\nResult status: ${status}\nExit code: ${result.exitCode}\n`;
          if (result.output) {
            combinedFeedback += `Terminal Output:\n---\n${result.output}\n---\n`;
          }
          if (result.result) {
            combinedFeedback += `Output payload: ${JSON.stringify(result.result)}\n`;
          }
          if (result.error) {
            combinedFeedback += `Error payload: ${result.error}\n`;
          }
          combinedFeedback += "\n";

          if (failed || result.reason === 'USER_CANCEL' || result.integrity === 'COMPROMISED') {
            console.warn(`[PROCESS] Job aborted at command ${i} due to ${result.reason || 'failure'}`);

            if (typeof window !== 'undefined' && typeof window.submitHiddenFeedback === 'function') {
              await window.submitHiddenFeedback(combinedFeedback);
            }
            return;
          }
        }

        if (typeof window !== 'undefined' && typeof window.submitHiddenFeedback === 'function') {
          await window.submitHiddenFeedback(combinedFeedback);
        }

      } catch (e) {
        console.error('[PROCESS] Job Execution Error:', e);

        combinedFeedback += `\nFatal Process Execution Error: ${e.message}\n`;
        if (typeof window !== 'undefined' && typeof window.submitHiddenFeedback === 'function') {
          await window.submitHiddenFeedback(combinedFeedback);
        }
      }
    },

    async executeCommand(job_id, command_id, cmd, agency = 'AI_GENERATED') {
      let cmdStr = '';
      let args = [];

      // A: Supervised Shell Commands
      if (cmd.name === 'terminal_command' || cmd.name === 'run') {
        cmdStr = cmd.arguments.command || cmd.arguments.cmd;
        args = cmd.arguments.args || [];
        const runInBackground = Boolean(cmd.arguments.background || cmd.arguments.detach || cmd.arguments.detached);

        const uuid = await invokeIPC('spawn_process', {
          jobId: job_id,
          commandId: command_id,
          cmdStr,
          args,
          agency,
          cwd: null
        });

        if (runInBackground) {
          if (_activeUuid === uuid) {
            _activeUuid = null;
            _activeJobId = null;
          }
          return { exitCode: 0, reason: 'DETACHED', integrity: 'OK', processUuid: uuid, background: true };
        }

        return new Promise((resolve, reject) => {
          const existing = _resolvers.get(uuid) || {};
          _resolvers.set(uuid, { ...existing, resolve, reject, output: existing.output || "" });
        });
      }

      // B: Intent-Based Downloads
      if (cmd.name === 'download') {
        const { url, filename } = cmd.arguments || {};
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        const result = await secureInvoke('download', { url, filename, ...cmd.arguments });

        if (result && result.success && result.data && result.data.status === 'completed') {
          return { exitCode: 0, reason: 'completed', integrity: 'OK' };
        }

        if (result && result.success && result.data && result.data.process_uuid) {
          const uuid = result.data.process_uuid;
          return new Promise((resolve, reject) => {
            _resolvers.set(uuid, { resolve, reject });
          });
        }
        return (result && result.success) ? { exitCode: 0 } : { exitCode: 1, error: result?.error, reason: 'failure', success: false };
      }

      // B2: Media Downloads (YouTube, SoundCloud, etc.)
      if (cmd.name === 'download_media') {
        const { url, content_type, contentType, quality } = cmd.arguments || {};
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        try {
          const result = await secureInvoke('download_media', {
            url,
            contentType: content_type || contentType || 'video',
            quality: quality || 'best'
          });

          if (result && result.success) {
            return { exitCode: 0, reason: 'completed', integrity: 'OK' };
          }
          return { exitCode: 1, error: result?.error || 'Download failed', reason: 'failure', success: false };
        } catch (e) {
          console.error('[PROCESS] download_media error:', e);
          return { exitCode: 1, error: e.message || 'Download failed', reason: 'failure', success: false };
        }
      }

      // B3: Package Manager Install (winget)
      if (cmd.name === 'install' || cmd.name === 'install_package') {
        const packageName = cmd.arguments?.package || cmd.arguments?.name || cmd.arguments?.app;
        if (!packageName) {
          return { exitCode: 1, error: 'No package name specified', reason: 'failure', success: false };
        }
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        try {
          const result = await secureInvoke('install_package', { package: packageName });
          if (result && result.success) {
            return { exitCode: 0, reason: 'completed', integrity: 'OK' };
          }
          return { exitCode: 1, error: result?.error || 'Installation failed', reason: 'failure', success: false };
        } catch (e) {
          console.error('[PROCESS] install_package error:', e);
          return { exitCode: 1, error: e.message || 'Installation failed', reason: 'failure', success: false };
        }
      }

      // B4: Package Manager Update (winget)
      if (cmd.name === 'update' || cmd.name === 'update_package') {
        const packageName = cmd.arguments?.package || cmd.arguments?.name || cmd.arguments?.app;
        if (!packageName) {
          return { exitCode: 1, error: 'No package name specified', reason: 'failure', success: false };
        }
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        try {
          const result = await secureInvoke('update_package', { package: packageName });
          if (result && result.success) {
            return { exitCode: 0, reason: 'completed', integrity: 'OK' };
          }
          return { exitCode: 1, error: result?.error || 'Update failed', reason: 'failure', success: false };
        } catch (e) {
          console.error('[PROCESS] update_package error:', e);
          return { exitCode: 1, error: e.message || 'Update failed', reason: 'failure', success: false };
        }
      }

      // B5: Package Manager Uninstall (winget)
      if (cmd.name === 'uninstall' || cmd.name === 'uninstall_package') {
        const packageName = cmd.arguments?.package || cmd.arguments?.name || cmd.arguments?.app;
        if (!packageName) {
          return { exitCode: 1, error: 'No package name specified', reason: 'failure', success: false };
        }
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        try {
          const result = await secureInvoke('uninstall_package', { package: packageName });
          if (result && result.success) {
            return { exitCode: 0, reason: 'completed', integrity: 'OK' };
          }
          return { exitCode: 1, error: result?.error || 'Uninstall failed', reason: 'failure', success: false };
        } catch (e) {
          console.error('[PROCESS] uninstall_package error:', e);
          return { exitCode: 1, error: e.message || 'Uninstall failed', reason: 'failure', success: false };
        }
      }

      // B6: Update Media Engine (yt-dlp)
      if (cmd.name === 'update_media_engine' || cmd.name === 'update_ytdlp') {
        const secureInvoke = (typeof window !== 'undefined' && (window.Security?.secureInvokeV2 || window.Security?.secureInvoke)) || invokeIPC;
        try {
          const result = await secureInvoke('update_media_engine', {});
          if (result && result.success) {
            return { exitCode: 0, reason: 'completed', integrity: 'OK' };
          }
          return { exitCode: 1, error: result?.error || 'Update failed', reason: 'failure', success: false };
        } catch (e) {
          console.error('[PROCESS] update_media_engine error:', e);
          return { exitCode: 1, error: e.message || 'Update failed', reason: 'failure', success: false };
        }
      }

      // Unified Command Router (Target Dictionary)
      try {
        const target = cmd.target || cmd.name || cmd.command;
        const cmdArgs = cmd.args || cmd.arguments || {};

        console.log(`[ROUTER] Dispatching: ${target}`, cmdArgs);

        const result = await invokeIPC('execute_target', { target, args: cmdArgs });
        return { exitCode: 0, reason: 'ROUTER_SUCCESS', integrity: 'OK', result };

      } catch (err) {
        console.error(`[ROUTER] Dispatch failed:`, err);
        const errorMsg = typeof err === 'string' ? err : (err?.message || JSON.stringify(err));
        return { exitCode: 1, reason: 'ROUTER_FAILURE', integrity: 'OK', error: errorMsg };
      }
    },

    async wrapInvoke(target, args) {
      return this.executeCommand('legacy-job', 'legacy-cmd', { target, args });
    }
  };
})();

// Expose globally
if (typeof window !== 'undefined') {
  window.ProcessManager = ProcessManager;
}
