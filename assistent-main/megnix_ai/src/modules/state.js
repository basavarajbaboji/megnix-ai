/**
 * Central UI State Machine & Reactive Store
 * 
 * Provides an authoritative finite state machine (UI_STATE: IDLE, READY, THINKING,
 * COMMAND_PENDING, EXECUTING, PENDING_STOP, SUCCESS, EXECUTION_FAILED) and reactive
 * effect pub/sub architecture for safe transitions.
 */

export const UI_STATE = Object.freeze({
  IDLE: 'IDLE',                     // No activity, scaffold visible
  READY: 'READY',                   // User has input, ready to send
  THINKING: 'THINKING',             // AI is generating response
  COMMAND_PENDING: 'COMMAND_PENDING', // System command awaiting approval
  EXECUTING: 'EXECUTING',           // Command is running
  PENDING_STOP: 'PENDING_STOP',     // User requested stop, waiting for backend ack
  SUCCESS: 'SUCCESS',               // Command completed successfully
  EXECUTION_FAILED: 'EXECUTION_FAILED' // Command failed
});

export const UI_MODE = Object.freeze({
  CHAT: 'CHAT',           // Standard chat mode
});

export const MODE_CONTRACTS = Object.freeze({
  [UI_MODE.CHAT]: { allowSystemExecution: true }
});

export const ALLOWED_TRANSITIONS = {
  [UI_STATE.IDLE]: [UI_STATE.READY, UI_STATE.THINKING],
  [UI_STATE.READY]: [UI_STATE.IDLE, UI_STATE.THINKING],
  [UI_STATE.THINKING]: [UI_STATE.IDLE, UI_STATE.COMMAND_PENDING, UI_STATE.SUCCESS, UI_STATE.EXECUTION_FAILED, UI_STATE.READY, UI_STATE.PENDING_STOP, UI_STATE.THINKING],
  [UI_STATE.COMMAND_PENDING]: [UI_STATE.IDLE, UI_STATE.EXECUTING, UI_STATE.EXECUTION_FAILED, UI_STATE.READY, UI_STATE.PENDING_STOP, UI_STATE.THINKING],
  [UI_STATE.EXECUTING]: [UI_STATE.SUCCESS, UI_STATE.EXECUTION_FAILED, UI_STATE.IDLE, UI_STATE.PENDING_STOP, UI_STATE.EXECUTING],
  [UI_STATE.PENDING_STOP]: [UI_STATE.IDLE, UI_STATE.EXECUTION_FAILED, UI_STATE.SUCCESS],
  // Terminal states - Can reset to IDLE or chain into THINKING for multi-agent loops
  [UI_STATE.SUCCESS]: [UI_STATE.IDLE, UI_STATE.THINKING],
  [UI_STATE.EXECUTION_FAILED]: [UI_STATE.IDLE, UI_STATE.THINKING]
};

export const AppState = (() => {
  let _state = UI_STATE.IDLE;
  let _mode = UI_MODE.CHAT;
  let _observers = [];
  let _currentJobId = null;
  let _pendingJob = null; // Stores { instruction, commands } for execution

  return {
    get state() { return _state; },
    get mode() { return _mode; },
    get currentJobId() { return _currentJobId; },
    get isExecuting() { return _state === UI_STATE.EXECUTING; },

    subscribe(callback) {
      if (_observers.includes(callback)) {
        console.warn('[AppState] Duplicate observer ignored');
        return () => { _observers = _observers.filter(cb => cb !== callback); };
      }
      _observers.push(callback);
      return () => { _observers = _observers.filter(cb => cb !== callback); };
    },

    async transition(newState, context = {}) {
      const prevState = _state;
      const allowed = ALLOWED_TRANSITIONS[prevState] || [];

      if (!allowed.includes(newState)) {
        throw new Error(`[AppState] Illegal transition: ${prevState} → ${newState}`);
      }

      _state = newState;
      if (context.jobId) _currentJobId = context.jobId;

      await this._notify(prevState, newState, context);
      return true;
    },

    async forceState(newState, context = {}) {
      const prevState = _state;
      if (prevState !== newState || context.boot || context.reset) {
        console.warn(`[AppState] FORCE transition: ${prevState} → ${newState}`);
      }
      _state = newState;
      await this._notify(prevState, newState, context);
    },

    async setMode(newMode) {
      if (!UI_MODE[newMode]) throw new Error(`Invalid mode: ${newMode}`);
      const prevMode = _mode;
      _mode = newMode;
      await this._notify(_state, _state, { modeChange: true, prevMode, newMode });
    },

    async _notify(prevState, newState, context) {
      console.log(`[AppState] ${_state} ${context.modeChange ? `(Mode: ${_mode})` : ''}`);

      // Visual Mode Enforcement
      if (typeof document !== 'undefined' && document.body) {
        if (newState === UI_STATE.THINKING) {
          document.body.classList.add('mode-reasoning');
          document.body.classList.remove('mode-execution');
        } else if (newState === UI_STATE.EXECUTING || newState === UI_STATE.COMMAND_PENDING || newState === UI_STATE.PENDING_STOP) {
          document.body.classList.remove('mode-reasoning');
        } else if (newState === UI_STATE.IDLE || newState === UI_STATE.READY || newState === UI_STATE.SUCCESS || newState === UI_STATE.EXECUTION_FAILED) {
          document.body.classList.remove('mode-reasoning');
        }
      }

      // Await all async observers (effect dispatchers)
      await Promise.all(_observers.map(async (cb) => {
        try {
          await cb({ prevState, newState, state: _state, mode: _mode, ...context });
        } catch (e) {
          console.error('[AppState] Observer error:', e);
        }
      }));
    },

    // Operational Authority Assertions
    assertExecutionAllowed() {
      const contract = MODE_CONTRACTS[_mode];
      if (!contract || !contract.allowSystemExecution) {
        throw new Error(`[AppState] System execution disabled in mode: ${_mode}`);
      }
    },

    reset() {
      this.forceState(UI_STATE.IDLE, { reset: true });
      _currentJobId = null;
      _pendingJob = null;
    },

    setPendingJob(instruction, commands) {
      _pendingJob = { instruction, commands };
    },

    get pendingJob() { return _pendingJob; },

    clearPendingJob() {
      _pendingJob = null;
    },

    canStartJob() {
      return _state !== UI_STATE.EXECUTING && _state !== UI_STATE.PENDING_STOP;
    },

    requestJobStart() {
      if (!this.canStartJob()) {
        throw new Error('Job rejected: execution already in progress or stop pending');
      }
      this.assertExecutionAllowed();
      this.transition(UI_STATE.EXECUTING);
    },

    /**
     * Reset from terminal states before starting a new execution.
     * MUST be called before any new job when in SUCCESS or EXECUTION_FAILED.
     */
    async resetForNewExecution() {
      const terminalStates = [UI_STATE.SUCCESS, UI_STATE.EXECUTION_FAILED];
      if (terminalStates.includes(_state)) {
        console.warn(`[AppState] Resetting from terminal state ${_state} to IDLE before new execution`);
        _pendingJob = null;
        _currentJobId = null;
        await this.transition(UI_STATE.IDLE);
      }
    }
  };
})();

// Global exposure
if (typeof window !== 'undefined') {
  window.AppState = AppState;
  window.UI_STATE = UI_STATE;
  window.UI_MODE = UI_MODE;
}
