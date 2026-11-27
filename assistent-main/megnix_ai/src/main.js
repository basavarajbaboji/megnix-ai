import {
  initLiveConsole,
  LIVE_STATE,
  isLiveMode,
  liveCurrentResponse,
  startLiveMode,
  stopLiveMode,
  startLiveWorkflowStep,
  finishLiveWorkflowStep,
  handleToolStartForWorkflow,
  handleToolFinishForWorkflow,
  appendLiveConsoleOutput,
  updateAgentActivity,
  interruptLiveForDuplex
} from './modules/live_console.js';
import {
  initMentions,
  handleTerminalMentionInput,
  selectedTerminalTargets,
  selectedEmailTargets,
  selectedAccountTargets,
  selectedContactTargets,
  clearSelectedMentionTargets
} from './modules/mentions.js';
import {
  initAudioStt,
  isListening,
  toggleStandardVoiceInput,
  startStandardVoiceInput,
  stopStandardVoiceInput
} from './modules/audio_stt.js';
import {
  initAudioTts,
  speak,
  stopActiveTtsPlayback,
  speakWithActiveTtsEngine,
  speakWithBrowserTts,
  bindMessageTtsButton,
  getSpeakableMessageText,
  stripHiddenSystemContext,
  normalizeTtsText,
  detectLanguage,
  setTtsButtonState,
  resetCurrentSpeakingButton,
  loadVoices
} from './modules/audio_tts.js';
import { initSidebarNavigation } from './modules/sidebar_nav.js';
import {
  initModelRegistry,
  loadModels,
  pingCurrentProvider,
  getCurrentProviderFromModel,
  formatChatModelLabel,
  populateModelSelectOptions,
  NetworkMonitor,
  modelProviderMap,
  modelIdMap,
  getCurrentModel,
  setCurrentModel,
  getActiveModelSelection,
  resolveSelectedModelId,
  makeModelSelectionKey
} from './modules/model_registry.js';
import {
  initPermissionsAndLicensing,
  loadPermissionSettings,
  loadSettingsLicenseStatus,
  initSettingsLicensing
} from './modules/permissions.js';
import {
  initPersonalContextAndMemory,
  loadPersonalContext,
  savePersonalContext,
  loadSystemNotes,
  deleteSystemNote,
  extractMemoryUpdates,
  processMemoryUpdates,
  loadPersonalizationSettings,
  savePersonalizationSettings
} from './modules/memory_manager.js';
import {
  loadVoiceSettings,
  updateActiveSttEngine,
  currentTTSEngine,
  ttsSettingsLoaded,
  setCurrentTTSEngine,
  setTTSSettingsLoaded,
  formatSttEngineLabel,
  formatTtsEngineLabel,
  formatCloudVoiceName,
  showVoiceStatus,
  updateVoiceGroupVisibility
} from './modules/settings_voice.js';
import { initLazyLoader, ensureMermaid, ensureHighlightJs, ensureChartJs, ensureKatex, ensureCanvasController, ensureNeuralParticles, ensurePersonaView } from './modules/lazy_loader.js';
import { initLocationDetection, getLocationContext, getDateTimeContext, getFullContext } from './modules/device_context.js';
import { initImageGenHandlers, checkImagegenStatus, updateImagegenStatus } from './modules/image_gen.js';
import { initDiagnostics, loadSystemHealth, loadHealingLogs, loadGraphDiagnostics } from './modules/diagnostics.js';
import { initMeshSync, loadOrganizationDetails, loadPairedMeshNodes, startPairingSession } from './modules/mesh_sync.js';
import { initFloatingBarIntegration } from './modules/floating_bar.js';
import { initTasksAndReminders } from './modules/tasks_scheduler.js';
import {
  initWebSearch,
  isWebSearchEnabled,
  getSearchMode,
  toggleWebSearch,
  setSearchMode,
  updateWebSearchUI,
  initWebSearchToggle,
  performWebSearch
} from './modules/web_search.js';
import {
  initFileAttachments,
  attachedFiles,
  activeIngests,
  getAttachedFiles,
  clearAttachedFiles,
  showRequestUploadProgress,
  hideRequestUploadProgress,
  updateDeferredUploadProgress,
  ingestAttachment,
  addAttachmentPreview,
  handleFilePaths,
  handleFiles,
  generateFileTree,
  readFileAsText,
  readFileAsBase64
} from './modules/file_attachments.js';
import {
  initProviderKeys,
  providerIcons,
  providerNames,
  hasModelCapability,
  isChatModel,
  isSpeechModel,
  populateManualModelDropdown,
  checkOllamaStatus,
  renderConnectedProviders
} from './modules/provider_keys.js';
import {
  initSkillsUI,
  refreshSkillsList,
  injectSkillsDropdownStyles,
  showSkillsDropdown,
  renderSkillsDropdown,
  hideSkillsDropdown,
  selectSkill,
  setupSkillsAutocomplete,
  runScraperBenchmark
} from './modules/skills_ui.js';
import {
  initWelcomeDashboard,
  updateWelcomeScreenStatus,
  triggerDashboardAction,
  logRecentActivity,
  renderRecentActivity
} from './modules/welcome_dashboard.js';
import {
  initChatStream,
  sendMessage,
  stopResponse,
  stopAllAIActivity,
  extractCompleteBlocks,
  appendTerminalOutput,
  updateDrawerTelemetry,
  appendHUDStep,
  handleRuntimeEvent,
  ensureMainChatAssistantMessage
} from './modules/chat_stream.js';
import { ProcessManager } from './modules/process_manager.js';
import {
  setCurrentAssistantMessage,
  setRawAssistantResponse,
  setLastRenderedLength,
  setAutoScrollEnabled,
  setIsProgrammaticScroll,
  setLastProgrammaticScrollTop,
  setUserScrollCooldown,
  clearUserScrollCooldown,
  scrollToBottom,
  updateScrollBottomButtonVisibility,
  displayMessages,
  appendMessage,
  appendMessageWithAttachments,
  createImageGallery,
  formatFileSize,
  getFileIcon,
  renderUserMessageActions,
  renderAssistantMessageActions,
  exportToCSV,
  getMainContentWrapper,
  insertBeforeStatusArea,
  createMainTextSegment,
  flushCurrentMainTextSegment,
  getActiveThinkingSegment,
  getOrCreateThinkingSegment,
  createThinkingSegment,
  setThinkingSegmentText,
  getMainThinkingIndicator,
  finishMainThinkingStatus,
  updateMainThinkingStatus,
  contentWrapperHasThinkingSegment,
} from './modules/chat_renderer.js';
import {
  UI_STATE,
  UI_MODE,
  MODE_CONTRACTS,
  ALLOWED_TRANSITIONS,
  AppState
} from './modules/state.js';
import {
  formatToolResultOutput,
  renderToolsGroupBlock,
  mapBlocksToIndustrialSections,
  showConfirmationCard,
  approveCommands,
  rejectCommands,
  getGeneratedDocumentMeta,
  appendGeneratedDocumentCard,
  ICONS,
  FILE_ICONS,
  pendingCommands
} from './modules/tools_ui.js';
import {
  currentSessionId,
  getCurrentSessionId,
  pendingNewSession,
  isConfirmingDelete,
  sessionStreamStates,
  loadSessions,
  switchSession,
  deleteSession,
  createNewChat,
  showHomeShell,
  markSessionItemStreaming,
  setCurrentSessionId,
  setPendingNewSession
} from './modules/chat_sessions.js';
import {
  escapeHtml,
  safeHTML,
  mdRenderer,
  buildThinkingSummaryHtml,
  updateThinkingSummaryText,
  formatThinkingBody,
  formatThoughts,
  parseStreamThoughts,
  renderThinkingAndResponse,
  applyThoughtStyling,
  renderMarkdown,
  copyTerminalCode,
  renderPendingMermaidDiagrams,
  highlightCodeBlocks
} from './modules/markdown_renderer.js';
if (typeof window !== 'undefined') {
  window.escapeHtml = escapeHtml;
}
// Programmatic style injection for character thoughts and action controls
(() => {
  const style = document.createElement('style');
  style.textContent = `
    .character-thought {
      color: #888888 !important; /* Light dark ash color */
      font-style: italic !important;
      opacity: 0.8 !important;
    }
    .message-actions-panel {
      display: flex;
      gap: 8px;
      margin-top: 8px;
      align-items: center;
      flex-wrap: wrap;
      animation: fadeIn 0.3s ease;
    }
    .action-icon-btn {
      background: rgba(255, 255, 255, 0.08);
      border: 1px solid rgba(255, 255, 255, 0.12);
      border-radius: 6px;
      color: #e0e0e0;
      padding: 6px 12px;
      font-size: 12px;
      cursor: pointer;
      display: flex;
      align-items: center;
      transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1);
      font-family: 'Outfit', 'Inter', sans-serif;
    }
    .action-icon-btn .btn-text {
      max-width: 0;
      opacity: 0;
      overflow: hidden;
      white-space: nowrap;
      transition: max-width 0.25s cubic-bezier(0.4, 0, 0.2, 1), opacity 0.2s ease, margin-left 0.2s ease;
      display: inline-block;
      vertical-align: middle;
      margin-left: 0;
    }
    .action-icon-btn:hover .btn-text {
      max-width: 80px;
      opacity: 1;
      margin-left: 6px;
    }
    .action-icon-btn:hover {
      background: rgba(255, 255, 255, 0.16);
      border-color: rgba(255, 255, 255, 0.24);
      transform: translateY(-1px);
      box-shadow: 0 2px 8px rgba(0, 0, 0, 0.2);
    }
    .action-icon-btn:active {
      transform: translateY(0);
    }
    .continue-generation-btn {
      background: linear-gradient(135deg, #2b5c8f 0%, #1e3d59 100%);
      border-color: rgba(43, 92, 143, 0.4);
    }
    .continue-generation-btn:hover {
      background: linear-gradient(135deg, #376fa8 0%, #2b5c8f 100%);
    }
    .export-dropdown-menu {
      box-shadow: 0 4px 16px rgba(0, 0, 0, 0.3);
      backdrop-filter: blur(10px);
    }
    .export-dropdown-item {
      font-family: 'Outfit', 'Inter', sans-serif;
      transition: background 0.15s ease;
    }
    @keyframes spin {
      100% { transform: rotate(360deg); }
    }
    .spin {
      animation: spin 1s linear infinite;
    }
    .attach-option.active-mode {
      background: rgba(99, 102, 241, 0.15) !important;
      color: #818cf8 !important;
      border-left: 3px solid #6366f1 !important;
      font-weight: 600 !important;
    }
  `;
  document.head.appendChild(style);
})();

// ============== LAZY LOAD UTILITIES (Extracted to src/modules/lazy_loader.js) ==============
initLazyLoader();

const { invoke } = window.__TAURI__.core;
const { listen: originalListen } = window.__TAURI__.event;
let currentQuerySessionId = null;

// ICONS and FILE_ICONS extracted to src/modules/tools_ui.js

const customListen = async (event, handler) => {
  if (event === 'permission-request') {
    return await originalListen(event, handler);
  }

  return await originalListen(event, (tauriEvent) => {
    if (
      tauriEvent &&
      tauriEvent.payload &&
      typeof tauriEvent.payload === 'object' &&
      ('query_session_id' in tauriEvent.payload || 'session_id' in tauriEvent.payload)
    ) {
      const rawWrapper = tauriEvent.payload;
      const innerPayload = rawWrapper.payload !== undefined ? rawWrapper.payload : rawWrapper;
      const modifiedEvent = {
        ...tauriEvent,
        sessionId: rawWrapper.session_id || null,
        querySessionId: rawWrapper.query_session_id || null,
        payload: innerPayload,
        _rawWrapper: rawWrapper
      };
      return handler(modifiedEvent);
    }

    return handler(tauriEvent);
  });
};

const listen = customListen;

// Global State
// pendingNewSession is imported from src/modules/chat_sessions.js
const interruptedMainMessages = new Map();
const interruptedCharacterMessages = new Map();
// (modelProviderMap and modelIdMap are imported from ./modules/model_registry.js)
const micBtn = document.getElementById('mic-btn');
// (isListening and recognition are managed in ./modules/audio_stt.js)
// Initialize global file attachment state on window to ensure availability across all scopes
window.attachedFiles = [];
window.attachmentPreview = document.getElementById('attachment-preview');

// ============== HARDENED IPC BOUNDARY ==============
/**
 * Recursively validates that an object contains no snake_case keys.
 * This prevents silent failures in Tauri IPC argument deserialization.
 */
function assertNoSnakeCase(obj, path = '') {
  if (!obj || typeof obj !== 'object' || obj instanceof Blob || obj instanceof File) return;

  // Handle arrays
  if (Array.isArray(obj)) {
    obj.forEach((item, i) => assertNoSnakeCase(item, `${path}[${i}]`));
    return;
  }

  for (const [key, value] of Object.entries(obj)) {
    const fullPath = path ? `${path}.${key}` : key;

    if (key.includes('_')) {
      throw new Error(`[IPC VIOLATION] snake_case key detected: "${fullPath}". Tauri requires camelCase for command arguments.`);
    }

    if (typeof value === 'object' && value !== null) {
      assertNoSnakeCase(value, fullPath);
    }
  }
}

/**
 * Standard centralized wrapper for all Tauri invoke calls.
 * Enforces camelCase security contract and provides unified error handling.
 */
async function ipcInvoke(command, args = {}, retries = 2) {
  try {
    assertNoSnakeCase(args);
    const secureInvoke = window.Security?.secureInvokeV2 || window.Security?.secureInvoke;
    if (secureInvoke) {
      return await secureInvoke(command, args);
    }
    return await invoke(command, args);
  } catch (e) {
    const errText = e?.message || (typeof e === 'string' ? e : JSON.stringify(e));
    // If backend is still initializing state on ultra-fast cold boot, retry seamlessly
    if (retries > 0 && errText && (errText.includes('state()') || errText.includes('not ready') || errText.includes('before manage'))) {
      console.warn(`[IPC_RETRY] Backend initializing for ${command}, retrying in 150ms... (${retries} left)`);
      await new Promise(r => setTimeout(r, 150));
      return ipcInvoke(command, args, retries - 1);
    }
    if (e.message && e.message.includes('[IPC VIOLATION]')) {
      console.error(`[IPC_LOG] IPC Violation for ${command}:`, e.message);
    }
    // Automatically display UI toast notification for any failing IPC invocation across the app
    if (typeof showToast === 'function' && errText && !errText.includes('cancelled')) {
      showToast(errText, 'error');
    }
    throw e;
  }
}

window.ipcInvoke = ipcInvoke;

// ============== SECURITY: Production Hardening ==============
// Security module is loaded from security.js and provides:
// - window.Security.secureInvoke: HMAC-signed IPC with schema validation
// - window.Security.sanitizeHTML: XSS-safe HTML rendering
// - window.Security.sanitizeText: Escape HTML entities
// - window.Security.sanitizeURL: Block javascript: URLs

// Block DevTools keyboard shortcuts
// TEMPORARILY DISABLED FOR DEBUGGING
/*
document.addEventListener("keydown", (e) => {
  if (
    e.key === "F12" ||
    (e.ctrlKey && e.shiftKey && ["I", "C", "J", "U"].includes(e.key.toUpperCase())) ||
    (e.ctrlKey && e.key.toUpperCase() === "U") // View source
  ) {
    e.preventDefault();
    return false;
  }
});

// Disable right-click context menu (prevents Inspect Element)
document.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  return false;
});
*/

// DOM sanitization helpers (escapeHtml, safeHTML) extracted to src/modules/markdown_renderer.js
// ============== END SECURITY ==============

// ============== SESSION EVENTS ==============
listen('session-updated', () => {
  console.log("[SESSION] Remote update detected, refreshing sidebar...");
  loadSessions();
});

listen('models_changed', () => {
  console.log("[MODEL_WATCHER] Remote update detected, refreshing models dropdown...");
  loadModels();
});

listen('inject-system-message', (event) => {
  const text = event.payload.text;
  const chatInput = document.getElementById("chat-input");

  if (chatInput && typeof sendMessage === 'function') {
    chatInput.value = text;
    // Auto trigger the AI with the system alert
    sendMessage();
  }
});

// ============== MARKDOWN RENDERER ==============
// Event listener for web search progress steps
listen('web-search-step', (event) => {
  const step = event.payload;
  latestWebSearchStep = step;

  if (!webSearchStartTime) {
    webSearchStartTime = Date.now();
  }

  const elapsed = Date.now() - webSearchStartTime;
  const thinkingIndicator = getMainThinkingIndicator();

  if (!thinkingIndicator) return;

  // Clear any pending timer
  if (webSearchDisplayTimer) {
    clearTimeout(webSearchDisplayTimer);
    webSearchDisplayTimer = null;
  }

  const updateUI = (text) => {
    const el = getMainThinkingIndicator();
    if (el) el.textContent = text;
  };

  if (elapsed > 600) {
    // Latency already high, show immediately
    updateUI(step);
    // Also update CA thinking indicator if active
    if (window.caIsStreaming) {
      const caThinking = document.getElementById('ca-typing');
      if (caThinking) caThinking.innerText = step;
    }
  } else {
    // Set a timer to show it ONLY if it persists beyond 600ms
    webSearchDisplayTimer = setTimeout(() => {
      if (latestWebSearchStep) {
        updateUI(latestWebSearchStep);
        if (window.caIsStreaming) {
          const caThinking = document.getElementById('ca-typing');
          if (caThinking) caThinking.innerText = latestWebSearchStep;
        }
      }
    }, 600 - elapsed);
  }
});

// ===============================================

// ============== VISION AGENT BRIDGE ==============
window.startVisionAgent = async function () {
  console.log("[VISION AGENT] Spawning native sidecar process...");
  await ipcInvoke('start_vision_agent');
};

window.stopVisionAgent = async function () {
  console.log("[VISION AGENT] Halting native sidecar process...");
  await ipcInvoke('stop_vision_agent');
};

window.setVisionGoal = async function (goalText) {
  console.log("[VISION AGENT] Sending updated goal directive ->", goalText);
  await ipcInvoke('send_vision_goal', { goal: goalText });
};

listen('vision_state', (event) => {
  console.log("[VISION AGENT] State Transition:", event.payload);
  const indicator = getMainThinkingIndicator();
  if (indicator) {
    indicator.textContent = "👁️ Vision Agent Active: " + event.payload.substring(0, 50) + "...";
  }
});

listen('vision_log', (event) => {
  console.log("[VISION AGENT] Execution Log:", event.payload);
});
// ===============================================

// ============== PERMISSION INTERFACE (Phase 3) ==============
/**
 * Processes interactive permission requests from the backend.
 * Renders a centered modal overlay on the screen.
 */
// Removed legacy renderPermissionPopup to favor inline authorization cards.

// Global exposure for the button onclick handlers
window.respondPermission = async function (id, allow) {
  const wrapper = document.getElementById(`permission-wrapper-${id}`);
  const container = document.getElementById(`permission-${id}`);
  const alwaysCheckbox = document.getElementById(`always-${id}`);
  const alwaysAllow = alwaysCheckbox ? alwaysCheckbox.checked : false;

  if (container) {
    // Disable buttons immediately
    container.querySelectorAll('.permission-btn').forEach(btn => btn.disabled = true);
    container.classList.add('responded');

    // Show loading state inside the container
    const footer = container.querySelector('.permission-footer');
    if (footer) {
      footer.innerHTML = `<span class="processing-msg">⏳ ${allow ? 'Allowing' : 'Rejecting'}...</span>`;
    }
  }

  try {
    console.log(`[PERMISSION] Responding ${allow} (always=${alwaysAllow}) for ${id}`);
    await ipcInvoke('permission_response', { id, allow, alwaysAllow });

    // Smooth exit
    if (wrapper) {
      wrapper.classList.add('fade-out');
      setTimeout(() => wrapper.remove(), 400);
    }
  } catch (e) {
    console.error('[PERMISSION] Response failed:', e);
    showToast('Permission response failed: ' + e.message);
    if (wrapper) wrapper.remove();
  }
};
// ============================================================

// ============== MARKDOWN RENDERER & SYNTAX HIGHLIGHTER (Extracted to src/modules/markdown_renderer.js) ==============



// Elements
const chatHistory = document.getElementById("chat-history");
const scrollBottomBtn = document.getElementById("scroll-bottom-btn");
// currentSessionId imported from src/modules/chat_sessions.js
const chatInput = document.getElementById("chat-input");
const actionBtn = document.getElementById("action-btn"); // Unified button: live/send/stop
const modelSelect = document.getElementById("model-select");
const sessionList = document.getElementById("session-list");
const newChatBtn = document.getElementById("new-chat-btn");
const characterAIBtn = document.getElementById("character-ai-btn");
window.characterAIBtn = characterAIBtn;
const welcomeScreen = document.getElementById("welcome-screen");
window.welcomeScreen = welcomeScreen;
window.chatInput = chatInput;
window.actionBtn = actionBtn;
window.chatHistory = chatHistory;
window.attachedFiles = [];
window.blockedPhrases = [];
window.ensurePersonaView = ensurePersonaView;


// Web search progress state
let webSearchStartTime = 0;
let latestWebSearchStep = '';
let webSearchDisplayTimer = null;

// System Panel Elements removed per user request



let currentAssistantMessage = null;
let lastInputWasVoice = false;
let isStreaming = false; // Track if AI is currently responding
window.isStreaming = isStreaming;
let startupModelsPromise = null;
let startupSessionsPromise = null;
let currentLocation = localStorage.getItem('userLocation') || '';
let firstTokenReceived = false; // Track if first token has arrived for thinking indicator

// A chat request must never race the asynchronous startup discovery. Without this
// barrier, the first request can be sent with model="" and sessionId="default".
async function ensureChatRequestReady() {
  const startupTasks = [startupModelsPromise, startupSessionsPromise].filter(Boolean);
  if (startupTasks.length > 0) {
    await Promise.all(startupTasks);
  }

  // Discovery may have returned before a provider became available. Retry once
  // when the UI still has no usable model selection.
  if (!getCurrentModel() || !resolveSelectedModelId()) {
    await loadModels();
  }

  const activeSelection = getActiveModelSelection();
  let model = activeSelection.modelId;
  if (!model || !String(model).trim()) {
    const modelSelectEl = document.getElementById('model-select');
    if (modelSelectEl && modelSelectEl.options && modelSelectEl.options.length > 0) {
      for (const opt of modelSelectEl.options) {
        if (opt.value && !opt.disabled) {
          model = opt.value.includes('::') ? opt.value.split('::').slice(1).join('::') : opt.value;
          break;
        }
      }
    }
  }
  if (!model || !String(model).trim()) {
    model = 'default';
  }

  let activeSid = (typeof getCurrentSessionId === 'function')
    ? getCurrentSessionId()
    : (typeof window !== 'undefined' && window.currentSessionId ? window.currentSessionId : currentSessionId);

  if (!activeSid || activeSid === 'default') {
    await loadSessions();
    activeSid = (typeof getCurrentSessionId === 'function')
      ? getCurrentSessionId()
      : (typeof window !== 'undefined' && window.currentSessionId ? window.currentSessionId : currentSessionId);
  }
  if (!activeSid || activeSid === 'default') {
    try {
      const newId = await ipcInvoke("new_chat");
      if (newId && String(newId).trim()) {
        setCurrentSessionId(newId);
        setPendingNewSession(false);
        await loadSessions();
        activeSid = newId;
      }
    } catch (err) {
      console.warn('[SESSION] Auto-creating session in ensureChatRequestReady failed:', err);
    }
  }
  if (!activeSid || activeSid === 'default') {
    throw new Error('No active chat session is ready yet. Please try again in a moment.');
  }

  return model;
}

// ============== WEB SEARCH ENGINE (Extracted to src/modules/web_search.js) ==============
initWebSearch();


// ============================================================
// TERMINAL JOB MANAGEMENT (Iteration 1.6 Hardened)
// Logic for grouping commands and their outputs
// ============================================================

// ============================================================
// CENTRALIZED UI STATE MACHINE (Iteration 1.6 Hardened)
// Single source of truth for all UI state
// Rules:
// 1. State is PRIVATE. Access only via AppState.state
// 2. Transitions ONLY via AppState.transition()
// 3. Illegal transitions THROW Errors (Fail Fast)
// ============================================================

// ============== CENTRAL UI STATE MACHINE (Extracted to src/modules/state.js) ==============
// ============== PROCESS MANAGER & CONTROL PLANE (Extracted to src/modules/process_manager.js) ==============
window.ProcessManager = ProcessManager;
window.UI_STATE = UI_STATE;
window.UI_MODE = UI_MODE;

// ============================================================
// END CENTRALIZED STATE MACHINE
// ============================================================

// ============================================================
// REACTIVE EFFECT DISPATCHER (The Missing Piece)
// This subscriber reacts to state changes and performs side effects
// UI handlers should ONLY transition state, never call execution directly
// ============================================================
AppState.subscribe(async ({ prevState, newState, state }) => {
  console.log(`[EFFECT] State changed: ${prevState} → ${newState}`);

  switch (newState) {
    case UI_STATE.EXECUTING: {
      // Idempotent guard: Don't restart job if we're just receiving a metadata update (e.g. PID)
      if (prevState === newState) {
        console.log('[EFFECT] EXECUTING update (PID/Metadata), ignoring redundant job start');
        return;
      }
      const job = AppState.pendingJob;
      if (job && job.commands && job.commands.length > 0) {
        console.log('[EFFECT] Executing pending job:', job.instruction);
        try {
          await ProcessManager.executeJob(job.instruction, job.commands);
          if (AppState.state === UI_STATE.EXECUTING) {
            await AppState.transition(UI_STATE.SUCCESS);
            setTimeout(() => {
              if (AppState.state === UI_STATE.SUCCESS) {
                AppState.transition(UI_STATE.IDLE);
              }
            }, 2000);
          }
        } catch (e) {
          console.error('[EFFECT] Execution failed:', e);
          await AppState.forceState(UI_STATE.EXECUTION_FAILED, { error: e.message });
        }
      } else {
        console.warn('[EFFECT] EXECUTING state but no pending job');
        await AppState.forceState(UI_STATE.IDLE);
      }
      break;
    }

    case UI_STATE.PENDING_STOP: {
      console.log('[EFFECT] Stop requested, killing active process');
      try {
        await ProcessManager.requestKill();
      } catch (e) {
        console.error('[EFFECT] Kill failed:', e);
      }
      break;
    }

    case UI_STATE.SUCCESS:
    case UI_STATE.EXECUTION_FAILED: {
      // Clear pending job on completion
      AppState.clearPendingJob();
      break;
    }

    case UI_STATE.IDLE: {
      // Cleanup on return to idle
      AppState.clearPendingJob();
      break;
    }
  }
});

console.log('[INIT] Effect dispatcher registered');


// Unified action button states (legacy - will be driven by AppState)
const ACTION_STATE = {
  LIVE: 'live',    // Default: frequency icon, starts live mode
  SEND: 'send',    // When user has input: arrow icon, sends message
  STOP: 'stop'     // When streaming: stop icon, stops response
};
let currentActionState = ACTION_STATE.LIVE;

// Update the unified action button appearance
function setActionButtonState(state) {
  currentActionState = state;
  actionBtn.classList.remove('state-live', 'state-send', 'state-stop');

  switch (state) {
    case ACTION_STATE.LIVE:
      actionBtn.classList.add('state-live');
      actionBtn.title = 'Live Mode';
      break;
    case ACTION_STATE.SEND:
      actionBtn.classList.add('state-send');
      actionBtn.title = 'Send message';
      break;
    case ACTION_STATE.STOP:
      actionBtn.classList.add('state-stop');
      actionBtn.title = 'Stop response';
      break;
  }
}

// Check if there's input and update button accordingly
function updateActionButtonForInput() {
  if (isStreaming) return;
  const hasInput = chatInput && chatInput.value ? chatInput.value.trim().length > 0 : false;
  setActionButtonState(hasInput ? ACTION_STATE.SEND : ACTION_STATE.LIVE);
}

if (chatInput) {
  chatInput.addEventListener('input', updateActionButtonForInput);
}

// Helper: Set streaming state
function setStreamingState(streaming) {
  isStreaming = streaming;
  if (streaming) {
    // Only transition if IDLE or READY. If already in THINKING/EXECUTING, stay there.
    if ([UI_STATE.IDLE, UI_STATE.READY].includes(AppState.state)) {
      AppState.transition(UI_STATE.THINKING);
    }
  } else {
    updateActionButtonForInput();
    // IMPORTANT: Success transition only if we aren't currently EXECUTING or PENDING_COMMAND.
    // chat-done handles the transition to SUCCESS for standard responses.
    if (AppState.state === UI_STATE.THINKING) {
      AppState.transition(UI_STATE.SUCCESS);
      setTimeout(() => {
        if (AppState.state === UI_STATE.SUCCESS) AppState.transition(UI_STATE.IDLE);
      }, 2000);
    } else if (![UI_STATE.EXECUTING, UI_STATE.COMMAND_PENDING, UI_STATE.SUCCESS, UI_STATE.IDLE].includes(AppState.state)) {
      AppState.transition(UI_STATE.IDLE);
    }
  }
}

// Stop response and interruption handlers extracted to src/modules/chat_stream.js

// ============== TTS Voice Setup & Language Detection (Extracted to src/modules/audio_tts.js) ==============

// TTS Engine Selection (imported from ./modules/settings_voice.js)

// Handle voice selection change
window.testCmd = async function () {
  console.log("Testing direct <cmd> injection");
  currentQuerySessionId = crypto.randomUUID();
  const { modelId, provider } = getActiveModelSelection();
  await ipcInvoke('chat', {
    model: modelId,
    provider,
    messages: [{ role: 'user', content: "Test system command <cmd>{ \"name\": \"run_system_command\", \"args\": {\"target\": \"process.list\"} }</cmd> done" }],
    sessionId: currentSessionId,
    querySessionId: currentQuerySessionId
  });
};

// Crash Report Recovery Monitor
async function initCrashReportMonitor() {
  try {
    const summary = await ipcInvoke('check_crash_report');
    if (!summary || !summary.has_crash) return;

    const crashKey = summary.timestamp || `crash_${summary.file_size_bytes}`;
    const lastSeen = localStorage.getItem('megnix_last_seen_crash');
    if (lastSeen === crashKey) return;

    const banner = document.getElementById('crash-report-banner');
    const timeEl = document.getElementById('crash-report-time');
    const descEl = document.getElementById('crash-report-desc');
    const viewBtn = document.getElementById('crash-report-view-btn');
    const dismissBtn = document.getElementById('crash-report-dismiss-btn');

    if (!banner) return;

    if (timeEl && summary.timestamp) {
      timeEl.textContent = summary.timestamp;
    }
    if (descEl && summary.last_entry) {
      const payloadLine = summary.last_entry
        .split('\n')
        .find(l => l.startsWith('Payload:') || l.startsWith('Location:'));
      descEl.textContent = payloadLine ? payloadLine.trim() : summary.last_entry.trim();
    }

    banner.classList.remove('hidden');

    if (viewBtn) {
      viewBtn.onclick = async () => {
        try {
          await ipcInvoke('open_native_path', { path: summary.file_path });
        } catch (e) {
          console.warn('[CRASH_MONITOR] Failed to open path natively:', e);
        }
      };
    }

    if (dismissBtn) {
      dismissBtn.onclick = () => {
        localStorage.setItem('megnix_last_seen_crash', crashKey);
        banner.style.opacity = '0';
        banner.style.transform = 'translateY(10px)';
        setTimeout(() => banner.classList.add('hidden'), 300);
      };
    }
  } catch (err) {
    console.debug('[CRASH_MONITOR] Crash report check skipped:', err);
  }
}

document.addEventListener('DOMContentLoaded', async () => {
  ProcessManager.init(); // Initialize Control Plane listeners
  AppState.forceState(UI_STATE.IDLE, { boot: true });
  initCrashReportMonitor();

  // Instant model loading from localStorage cache (silently avoids "Loading...")
  const cachedModelsStr = localStorage.getItem('cachedModels');
  if (cachedModelsStr) {
    try {
      const cachedModels = JSON.parse(cachedModelsStr);
      if (Array.isArray(cachedModels) && cachedModels.length > 0) {
        console.log('[BOOT] Initializing dropdown instantly from cached models');
        populateModelSelectOptions(cachedModels);
      }
    } catch (e) {
      console.warn('[BOOT] Failed to parse cached models:', e);
    }
  }

  startupModelsPromise = loadModels();
  startupSessionsPromise = loadSessions();

  // Initialize Welcome Dashboard Automation Center
  if (typeof initWelcomeDashboard === 'function') {
    initWelcomeDashboard();
  }
  if (typeof updateWelcomeScreenStatus === 'function') {
    updateWelcomeScreenStatus();
  }
  setInterval(() => {
    if (typeof document !== 'undefined' && document.hidden) return;
    const welcome = document.getElementById("welcome-screen");
    if (welcome && welcome.style.display !== "none" && typeof updateWelcomeScreenStatus === 'function') {
      updateWelcomeScreenStatus();
    }
  }, 6000);

  // Mic and Attachment Handlers
  const micBtn = document.getElementById('mic-btn');
  if (micBtn) {
    micBtn.onclick = () => {
      if (isLiveMode) {
        showToast("Live mode is active. Microphone is always-on.");
        return;
      }
      toggleStandardVoiceInput();
    };
  }

  // File attachments click triggers initialized via initFileAttachments()

  // Load history immediately
  try {
    const history = await ipcInvoke("get_history");
    if (typeof displayMessages === 'function') {
      displayMessages(history);
    }

    // Rehydrate active in-flight stream on app boot or page refresh
    try {
      const activeStream = await ipcInvoke("get_active_stream_state", { sessionId: currentSessionId || "default" });
      const lastMsg = Array.isArray(history) && history.length > 0 ? history[history.length - 1] : null;
      const lastMsgIsAssistant = lastMsg && (lastMsg.role === 'assistant' || lastMsg.sender === 'assistant');

      if (activeStream && (activeStream.is_active || activeStream.isStreaming) && !lastMsgIsAssistant) {
        console.log('[BOOT] Rehydrating active stream for session:', activeStream.session_id);
        if (activeStream.session_id) setCurrentSessionId(activeStream.session_id);
        setStreamingState(true);
        ensureMainChatAssistantMessage();
        const textToRestore = activeStream.response_text || '';
        if (textToRestore) {
          window.currentTextChunk = textToRestore;
          const contentWrapper = getMainContentWrapper();
          const textEl = contentWrapper.querySelector('.message-text') || createMainTextSegment();
          if (textEl) {
            textEl.innerHTML = renderMarkdown(textToRestore);
          }
        }
        if (activeStream.status) {
          updateMainThinkingStatus(activeStream.status);
        }
        scrollToBottom();
      }
    } catch (streamErr) {
      console.warn('[BOOT] Active stream rehydration check notice:', streamErr);
    }

    // Mark any running background streams in the sidebar
    try {
      const allStreams = await ipcInvoke("get_all_active_streams");
      if (Array.isArray(allStreams)) {
        for (const s of allStreams) {
          if (s.is_active && s.session_id) {
            markSessionItemStreaming(s.session_id, true);
            sessionStreamStates.set(s.session_id, {
              text: s.response_text || '',
              inThinking: s.in_thinking,
              status: s.status,
              isStreaming: true
            });
          }
        }
      }
    } catch (_) {}
  } catch (error) {
    console.error("[BOOT] Failed to load history:", error);
  }
  updateWorkspaceUI();

  // ============== SIDEBAR BUTTON & SYSTEM PANEL HANDLERS (Extracted to src/modules/sidebar_nav.js) ==============
  initSidebarNavigation({
    AppState,
    UI_MODE,
    createNewChat,
  });

  // ============== APPSTATE OBSERVERS ==============
  // React to centralized state changes

  const welcomeScreen = document.getElementById('welcome-screen');
  const chatHistory = document.getElementById('chat-history');
  const statusIndicator = document.querySelector('.system-status-indicator');
  const statusDot = statusIndicator?.querySelector('.status-dot');
  const statusLabel = statusIndicator?.querySelector('.status-label');
  const capabilityScaffold = welcomeScreen;

  // State → UI mapping
  AppState.subscribe(({ prevState, newState, modeChange, prevMode, newMode }) => {
    // Handle mode changes
    if (modeChange) {
      console.log('[UI] Mode changed:', prevMode, '→', newMode);

      // Update mode buttons
      const modeIdMap = {
        [UI_MODE.CHAT]: 'new-chat-btn',
        [UI_MODE.MULTI_AGENT]: 'multi-agent-btn'
      };

      document.querySelectorAll('.mode-btn').forEach(btn => {
        const dot = btn.querySelector('.mode-indicator');
        if (btn.id === modeIdMap[newMode]) {
          btn.classList.add('active');
          if (dot) dot.classList.add('active');
        } else {
          btn.classList.remove('active');
          if (dot) dot.classList.remove('active');
        }
      });
      return;
    }

    // Update center panel visibility based on state
    if (capabilityScaffold) {
      switch (newState) {
        case UI_STATE.IDLE:
          capabilityScaffold.style.opacity = '1';
          capabilityScaffold.style.pointerEvents = 'auto';
          if (typeof updateWelcomeScreenStatus === 'function') {
            updateWelcomeScreenStatus();
          }
          break;
        case UI_STATE.READY:
          capabilityScaffold.style.opacity = '0.4';
          capabilityScaffold.style.pointerEvents = 'none';
          break;
        case UI_STATE.THINKING:
        case UI_STATE.COMMAND_PENDING:
        case UI_STATE.EXECUTING:
          capabilityScaffold.style.opacity = '0';
          capabilityScaffold.style.pointerEvents = 'none';
          break;
        case UI_STATE.SUCCESS:
        case UI_STATE.EXECUTION_FAILED:
          capabilityScaffold.style.opacity = '0.3';
          capabilityScaffold.style.pointerEvents = 'none';
          break;
      }
    }

    if (statusIndicator) {
      statusIndicator.classList.remove('state-idle', 'state-executing', 'state-success', 'state-error');
      if (statusDot) statusDot.classList.remove('executing', 'success', 'error');
      switch (newState) {
        case UI_STATE.EXECUTING:
          statusIndicator.classList.add('state-executing');
          if (statusDot) statusDot.classList.add('executing');
          if (statusLabel) statusLabel.textContent = 'Executing...';
          break;
        case UI_STATE.SUCCESS:
          statusIndicator.classList.add('state-success');
          if (statusDot) statusDot.classList.add('success');
          if (statusLabel) statusLabel.textContent = 'Success';
          break;
        case UI_STATE.EXECUTION_FAILED:
          statusIndicator.classList.add('state-error');
          if (statusDot) statusDot.classList.add('error');
          if (statusLabel) statusLabel.textContent = 'Failed';
          break;
        default:
          statusIndicator.classList.add('state-idle');
          if (statusLabel) statusLabel.textContent = 'Ready';
          break;
      }
    }

    // Update action button based on state (bridge to legacy)
    switch (newState) {
      case UI_STATE.IDLE:
      case UI_STATE.SUCCESS:
      case UI_STATE.EXECUTION_FAILED:
        updateActionButtonForInput();
        break;
      case UI_STATE.READY:
        setActionButtonState(ACTION_STATE.SEND);
        break;
      case UI_STATE.THINKING:
      case UI_STATE.EXECUTING:
        setActionButtonState(ACTION_STATE.STOP);
        break;
    }
  });

  // Initialize status indicator to idle state
  if (statusIndicator) {
    statusIndicator.classList.add('state-idle');
  }
});

// NOTE: onvoiceschanged is already set at line 154 - DO NOT duplicate

// ============== TTS Audio Playback Queue & Synthesis (Extracted to src/modules/audio_tts.js) ==============
initAudioTts();

// ============== STT Voice Input Stream (Extracted to src/modules/audio_stt.js) ==============
initAudioStt();

// ============== FILE ATTACHMENTS & MEDIA INGESTION (Extracted to src/modules/file_attachments.js) ==============
initFileAttachments({
  getCurrentQuerySessionId: () => currentQuerySessionId,
  resolveSelectedModelId: () => resolveSelectedModelId(),
  getCurrentModel: () => getCurrentModel(),
  getModelProviderMap: () => modelProviderMap,
  sendMessage: () => sendMessage()
});


// updateScrollBottomButtonVisibility & scrollToBottom extracted to src/modules/chat_renderer.js

// Wire the floating scroll to bottom button
if (scrollBottomBtn) {
  scrollBottomBtn.addEventListener("click", () => {
    setAutoScrollEnabled(true);
    clearUserScrollCooldown();
    scrollToBottom(true);
    updateScrollBottomButtonVisibility(false);
  });
}

// One throttled, passive controller owns manual scroll state. The previous
// overlapping wheel/pointer/touch handlers fought with streamed auto-scroll.
let pendingChatScrollStateFrame = null;
const syncChatScrollState = () => {
  pendingChatScrollStateFrame = null;
  if (window.isProgrammaticScroll) return;
  const distanceFromBottom = chatHistory.scrollHeight - chatHistory.scrollTop - chatHistory.clientHeight;
  if (distanceFromBottom > 80) {
    setAutoScrollEnabled(false);
    updateScrollBottomButtonVisibility(true);
  } else {
    setAutoScrollEnabled(true);
    clearUserScrollCooldown();
    updateScrollBottomButtonVisibility(false);
  }
};

chatHistory.addEventListener('scroll', () => {
  if (!pendingChatScrollStateFrame) {
    pendingChatScrollStateFrame = requestAnimationFrame(syncChatScrollState);
  }
}, { passive: true });

chatHistory.addEventListener('wheel', (e) => {
  if (e.deltaY < 0) {
    setAutoScrollEnabled(false);
    updateScrollBottomButtonVisibility(true);
  }
}, { passive: true });

// Auto-resize textarea and scroll input into view
chatInput.addEventListener("input", () => {
  chatInput.style.height = "auto";
  chatInput.style.height = Math.min(chatInput.scrollHeight, 200) + "px";
  // Scroll to cursor position in textarea
  chatInput.scrollTop = chatInput.scrollHeight;

  // Trigger AppState transition based on input
  const hasInput = chatInput.value.trim().length > 0;
  if (hasInput && AppState.state === UI_STATE.IDLE) {
    AppState.transition(UI_STATE.READY);
  } else if (!hasInput && AppState.state === UI_STATE.READY) {
    AppState.transition(UI_STATE.IDLE);
  }

  // Legacy bridge (will be removed once fully migrated)
  updateActionButtonForInput();
  handleTerminalMentionInput();
});

// ============== Mentions & Slash Command Autocomplete (Extracted to src/modules/mentions.js) ==============
initMentions();

// Load models (multi-provider format: {id, display_name, provider})
// Store model->provider mapping for routing
// (modelProviderMap is declared at the top of the file)

// Load models & NetworkMonitor (Extracted to src/modules/model_registry.js)
initModelRegistry({
  modelProviderMap,
  modelIdMap
});

// ============== CHAT SESSIONS & HISTORY MANAGER (Extracted to src/modules/chat_sessions.js) ==============

// ============== CORE LLM CHAT STREAM (Extracted to src/modules/chat_stream.js) ==============
initChatStream({
  resolveSelectedModelId: () => resolveSelectedModelId(),
  getCurrentModel: () => getCurrentModel(),
  getActiveModelSelection: () => getActiveModelSelection(),
  getModelProviderMap: () => modelProviderMap,
  setStreamingState: (s) => setStreamingState(s),
  updateActionButtonForInput: () => updateActionButtonForInput(),
  ensureChatRequestReady: () => ensureChatRequestReady()
});
window.ensureChatRequestReady = ensureChatRequestReady;
window.setStreamingState = setStreamingState;
window.resolveSelectedModelId = resolveSelectedModelId;
window.getCurrentModel = getCurrentModel;
window.getActiveModelSelection = getActiveModelSelection;
window.updateActionButtonForInput = updateActionButtonForInput;

// Event Listeners - Unified Action Button
actionBtn.addEventListener("click", () => {
  // Handle based on current state
  switch (currentActionState) {
    case ACTION_STATE.STOP:
      stopResponse();
      break;
    case ACTION_STATE.SEND:
      lastInputWasVoice = false;
      sendMessage();
      break;
    case ACTION_STATE.LIVE:
      // Start live mode
      startLiveMode();
      break;
  }
});
chatInput.addEventListener("keypress", (e) => {
  if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    lastInputWasVoice = false;
    sendMessage();
  }
});

// newChatBtn listener is already set up in DOMContentLoaded (line ~1664)
// Removed duplicate: newChatBtn.addEventListener("click", createNewChat);

// Multi Agent Panel Elements (REMOVED)




// Multi Agent Functions (REMOVED)








// Settings
const settingsBtn = document.getElementById("settings-btn");
const settingsModal = document.getElementById("settings-modal");
const settingsBackBtn = document.getElementById("settings-back-btn");
const settingsItems = document.querySelectorAll(".settings-item[data-section]");
const submenuBackBtns = document.querySelectorAll(".submenu-back-btn");
const themeSubmenu = document.getElementById("theme-submenu");
const voiceSubmenu = document.getElementById("voice-submenu");
const apiSubmenu = document.getElementById("api-submenu");
const themeOptions = document.querySelectorAll(".theme-option");
const modeManualBtn = document.getElementById("mode-manual");
const modeAutoBtn = document.getElementById("mode-auto");
const saveApiBtn = document.getElementById("save-api-btn");

// New API Configuration UI elements
const addApiToggleBtn = document.getElementById("add-api-toggle-btn");
const apiAddForm = document.getElementById("api-add-form");
const newApiKeyInput = document.getElementById("new-api-key");
const newApiProviderSelect = document.getElementById("new-api-provider");
const customEndpointGroup = document.getElementById("custom-endpoint-group");
const customEndpointInput = document.getElementById("custom-endpoint");
const connectedProvidersList = document.getElementById("connected-providers-list");
const manualModelGroup = document.getElementById("manual-model-group");
const manualModelSelect = document.getElementById("manual-model-select");
const apiInputFields = document.getElementById("api-input-fields");
const apiLoadingOverlay = document.getElementById("api-loading-overlay");
const apiLoadingText = document.getElementById("api-loading-text");

// Track model selection mode
let modelSelectionMode = 'auto'; // default to auto under the hood

// ============== PROVIDER API KEYS & MODEL SETUP (Extracted to src/modules/provider_keys.js) ==============
initProviderKeys({
  loadModels: () => (typeof loadModels === 'function' ? loadModels() : null),
  loadVoiceSettings: (opts) => (typeof loadVoiceSettings === 'function' ? loadVoiceSettings(opts) : null),
  makeCustomSelect: (el) => (typeof makeCustomSelect === 'function' ? makeCustomSelect(el) : null)
});


// ========== LOCATION DETECTION (Extracted to src/modules/device_context.js) ==========
initLocationDetection();

let isAutoMode = false;



// Open settings
if (settingsBtn) {
  settingsBtn.onclick = () => {
    // Hide active submenus on open
    document.querySelectorAll('.settings-submenu.active').forEach(s => {
      s.classList.remove('active');
      s.style.display = '';
    });
    settingsItems.forEach(si => si.classList.remove('active'));

    // Open feedback by default as requested by user
    const feedbackSubmenu = document.getElementById('feedback-submenu');
    const feedbackItem = document.querySelector('.settings-item[data-section="feedback"]');
    if (feedbackSubmenu) feedbackSubmenu.classList.add('active');
    if (feedbackItem) feedbackItem.classList.add('active');

    if (settingsModal) settingsModal.style.display = "block";
  };
}

// Close settings
if (settingsBackBtn) {
  settingsBackBtn.onclick = () => {
    if (settingsModal) settingsModal.style.display = "none";
    document.querySelectorAll('.settings-submenu.active').forEach(s => {
      s.classList.remove('active');
      s.style.display = '';
    });
  };
}

window.onclick = (e) => {
  if (e.target == settingsModal) {
    if (settingsModal) settingsModal.style.display = "none";
    document.querySelectorAll('.settings-submenu.active').forEach(s => s.classList.remove('active'));
  }
};

const starBtns = document.querySelectorAll('.star-btn');
let currentRating = 0;

starBtns.forEach(btn => {
  btn.onclick = () => {
    currentRating = parseInt(btn.dataset.rating);
    starBtns.forEach((star, index) => {
      star.classList.toggle('active', index < currentRating);
    });
  };
});

// Submit feedback
const submitFeedbackBtn = document.getElementById('submit-feedback-btn');
const feedbackText = document.getElementById('feedback-text');

if (submitFeedbackBtn) {
  submitFeedbackBtn.onclick = () => {
    const feedback = feedbackText?.value.trim();
    if (feedback || currentRating > 0) {
      const summary = `Megnix AI Feedback\nRating: ${currentRating}/5 stars\n\nFeedback:\n${feedback || '(No written comment)'}`;
      if (navigator.clipboard?.writeText) {
        navigator.clipboard.writeText(summary).catch(() => {});
      }
      if (typeof window.showToast === 'function') {
        window.showToast('Feedback copied to clipboard. Share it via your GitHub repository Issues page!');
      }

      // Reset form
      if (feedbackText) feedbackText.value = '';
      currentRating = 0;
      starBtns.forEach(star => star.classList.remove('active'));
    }
  };
}

// ============== Permission Management (Extracted to src/modules/permissions.js) ==============
initPermissionsAndLicensing();

// Settings menu item click handlers (open submenus)
settingsItems.forEach(item => {
  item.onclick = () => {
    // Hide active submenus first
    document.querySelectorAll('.settings-submenu.active').forEach(s => s.classList.remove('active'));

    // Remove active class from all sidebar items
    settingsItems.forEach(si => si.classList.remove('active'));

    // Add active class to current sidebar item
    item.classList.add('active');

    const section = item.dataset.section;
    const submenu = document.getElementById(`${section}-submenu`);
    if (submenu) {
      submenu.classList.add('active');

      // Auto-load health data when Activity submenu is opened
      if (section === 'activity') {
        loadSystemHealth();
        loadHealingLogs();
      }

      // Auto-load Memory Health diagnostics when opened
      if (section === 'memory-health') {
        loadGraphDiagnostics();
      }

      // Auto-load voice settings when Voice submenu is opened
      if (section === 'voice') {
        loadVoiceSettings();
      }
      if (section === 'permissions') {
        loadPermissionSettings();
      }
      if (section === 'organization') {
        loadOrganizationDetails();
        loadPairedMeshNodes();
      }
      if (section === 'subscription') {
        loadSettingsLicenseStatus();
        if (!window.settingsLicensingInitialized) {
          initSettingsLicensing();
          window.settingsLicensingInitialized = true;
        }
      }
    }
  };
});

// License / Pro Activation inside settings (Extracted to src/modules/permissions.js)

// Global helper to open subscription settings modal directly
window.openSubscriptionSettings = () => {
  const modal = document.getElementById("settings-modal");
  if (!modal) return;

  // Hide all submenus on open
  document.querySelectorAll('.settings-submenu').forEach(s => {
    s.classList.remove('active');
    s.style.display = '';
  });

  const items = document.querySelectorAll(".settings-item[data-section]");
  items.forEach(si => si.classList.remove('active'));

  // Open subscription submenu
  const subSubmenu = document.getElementById('subscription-submenu');
  const subItem = document.querySelector('.settings-item[data-section="subscription"]');
  if (subSubmenu) subSubmenu.classList.add('active');
  if (subItem) subItem.classList.add('active');

  modal.style.display = "block";
  loadSettingsLicenseStatus();
  if (!window.settingsLicensingInitialized) {
    initSettingsLicensing();
    window.settingsLicensingInitialized = true;
  }
};

// Check license status on startup and redirect to settings subscription modal if not active
document.addEventListener('DOMContentLoaded', async () => {
  // A small delay to let other DOMContentLoaded elements settle
  setTimeout(async () => {
    try {
      const details = await invoke('check_activation_status');
      const state = details.state;
      if (state !== 'Active' && state !== 'Quarantined' && state !== 'Missing') {
        window.openSubscriptionSettings();
      }
    } catch (e) {
      console.error("Startup license check failed:", e);
    }
  }, 100);
});

const linkupBtn = document.getElementById('linkup-btn');
if (linkupBtn) {
  linkupBtn.onclick = startPairingSession;
}

const refreshMeshBtn = document.getElementById('refresh-mesh-btn');
if (refreshMeshBtn) {
  refreshMeshBtn.onclick = async () => {
    const svgEl = refreshMeshBtn.querySelector('svg');
    if (svgEl) svgEl.classList.add('spin');
    try {
      await Promise.all([
        loadOrganizationDetails(),
        loadPairedMeshNodes()
      ]);
      showToast('Mesh details refreshed.');
    } catch (e) {
      console.error(e);
    } finally {
      if (svgEl) svgEl.classList.remove('spin');
    }
  };
}


// Back from submenus (Using event delegation for robustness)
document.addEventListener('click', (e) => {
  const backBtn = e.target.closest('.submenu-back-btn');
  if (backBtn) {
    const submenu = backBtn.closest('.settings-submenu');
    if (submenu) {
      submenu.classList.remove('active');
      // Also clear style.display if it was set by other scripts (like connectors.js)
      submenu.style.display = '';
    }
  }
});

// ============== Voice Settings Logic (Extracted to src/modules/settings_voice.js) ==============
let activeSttEngine = localStorage.getItem('sttEngine') || 'windows-wvs';
window.activeSttEngine = activeSttEngine;
window.loadVoiceSettings = loadVoiceSettings;
window.updateActiveSttEngine = updateActiveSttEngine;
window.showVoiceStatus = showVoiceStatus;
window.formatTtsEngineLabel = formatTtsEngineLabel;

// ============== Personal Context Logic (Extracted to src/modules/memory_manager.js) ==============
initPersonalContextAndMemory({
  setIsAutoMode: (v) => { isAutoMode = v; },
});


// ============================================================================
// COMMAND EXTRACTION STUBS (Required by Live Mode)
// These functions were previously part of a command execution pipeline.
// Stubbed here to prevent ReferenceErrors in the live mode flow.
// ============================================================================

// Command execution helpers extracted to src/modules/chat_stream.js

// ============== Live Operator Console & WebRTC AEC Bridge (Extracted to src/modules/live_console.js) ==============
initLiveConsole({
  getSessionId: () => currentSessionId,
  getModel: () => getCurrentModel()
});

// Stream internal Rust logs to the web debugger console for `<cmd>` troubleshooting
listen('backend-log', (event) => {
  const msg = event.payload;
  if (msg.includes("[CMD_ERROR]")) {
    console.error("%c" + msg, "background: #ffebee; color: #c62828; font-weight: bold; padding: 4px; border-radius: 4px;");
  } else if (msg.includes("[CMD_PARSED]")) {
    console.groupCollapsed("%c⚡ " + msg, "background: #e8f5e9; color: #2e7d32; font-weight: bold; padding: 2px; border-radius: 4px;");
    console.groupEnd();
  } else {
    console.log("%c[RUST] " + msg, "color: #757575; font-style: italic;");
  }
});

// ============== Character AI & Persona System (Lazy Loaded On-Demand) ==============
if (characterAIBtn) {
  characterAIBtn.addEventListener('click', async (e) => {
    e.preventDefault();
    try {
      const fn = (typeof ensurePersonaView === 'function') ? ensurePersonaView : (window.ensurePersonaView || window._ensurePersonaView);
      const mod = await fn({
        getCurrentSessionId: () => currentSessionId,
        getCurrentModel: () => getCurrentModel()
      });
      if (mod && typeof mod.openCharacterAIPanel === 'function') {
        mod.openCharacterAIPanel(e);
      }
    } catch (err) {
      console.error('[Main] Failed to lazy-load Persona AI:', err);
    }
  });
}

// ============== Local Image Generation (Extracted to src/modules/image_gen.js) ==============
initImageGenHandlers({
  getSessionId: () => currentSessionId
});

if (chatHistory) {
  chatHistory.addEventListener('click', (e) => {
    // 1. Terminal Block Copy (original and header buttons)
    const copyTrigger = e.target.closest('.terminal-copy-trigger') || e.target.closest('.terminal-copy-btn-header');
    if (copyTrigger) {
      const terminalBlock = copyTrigger.closest('.terminal-block');
      if (terminalBlock) {
        const codeEl = terminalBlock.querySelector('code');
        if (codeEl) {
          navigator.clipboard.writeText(codeEl.textContent).then(() => {
            copyTrigger.textContent = 'Copied!';
            copyTrigger.classList.add('copied');
            setTimeout(() => {
              copyTrigger.textContent = 'Copy';
              copyTrigger.classList.remove('copied');
            }, 2000);
          });
        }
      }
    }

    // 2. Raw Command Copy (Terminal Output)
    const rawCopyTrigger = e.target.closest('.terminal-copy-raw-trigger');
    if (rawCopyTrigger) {
      if (typeof window.copyRawCommand === 'function') {
        window.copyRawCommand(rawCopyTrigger);
      }
    }

    // 3. AI Intent Approval
    const approveTrigger = e.target.closest('.ca-approve-trigger');
    if (approveTrigger) {
      const cardId = approveTrigger.getAttribute('data-card-id');
      if (cardId && typeof window.approveCommands === 'function') {
        window.approveCommands(cardId);
      }
    }

    // 4. AI Intent Rejection
    const rejectTrigger = e.target.closest('.ca-reject-trigger');
    if (rejectTrigger) {
      const cardId = rejectTrigger.getAttribute('data-card-id');
      if (cardId && typeof window.rejectCommands === 'function') {
        window.rejectCommands(cardId);
      }
    }

    // 5. Normal Chat TTS
    const ttsTrigger = e.target.closest('.tts-trigger');
    if (ttsTrigger) {
      const wrapper = ttsTrigger.closest('.message-wrapper');
      const msgContent = wrapper ? getSpeakableMessageText(wrapper.querySelector('.message')) : '';
      if (msgContent) speak(msgContent, ttsTrigger);
    }
  });
}
// --- System Health & Healing Logic (Extracted to src/modules/diagnostics.js) ---
initDiagnostics();


// ----------------------------------------------------
// INLINE AUTHORIZATION SYSTEM ACTIVE
// ----------------------------------------------------



// getGeneratedDocumentMeta & appendGeneratedDocumentCard extracted to src/modules/tools_ui.js

document.addEventListener('DOMContentLoaded', async () => {
  try {
    await listen("document-ready", (event) => {
      const meta = getGeneratedDocumentMeta(event.payload);
      if (!meta.path) return;
      console.log('[DOC] Ready event received:', meta);
      appendGeneratedDocumentCard(meta.path, meta.format, meta.label);
      openDocument(meta.path);
    });
  } catch (e) {
    console.error("[DOC] Failed to initialize backend listener bridge:", e);
  }
});

// ============== Knowledge Graph Diagnostics (Extracted to src/modules/diagnostics.js) ==============

// ============================================================
// PREMIUM AGENTIC UI: Console Drawer, Telemetry & HUD Steps
// ============================================================
let isConsoleMuted = false;

// Drawer telemetry and HUD steps extracted to src/modules/chat_stream.js

// Console drawer is now managed by console-drawer.js (standalone)

// ==========================================
// FLOATING COMPANION BAR INTEGRATION (Extracted to src/modules/floating_bar.js)
// ==========================================
initFloatingBarIntegration({
  sendMessage: () => (typeof sendMessage === 'function' ? sendMessage() : null),
  handleFiles: (files, isImg) => (typeof handleFiles === 'function' ? handleFiles(files, isImg) : null),
  startLiveMode: () => (typeof startLiveMode === 'function' ? startLiveMode() : null),
  stopLiveMode: () => (typeof stopLiveMode === 'function' ? stopLiveMode() : null),
  setLastInputWasVoice: (v) => { lastInputWasVoice = v; },
});

// ============== Organization & Mesh Management Settings (Extracted to src/modules/mesh_sync.js) ==============
initMeshSync();

// Sidebar collapse/expand toggle logic (Extracted to src/modules/sidebar_nav.js)

// ============================================================
// ============== WELCOME DASHBOARD & TELEMETRY (Extracted to src/modules/welcome_dashboard.js) ==============
initWelcomeDashboard();


// ============== DYNAMIC SKILLS AUTOCOMPLETE & BENCHMARK (Extracted to src/modules/skills_ui.js) ==============
initSkillsUI();


async function updateWorkspaceUI() {
  try {
    const ws = await invoke('get_active_workspace');
    const projectWorkspaceLabel = document.getElementById('project-workspace-label');
    if (projectWorkspaceLabel) {
      if (ws.workspace_path) {
        projectWorkspaceLabel.innerText = 'Project: ' + ws.workspace_name;
      } else {
        projectWorkspaceLabel.innerText = 'Open Project';
      }
    }
  } catch (err) {
    console.error('Failed to get active workspace:', err);
  }
}

// Listen for indexing status events
if (window.__TAURI__ && window.__TAURI__.event) {
  window.__TAURI__.event.listen('indexing-status', (event) => {
    const data = event.payload;
    const projectWorkspaceLabel = document.getElementById('project-workspace-label');
    if (projectWorkspaceLabel) {
      if (data.status === 'indexing') {
        projectWorkspaceLabel.innerText = 'Indexing...';
      } else if (data.status === 'completed') {
        updateWorkspaceUI();
      } else if (data.status === 'failed') {
        projectWorkspaceLabel.innerText = 'Index Failed';
        setTimeout(() => updateWorkspaceUI(), 2000);
      }
    }
  });
}

// Custom Select Dropdowns System
const providerSVGs = {
  openai: `<svg viewBox="0 0 24 24"><path d="M21.35 11.107a9.324 9.324 0 0 0-1.571-3.328 10.274 10.274 0 0 0-3.37-3.37 9.324 9.324 0 0 0-3.328-1.571 8.814 8.814 0 0 0-1.127-.086c-.391 0-.783.029-1.127.086a9.324 9.324 0 0 0-3.328 1.571 10.274 10.274 0 0 0-3.37 3.37 9.324 9.324 0 0 0-1.571 3.328 8.814 8.814 0 0 0-.086 1.127c0 .391.029.783.086 1.127a9.324 9.324 0 0 0 1.571 3.328 10.274 10.274 0 0 0 3.37 3.37 9.324 9.324 0 0 0 3.328 1.571c.344.057.736.086 1.127.086.391 0 .783-.029 1.127-.086a9.324 9.324 0 0 0 3.328-1.571 10.274 10.274 0 0 0 3.37-3.37 9.324 9.324 0 0 0 1.571-3.328c.057-.344.086-.736.086-1.127 0-.391-.029-.783-.086-1.127zM12 18.067a6.067 6.067 0 1 1 0-12.134 6.067 6.067 0 0 1 0 12.134z"/></svg>`,
  gemini: `<svg viewBox="0 0 24 24"><path d="M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93-2.19-.96-3.81-2.58t-2.55-3.81Q12 2.49 12 0q0 2.49-.93 4.68-.96 2.19-2.58 3.81t-3.81 2.55Q2.49 12 0 12q2.49 0 4.68.93 2.19.96 3.81 2.58t2.55 3.81z"/></svg>`,
  anthropic: `<svg viewBox="0 0 24 24"><path d="M17.3041 3.541h-3.6718l6.696 16.918H24Zm-10.6082 0L0 20.459h3.7442l1.3693-3.5527h7.0052l1.3693 3.5527H17.23Z"/></svg>`,
  mistral: `<svg viewBox="0 0 24 24"><path d="M17.143 3.429v3.428h-3.429v3.429h-3.428V6.857H6.857V3.43H3.43v13.714h3.428v-3.428h3.429v-3.429h3.428v3.429h3.429v3.428h3.428V3.43z"/></svg>`,
  ollama: `<svg viewBox="0 0 24 24"><path d="M16.361 10.26a.894.894 0 0 0-.558.47l-.072.148.001.207c0 .193.004.217.059.353.076.193.152.312.291.448.24.238.51.3.872.205a.86.86 0 0 0 .517-.436.752.752 0 0 0 .08-.498c-.064-.453-.33-.782-.724-.897a1.06 1.06 0 0 0-.466 0zm-9.203.005c-.305.096-.533.32-.65.639a1.187 1.187 0 0 0-.06.52c.057.309.31.59.598.667.362.095.632.033.872-.205.14-.136.215-.255.291-.448.055-.136.059-.16.059-.353l.001-.207-.072-.148a.894.894 0 0 0-.565-.472 1.02 1.02 0 0 0-.474.007Zm4.184 2c-.131.071-.223.25-.195.383.031.143.157.288.353.407.105.063.112.072.117.136.004.038-.01.146-.029.243-.02.094-.036.194-.036.222.002.074.07.195.143.253.064.052.076.054.255.059.164.005.198.001.264-.03.169-.082.212-.234.15-.525-.052-.243-.042-.28.087-.355.137-.08.281-.219.324-.314a.365.365 0 0 0-.175-.48.394.394 0 0 0-.181-.033c-.126 0-.207.03-.355.124l-.085.053-.053-.032c-.219-.13-.259-.145-.391-.143a.396.396 0 0 0-.193.032zm.39-2.195c-.373.036-.475.05-.654.086-.291.06-.68.195-.951.328-.94.46-1.589 1.226-1.787 2.114-.04.176-.045.234-.045.53 0 .294.005.357.043.524.264 1.16 1.332 2.017 2.714 2.173.3.033 1.596.033 1.896 0 1.11-.125 2.064-.727 2.493-1.571.114-.226.169-.372.22-.602.039-.167.044-.23.044-.523 0-.297-.005-.355-.045-.531-.288-1.29-1.539-2.304-3.072-2.497a6.873 6.873 0 0 0-.855-.031zm.645.937a3.283 3.283 0 0 1 1.44.514c.223.148.537.458.671.662.166.251.26.508.303.82.02.143.01.251-.043.482-.08.345-.332.705-.672.957a3.115 3.115 0 0 1-.689.348c-.382.122-.632.144-1.525.138-.582-.006-.686-.01-.853-.042-.57-.107-1.022-.334-1.35-.68-.264-.28-.385-.535-.45-.946-.03-.192.025-.509.137-.776.136-.326.488-.73.836-.963.403-.269.934-.46 1.422-.512.187-.02.586-.02.773-.002zm-5.503-11a1.653 1.653 0 0 0-.683.298C5.617.74 5.173 1.666 4.985 2.819c-.07.436-.119 1.04-.119 1.503 0 .544.064 1.24.155 1.721.02.107.031.202.023.208a8.12 8.12 0 0 1-.187.152 5.324 5.324 0 0 0-.949 1.02 5.49 5.49 0 0 0-.94 2.339 6.625 6.625 0 0 0-.023 1.357c.091.78.325 1.438.727 2.04l.13.195-.037.064c-.269.452-.498 1.105-.605 1.732-.084.496-.095.629-.095 1.294 0 .67.009.803.088 1.266.095.555.288 1.143.503 1.534.071.128.243.393.264.407.007.003-.014.067-.046.141a7.405 7.405 0 0 0-.548 1.873c-.062.417-.071.552-.071.991 0 .56.031.832.148 1.279L3.42 24h1.478l-.05-.091c-.297-.552-.325-1.575-.068-2.597.117-.472.25-.819.498-1.296l.148-.29v-.177c0-.165-.003-.184-.057-.293a.915.915 0 0 0-.194-.25 1.74 1.74 0 0 1-.385-.543c-.424-.92-.506-2.286-.208-3.451.124-.486.329-.918.544-1.154a.787.787 0 0 0 .223-.531c0-.195-.07-.355-.224-.522a3.136 3.136 0 0 1-.817-1.729c-.14-.96.114-2.005.69-2.834.563-.814 1.353-1.336 2.237-1.475.199-.033.57-.028.776.01.226.04.367.028.512-.041.179-.085.268-.19.374-.431.093-.215.165-.333.36-.576.234-.29.46-.489.822-.729.413-.27.884-.467 1.352-.561.17-.035.25-.04.569-.04.319 0 .398.005.569.04a4.07 4.07 0 0 1 1.914.997c.117.109.398.457.488.602.034.057.095.177.132.267.105.241.195.346.374.43.14.068.286.082.503.045.343-.058.607-.053.943.016 1.144.23 2.14 1.173 2.581 2.437.385 1.108.276 2.267-.296 3.153-.097.15-.193.27-.333.419-.301.322-.301.722-.001 1.053.493.539.801 1.866.708 3.036-.062.772-.26 1.463-.533 1.854a2.096 2.096 0 0 1-.224.258.916.916 0 0 0-.194.25c-.054.109-.057.128-.057.293v.178l.148.29c.248.476.38.823.498 1.295.253 1.008.231 2.01-.059 2.581a.845.845 0 0 0-.044.098c0 .006.329.009.732.009h.73l.02-.074.036-.134c.019-.076.057-.3.088-.516.029-.217.029-1.016 0-1.258-.11-.875-.295-1.57-.597-2.226-.032-.074-.053-.138-.046-.141.008-.005.057-.074.108-.152.376-.569.607-1.284.724-2.228.031-.26.031-1.378 0-1.628-.083-.645-.182-1.082-.348-1.525a6.083 6.083 0 0 0-.329-.7l-.038-.064.131-.194c.402-.604.636-1.262.727-2.04a6.625 6.625 0 0 0-.024-1.358 5.512 5.512 0 0 0-.939-2.339 5.325 5.325 0 0 0-.95-1.02 8.097 8.097 0 0 1-.186-.152.692.692 0 0 1 .023-.208c.208-1.087.201-2.443-.017-3.503-.19-.924-.535-1.658-.98-2.082-.354-.338-.716-.482-1.15-.455-.996.059-1.8 1.205-2.116 3.01a6.805 6.805 0 0 0-.097.726c0 .036-.007.066-.015.066a.96.96 0 0 1-.149-.078A4.857 4.857 0 0 0 12 3.03c-.832 0-1.687.243-2.456.698a.958.958 0 0 1-.148.078c-.008 0-.015-.03-.015-.066a6.71 6.71 0 0 0-.097-.725C8.997 1.392 8.337.319 7.46.048a2.096 2.096 0 0 0-.585-.041Zm.293 1.402c.248.197.523.759.682 1.388.03.113.06.244.069.292.007.047.026.152.041.233.067.365.098.76.102 1.24l.002.475-.12.175-.118.178h-.278c-.324 0-.646.041-.954.124l-.238.06c-.033.007-.038-.003-.057-.144a8.438 8.438 0 0 1 .016-2.323c.124-.788.413-1.501.696-1.711.067-.05.079-.049.157.013zm9.825-.012c.17.126.358.46.498.888.28.854.36 2.028.212 3.145-.019.14-.024.151-.057.144l-.238-.06a3.693 3.693 0 0 0-.954-.124h-.278l-.119-.178-.119-.175.002-.474c.004-.669.066-1.19.214-1.772.157-.623.434-1.185.68-1.382.078-.062.09-.063.159-.012z"/></svg>`,
  custom: `<svg viewBox="0 0 24 24"><path d="M12 2C6.477 2 2 6.477 2 12s4.477 10 10 10 10-4.477 10-10S17.523 2 12 2zm1 15h-2v-6h2v6zm0-8h-2V7h2v2z"/></svg>`,
  windows: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="14" rx="2" ry="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>`,
  web: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>`,
  onnx: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 22c5.523 0 10-4.477 10-10S17.523 2 12 2 2 6.477 2 12s4.477 10 10 10z"/><path d="M12 6v12M6 12h12"/></svg>`,
  piper: `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  'whisper-local': `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M12 1a3 3 0 0 0-3 3v8a3 3 0 0 0 6 0V4a3 3 0 0 0-3-3z"/><path d="M19 10v1a7 7 0 0 1-14 0v-1"/><line x1="12" y1="19" x2="12" y2="23"/><line x1="8" y1="23" x2="16" y2="23"/></svg>`,
  'windows-wvs': `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="14" rx="2" ry="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>`
};

function getSvgForValue(value) {
  if (!value) return null;
  let key = value.toLowerCase();

  if (key.includes('::')) {
    key = key.split('::')[0];
  } else if (key.includes('/')) {
    key = key.split('/')[0];
  }

  if (key.includes('piper')) return providerSVGs.piper;
  if (key.includes('whisper')) return providerSVGs['whisper-local'];
  if (key.includes('windows')) {
    if (key.includes('wvs')) return providerSVGs['windows-wvs'];
    return providerSVGs.windows;
  }

  return providerSVGs[key] || null;
}

function getProviderClassForValue(value) {
  if (!value) return '';
  let key = value.toLowerCase();

  if (key.includes('::')) {
    key = key.split('::')[0];
  } else if (key.includes('/')) {
    key = key.split('/')[0];
  }

  if (key.includes('piper')) return 'piper';
  if (key.includes('whisper')) return 'whisper-local';
  if (key.includes('windows')) {
    if (key.includes('wvs')) return 'windows-wvs';
    return 'windows';
  }

  return key;
}

function makeCustomSelect(selectElement) {
  if (!selectElement) return;

  const existingWrapper = selectElement.parentNode;
  if (existingWrapper && existingWrapper.classList.contains('custom-select-wrapper')) {
    existingWrapper.dispatchEvent(new Event('options-updated'));
    return;
  }

  const wrapper = document.createElement('div');
  wrapper.className = 'custom-select-wrapper';
  if (selectElement.style.flex) {
    wrapper.style.flex = selectElement.style.flex;
    wrapper.style.minWidth = '0';
  }

  selectElement.parentNode.insertBefore(wrapper, selectElement);
  wrapper.appendChild(selectElement);
  selectElement.style.display = 'none';

  const trigger = document.createElement('div');
  trigger.className = 'custom-select-trigger';

  const triggerContent = document.createElement('div');
  triggerContent.className = 'custom-select-trigger-content';

  const arrow = document.createElement('div');
  arrow.className = 'custom-select-arrow';
  arrow.innerHTML = `<svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"></polyline></svg>`;

  trigger.appendChild(triggerContent);
  trigger.appendChild(arrow);
  wrapper.appendChild(trigger);

  const optionsContainer = document.createElement('div');
  optionsContainer.className = 'custom-select-options';
  wrapper.appendChild(optionsContainer);

  // Helper to strip emoji characters from label text
  function cleanLabelText(text) {
    if (!text) return '';
    return text.replace(/[\uE000-\uF8FF]|\uD83C[\uDC00-\uDFFF]|\uD83D[\uDC00-\uDFFF]|[\u2011-\u26FF]|\uD83E[\uDD10-\uDDFF]/g, "").trim();
  }

  function syncOptions() {
    optionsContainer.innerHTML = '';
    Array.from(selectElement.options).forEach(opt => {
      if (opt.disabled && !opt.value) return;

      const optionDiv = document.createElement('div');
      optionDiv.className = 'custom-select-option';
      if (opt.selected) optionDiv.classList.add('selected');

      const svg = getSvgForValue(opt.value);
      const providerClass = getProviderClassForValue(opt.value);
      const svgHtml = svg ? `<span class="custom-select-icon-wrapper ${providerClass}">${svg}</span>` : '';
      const text = cleanLabelText(opt.textContent);

      optionDiv.innerHTML = `
        ${svgHtml}
        <span class="custom-select-text">${text}</span>
      `;

      optionDiv.addEventListener('click', (e) => {
        e.stopPropagation();
        selectElement.value = opt.value;
        selectElement.dispatchEvent(new Event('change', { bubbles: true }));
        closeAllCustomSelects();
        syncTrigger();
      });

      optionsContainer.appendChild(optionDiv);
    });
  }

  function syncTrigger() {
    const selectedOpt = selectElement.options[selectElement.selectedIndex];
    if (selectedOpt) {
      const svg = getSvgForValue(selectedOpt.value);
      const providerClass = getProviderClassForValue(selectedOpt.value);
      const svgHtml = svg ? `<span class="custom-select-icon-wrapper ${providerClass}">${svg}</span>` : '';
      const text = cleanLabelText(selectedOpt.textContent);

      triggerContent.innerHTML = `
        ${svgHtml}
        <span class="custom-select-text">${text}</span>
      `;
    } else {
      triggerContent.innerHTML = '<span>Select option...</span>';
    }
  }

  trigger.addEventListener('click', (e) => {
    e.stopPropagation();
    const willOpen = !wrapper.classList.contains('open');
    closeAllCustomSelects();
    if (willOpen) {
      wrapper.classList.add('open');
      wrapper.closest('.submenu-group')?.classList.add('has-open-select');
      wrapper.closest('.voice-select-container')?.classList.add('has-open-select');
      syncOptions();
    }
  });

  syncOptions();
  syncTrigger();

  selectElement.addEventListener('change', () => {
    syncTrigger();
  });

  wrapper.addEventListener('options-updated', () => {
    syncOptions();
    syncTrigger();
  });
}

function closeAllCustomSelects() {
  document.querySelectorAll('.custom-select-wrapper.open').forEach(w => {
    w.classList.remove('open');
    w.closest('.submenu-group')?.classList.remove('has-open-select');
    w.closest('.voice-select-container')?.classList.remove('has-open-select');
  });
}

window.makeCustomSelect = makeCustomSelect;
window.closeAllCustomSelects = closeAllCustomSelects;

// Global click handler to close dropdowns
document.addEventListener('click', () => {
  closeAllCustomSelects();
});

// Escape key to close open dropdowns
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    closeAllCustomSelects();
  }
});

// ==========================================================================
// TASKS & SCHEDULED REMINDERS MANAGER (Extracted to src/modules/tasks_scheduler.js)
// ==========================================================================
initTasksAndReminders({
  getSessionId: () => currentSessionId,
  setSessionId: (id) => { setCurrentSessionId(id); setPendingNewSession(false); },
  loadSessions: () => (typeof loadSessions === 'function' ? loadSessions() : null),
  sendMessage: () => (typeof sendMessage === 'function' ? sendMessage() : null),
});
