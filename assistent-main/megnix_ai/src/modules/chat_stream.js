/**
 * Core LLM Chat Stream Orchestrator & Command Execution Engine
 * Handles full LLM stream lifecycle, IPC listener bridges,
 * response interruption memory, command parsing, and live telemetry.
 * Extracted from main.js into a modular component.
 */

import {
  ensureMainChatAssistantMessage as ensureAssistantMsgHelper,
  appendMessage,
  appendMessageWithAttachments,
  getMainContentWrapper,
  createMainTextSegment,
  flushCurrentMainTextSegment,
  getActiveThinkingSegment,
  getOrCreateThinkingSegment,
  createThinkingSegment,
  setThinkingSegmentText,
  getMainThinkingIndicator,
  finishMainThinkingStatus,
  updateMainThinkingStatus,
  scrollToBottom,
  renderUserMessageActions,
  renderAssistantMessageActions,
  formatFileSize,
  getFileIcon,
  setAutoScrollEnabled,
  setCurrentAssistantMessage,
  getCurrentAssistantMessage
} from './chat_renderer.js';

import {
  renderMarkdown,
  applyThoughtStyling,
  safeHTML,
  escapeHtml,
  highlightCodeBlocks,
  renderPendingMermaidDiagrams,
  parseStreamThoughts,
  formatThinkingBody,
  updateThinkingSummaryText,
  summarizeThoughtOneLine
} from './markdown_renderer.js';

import {
  AppState,
  UI_STATE,
  UI_MODE
} from './state.js';

import {
  renderToolsGroupBlock,
  mapBlocksToIndustrialSections,
  showConfirmationCard,
  approveCommands,
  rejectCommands,
  getGeneratedDocumentMeta,
  appendGeneratedDocumentCard,
  pendingCommands,
  formatToolResultOutput
} from './tools_ui.js';

import {
  getAttachedFiles,
  clearAttachedFiles,
  showRequestUploadProgress,
  hideRequestUploadProgress,
  updateDeferredUploadProgress,
  generateFileTree,
  readFileAsText,
  readFileAsBase64
} from './file_attachments.js';

import {
  modelProviderMap,
  modelIdMap,
  getCurrentModel,
  getActiveModelSelection as registryGetActiveModelSelection,
  resolveSelectedModelId as registryResolveSelectedModelId
} from './model_registry.js';

import {
  renderBlock,
  renderBlocks
} from '../renderer.js';

import {
  currentSessionId,
  pendingNewSession,
  sessionStreamStates,
  markSessionItemStreaming,
  getCurrentSessionId,
  setCurrentSessionId,
  setPendingNewSession,
  loadSessions
} from './chat_sessions.js';

import {
  isWebSearchEnabled,
  getSearchMode,
  performWebSearch
} from './web_search.js';

import { ProcessManager } from './process_manager.js';
import { getFullContext } from './device_context.js';
import { isListening, stopStandardVoiceInput } from './audio_stt.js';
import { speak, stopActiveTtsPlayback, speakWithActiveTtsEngine, getSpeakableMessageText } from './audio_tts.js';
import { logRecentActivity } from './welcome_dashboard.js';
import { processMemoryUpdates } from './memory_manager.js';
import { ensureMermaid, ensureHighlightJs } from './lazy_loader.js';
import {
  isLiveMode,
  setLiveCurrentResponse,
  updateAgentActivity,
  handleToolStartForWorkflow,
  appendLiveConsoleOutput,
  handleToolFinishForWorkflow,
  startLiveWorkflowStep,
  finishLiveWorkflowStep
} from './live_console.js';
import {
  selectedTerminalTargets,
  selectedEmailTargets,
  selectedAccountTargets,
  selectedContactTargets,
  clearSelectedMentionTargets,
  renderTerminalTargetChips
} from './mentions.js';

// Universal dynamic DOM Proxies (binds safely to elements even if evaluated before/after DOMContentLoaded)
const chatInput = new Proxy({}, {
  get(_, prop) {
    const el = (typeof document !== 'undefined' ? document.getElementById('chat-input') : null) || (typeof window !== 'undefined' ? window.chatInput : null);
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(_, prop, val) {
    const el = (typeof document !== 'undefined' ? document.getElementById('chat-input') : null) || (typeof window !== 'undefined' ? window.chatInput : null);
    if (el) el[prop] = val;
    return true;
  }
});

const actionBtn = new Proxy({}, {
  get(_, prop) {
    const el = (typeof document !== 'undefined' ? document.getElementById('action-btn') : null) || (typeof window !== 'undefined' ? window.actionBtn : null);
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(_, prop, val) {
    const el = (typeof document !== 'undefined' ? document.getElementById('action-btn') : null) || (typeof window !== 'undefined' ? window.actionBtn : null);
    if (el) el[prop] = val;
    return true;
  }
});

const welcomeScreen = new Proxy({}, {
  get(_, prop) {
    const el = (typeof document !== 'undefined' ? document.getElementById('welcome-screen') : null) || (typeof window !== 'undefined' ? window.welcomeScreen : null);
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(_, prop, val) {
    const el = (typeof document !== 'undefined' ? document.getElementById('welcome-screen') : null) || (typeof window !== 'undefined' ? window.welcomeScreen : null);
    if (el) el[prop] = val;
    return true;
  }
});

const chatHistory = new Proxy({}, {
  get(_, prop) {
    const el = (typeof document !== 'undefined' ? document.getElementById('chat-history') : null) || (typeof window !== 'undefined' ? window.chatHistory : null);
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(_, prop, val) {
    const el = (typeof document !== 'undefined' ? document.getElementById('chat-history') : null) || (typeof window !== 'undefined' ? window.chatHistory : null);
    if (el) el[prop] = val;
    return true;
  }
});

// Upstream state & dependency bridges
let isStreaming = false;
let streamDeps = {};
let rawAssistantResponse = '';
let lastInputWasVoice = false;

const getActiveSessionId = () => {
  if (typeof getCurrentSessionId === 'function') return getCurrentSessionId();
  if (typeof window !== 'undefined' && window.currentSessionId) return window.currentSessionId;
  return currentSessionId || 'default';
};

const setStreamingState = (s) => {
  isStreaming = Boolean(s);
  if (typeof window !== 'undefined') window.isStreaming = isStreaming;
  if (!isStreaming && typeof document !== 'undefined') {
    document.querySelectorAll('.message-wrapper.streaming').forEach(el => el.classList.remove('streaming'));
  }
  if (streamDeps.setStreamingState) return streamDeps.setStreamingState(s);
  if (typeof window !== 'undefined' && typeof window.setStreamingState === 'function') {
    return window.setStreamingState(s);
  }
  return null;
};
const resolveSelectedModelId = (...args) => (streamDeps.resolveSelectedModelId ? streamDeps.resolveSelectedModelId(...args) : (typeof window !== 'undefined' && typeof window.resolveSelectedModelId === 'function' ? window.resolveSelectedModelId(...args) : (registryResolveSelectedModelId ? registryResolveSelectedModelId(...args) : (args[0] || ''))));
const getActiveModelSelection = () => (streamDeps.getActiveModelSelection ? streamDeps.getActiveModelSelection() : (typeof window !== 'undefined' && typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : (registryGetActiveModelSelection ? registryGetActiveModelSelection() : { modelId: resolveSelectedModelId(), provider: null, key: '' })));
const ensureChatRequestReady = (...args) => (streamDeps.ensureChatRequestReady ? streamDeps.ensureChatRequestReady(...args) : (typeof window.ensureChatRequestReady === 'function' ? window.ensureChatRequestReady(...args) : Promise.resolve('default')));
const updateActionButtonForInput = () => (streamDeps.updateActionButtonForInput ? streamDeps.updateActionButtonForInput() : (typeof window.updateActionButtonForInput === 'function' ? window.updateActionButtonForInput() : null));

let caStopRequested = false;
let caCancelledByUser = false;
const updateCAComposerState = () => (typeof window.updateCAComposerState === 'function' ? window.updateCAComposerState() : null);
let caRawAssistantResponse = '';
const currentSpeakingButton = null;
const currentLocation = typeof window !== 'undefined' ? window.currentLocation : null;
const isConsoleMuted = typeof window !== 'undefined' ? Boolean(window.isConsoleMuted) : false;
const initLiveWorkflow = () => (typeof window.initLiveWorkflow === 'function' ? window.initLiveWorkflow() : null);

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[CHAT_STREAM] Tauri invoke is not available'));
};

const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};

// Stream Lifecycle State
let currentAssistantMessage = null;
function setAssistantMessage(val) {
  currentAssistantMessage = val;
  setCurrentAssistantMessage(val);
  return val;
}
let lastRenderedLength = 0;
let firstTokenReceived = false;
let currentTextChunk = '';
let currentQuerySessionId = null;

const interruptedMainMessages = new Map();

export function getIsStreaming() {
  return isStreaming;
}

export function setIsStreaming(v) {
  isStreaming = Boolean(v);
  if (typeof window !== 'undefined') window.isStreaming = isStreaming;
}

export function getExecutionTargetName(payload, fallback = 'Action') {
  if (!payload) return fallback;
  const data = payload.data || payload.args || payload.arguments || {};
  const args = payload.args || payload.arguments || payload.data || {};

  if (args.command || args.cmd) {
    return args.command || args.cmd;
  } else if (args.path || args.file_path || data.path) {
    const path = args.path || args.file_path || data.path;
    const actionName = payload?.name || payload?.command_name || '';
    if (actionName.includes('read')) {
      return 'Analyzed ' + path;
    } else if (actionName.includes('write') || actionName.includes('create')) {
      return 'Modified ' + path;
    } else {
      return actionName.replace(/[^a-zA-Z]/g, ' ') + ' ' + path;
    }
  }

  const candidates = [
    payload?.display_name,
    payload?.target,
    data?.display_name,
    data?.title,
    data?.name,
    data?.path,
    data?.url,
    payload?.command_name,
    payload?.command
  ];

  const chosen = candidates.find((value) => value && typeof value === 'string');
  return chosen || fallback;
}

// ----------------------------------------------------
// EXTRACTED STOP HANDLERS
// ----------------------------------------------------
// Stop the current AI response
function stopResponse() {
  const isBusy = isStreaming || ProcessManager.activeUuid || (typeof AppState !== 'undefined' && AppState.state !== UI_STATE.IDLE && AppState.state !== UI_STATE.READY);
  if (!isBusy) return;
  console.log('[CHAT] User requested stop');

  // Trigger cancellation in the backend
  ipcInvoke('stop_stream').catch((e) => {
    console.error('[CHAT] Failed to cancel stream on backend:', e);
  });

  // Transition to PENDING_STOP immediately (atomic lock) if not already IDLE/READY
  if (AppState.state !== UI_STATE.IDLE && AppState.state !== UI_STATE.READY) {
    try {
      AppState.transition(UI_STATE.PENDING_STOP);
    } catch (e) {
      console.error('[AppState] Failed to transition to PENDING_STOP:', e.message);
    }
  }

  // Mark as stopped - stream listener will ignore further events
  setStreamingState(false);
  finishMainThinkingStatus();

  // Authoritative Kill: Request backend to terminate process
  if (ProcessManager.activeUuid) {
    ProcessManager.requestKill();
  } else {
    // If no active process, transition to IDLE after a short delay
    setTimeout(() => {
      AppState.forceState(UI_STATE.IDLE, { stoppedByUser: true });
    }, 300);
  }

  // UI components that previously used currentJob have been removed

  // Finalize the current message as-is
  if (currentAssistantMessage) {
    preserveInterruptedMainMessage();
    const text = currentAssistantMessage.textContent;
    if (text.trim().length === 0) {
      currentAssistantMessage.textContent = '(Response stopped)';
    }
    const msgDiv = currentAssistantMessage;
    ipcInvoke("get_last_message_id", { sessionId: currentSessionId })
      .then(msgId => {
        renderAssistantMessageActions(msgId, "stopped", msgDiv);
      })
      .catch(err => {
        console.error("Failed to get last message ID for stopped message:", err);
      });
  }

  // Reset state
  rawAssistantResponse = '';
  lastRenderedLength = 0;
  setAssistantMessage(null);
}

// Unified interruption handler (Stops Response + Stops Speech + Clears Blocks)
function stopAllAIActivity() {
  console.log('[CONTROL] Interruption: Stopping all AI activity');

  // 1. Stop Main Chat Response
  if (isStreaming) {
    stopResponse();
  }

  // 2. Stop Character AI Response (if active)
  if (window.caIsStreaming && typeof window.stopCharacterAI === 'function') {
    window.stopCharacterAI();
  }

  // 3. Stop Active Speech (using the same logic as UI button toggle)
  if (currentSpeakingButton) {
    const btn = currentSpeakingButton;
    // speak() handles cleanup when called on a 'speaking' button
    speak('', btn);
  } else {
    // Hard cancel just in case
    stopActiveTtsPlayback().catch(() => { });
  }

  // 4. Immediate Unblock and Buffer Clearing
  blockedPhrases = [];
  rawAssistantResponse = '';
  caRawAssistantResponse = '';
  if (typeof setLiveCurrentResponse === 'function') {
    setLiveCurrentResponse('');
  } else if (typeof window !== 'undefined' && 'liveCurrentResponse' in window) {
    window.liveCurrentResponse = '';
  }
  console.log('[CONTROL] Blocked phrases and response buffers cleared');
}



// ----------------------------------------------------
// EXTRACTED STREAM & EXECUTION CORE
// ----------------------------------------------------
function getInterruptedMainMessages(sessionId) {
  return interruptedMainMessages.get(sessionId) || [];
}

function storeInterruptedMainMessage(sessionId, content) {
  if (!sessionId || !content) return;
  const entries = interruptedMainMessages.get(sessionId) || [];
  entries.push({ role: 'assistant', content });
  interruptedMainMessages.set(sessionId, entries);
}

function buildMainInterruptedContent() {
  const sanitizedBuffer = rawAssistantResponse.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
  const blocks = extractCompleteBlocks(sanitizedBuffer);
  if (blocks.length > 0) {
    return JSON.stringify(blocks);
  }

  const fallbackText = currentAssistantMessage?.textContent?.trim() || '';
  if (!fallbackText || fallbackText === '(Response stopped)' || /generating structural payload/i.test(fallbackText)) {
    return '';
  }
  return fallbackText;
}

function preserveInterruptedMainMessage() {
  const partialContent = buildMainInterruptedContent();
  if (!partialContent) return;
  storeInterruptedMainMessage(currentSessionId || 'default', partialContent);
}

// formatToolResultOutput & renderToolsGroupBlock extracted to src/modules/tools_ui.js

// displayMessages, appendMessage, actions extracted to src/modules/chat_renderer.js

function sanitizeExecutionFeedback(text) {
  if (!text) return '';

  let clean = String(text);
  clean = clean.replace(/\{[\s\S]*?\}/g, '');
  clean = clean.replace(/\((?:method|path|status|exit code|code|pid|verification|command|shell)[\s\S]*?\)/gi, '');
  clean = clean.replace(/\b(?:method|path|status|exit code|code|pid|verification|command|shell)\s*:\s*[^,.)\n]+[,.)]?/gi, '');
  clean = clean.replace(/Command Output:\s*/gi, '');
  clean = clean.replace(/Execution Result:\s*/gi, '');
  clean = clean.replace(/\s+/g, ' ').trim();

  return clean;
}

async function triggerExecutionConfirmation(result) {
  let name = getExecutionTargetName(result, 'the requested item');
  let outputText = result.output || (result.result ? JSON.stringify(result.result) : '') || (result.data ? JSON.stringify(result.data) : '');
  let feedbackText = result.success
    ? (outputText ? `Command '${name}' output:\n${outputText}` : `${name} finished successfully.`)
    : `${name} could not be executed. ${result.error || 'No detailed error was returned.'}`;

  console.log('[FEEDBACK] Triggering LLM confirmation for execution completion');

  // Wait a small amount to let UI settle
  setTimeout(async () => {
    // If user has already triggered something else, abort
    if (isStreaming) {
      console.log('[FEEDBACK] Aborting confirmation echo because a new stream started');
      return;
    }

    try {
      AppState.forceState(UI_STATE.THINKING);
    } catch (e) {
      console.warn('Could not force thinking state', e);
    }

    setStreamingState(true);
    firstTokenReceived = false;

    // Aggressively sweep the DOM and hide all system execution trackers
    // so the chat history looks clean when the LLM starts giving its natural confirmation.
    document.querySelectorAll('.system-execution-result, .system-execution-verifying').forEach(el => {
      const wrap = el.closest('.message-wrapper');
      if (wrap) {
        wrap.style.display = 'none';
      }
    });

    setAssistantMessage(appendMessage("assistant", ""));
    updateMainThinkingStatus("Thinking");

    try {
      const contextPrefix = `[System Context: The requested action has finished.\n\nExecution Result Data:\n---\n${feedbackText}\n---\n\nINSTRUCTION FOR AI:\nAnalyze the output and data above and provide a clear, natural, and comprehensive summary answering the user's request with all relevant findings, metrics, and details.]\n\n`;

      const messageObj = {
        role: "user", // Passed as user role so the LLM processes it as the latest input instruction
        content: contextPrefix,
        images: null
      };

      // Route to backend
      currentQuerySessionId = crypto.randomUUID();
      const activeSel = getActiveModelSelection();
      await ipcInvoke("chat", {
        model: activeSel.modelId,
        provider: activeSel.provider,
        messages: [messageObj],
        location: currentLocation,
        characterPrompt: null,
        querySessionId: currentQuerySessionId,
        sessionId: currentSessionId
      });

      await loadSessions();
    } catch (error) {
      console.error("Execution confirmation chat error:", error);
      currentAssistantMessage.textContent = "Error during confirmation: " + error;
      setStreamingState(false);
    }
  }, 400);
}

const BLOCK_CLASSIFIER_PROMPT = `You are a strict routing classifier for a Desktop AI Assistant. Reply with ONLY "yes" or "no".
Does the following user prompt REQUIRE you to generate rich structural UI blocks like:
- Code, scripts, or programming snippets (HTML, CSS, JS, Python, Rust, etc.)
- UI designs, structural layouts, mockups, or user interfaces
- Complex front-end application architecture

CRITICAL EXCLUSIONS: If the prompt is asking you to perform ANY automation (controlling the OS, managing windows, running network actions, opening browsers, writing files, executing powershell/bash/python scripts, interacting with the clipboard, simulating mouse/keyboard combos, shutting down, sleeping, or elevating privileges), you MUST reply "no" because the native Rust backend engine handles those completely!
CRITICAL EXCLUSION 2 (!IMPORTANT): If the user asks for a flowchart, image, picture, diagram, or chart naturally, reply "no" because the native backend 'generate_image' action processes these!
If the user's intent is to EXECUTE a sequence on their system rather than write code for them to copy, reply "no".
If they specifically ask for code to copy, reply "yes".
Prompt: "{{PROMPT}}"`;

let streamBuffer = '';
let streamRenderedCount = 0;

// Helper to extract JSON blocks incrementally
function extractCompleteBlocks(buffer) {
  const blocks = [];
  let depth = 0;
  let start = -1;
  let inString = false;
  let escape = false;

  for (let i = 0; i < buffer.length; i++) {
    const ch = buffer[i];

    if (escape) { escape = false; continue; }
    if (ch === '\\' && inString) { escape = true; continue; }
    if (ch === '"') { inString = !inString; continue; }
    if (inString) continue;

    if (ch === '{') {
      if (depth === 0) start = i;
      depth++;
    } else if (ch === '}') {
      depth--;
      if (depth === 0 && start !== -1) {
        try {
          const obj = JSON.parse(buffer.slice(start, i + 1));
          if (obj.type) blocks.push(obj);
        } catch (_) { }
        start = -1;
      }
    }
  }
  return blocks;
}

let blocksStreamingTarget = null;
let rawStreamViewer = null;

// Global streaming feedback for blocks
listen("llm_chunk", (event) => {
  if (blocksStreamingTarget && event.payload) {
    streamBuffer += event.payload;

    // Automatically strip rogue markdown wrappers for strict LLMs
    // This allows the raw brace parser to function even if the AI disobeys instructions
    let sanitizedBuffer = streamBuffer.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
    const blocks = extractCompleteBlocks(sanitizedBuffer);

    // Dynamic UI Progress sniffer
    if (currentAssistantMessage) {
      let thinkingEl = getMainThinkingIndicator();
      if (thinkingEl) {
        // Find the most recently completed block's type to show as status
        if (blocks.length > 0) {
          const latestType = blocks[blocks.length - 1].type;
          if (!thinkingEl._hasBlockType) {
            thinkingEl._hasBlockType = true;
            thinkingEl.textContent = `Generated ${latestType}...`;
          }
        } else if (streamBuffer.length > 10) {
          // Do not clear the animation interval! Instead, just update the text and ensure CSS dots remain.
          if (!thinkingEl.textContent.startsWith("Writing")) {
            thinkingEl.textContent = "Writing...";
          }
        }

        // Developer Stream UI removed by user request.
      }
    }

        try {
      for (let i = streamRenderedCount; i < blocks.length; i++) {
        const el = renderBlock(blocks[i]);
        if (el) {
          blocksStreamingTarget.appendChild(el);
        }
        streamRenderedCount++;
      }
      scrollToBottom();
    } catch (err) {
      console.error('[BLOCKS] Render error:', err);
    }
  }
});

listen("llm_done", (event) => {
  if (currentAssistantMessage && event.payload) {
    try {
      // Keep the thinking indicator attached to the finished message.
      let thinkingEl = getMainThinkingIndicator();
      if (thinkingEl) {
        finishMainThinkingStatus();
      }

      const cleaned = event.payload
        .replace(/^```json\s*/i, '')
        .replace(/```$/i, '')
        .trim();
      const full = JSON.parse(cleaned);

            try {
        const textEl = getMainContentWrapper()?.querySelector('.message-text') || createMainTextSegment();
        if (textEl) {
          textEl.innerHTML = '<div class="content-bubble"></div>';
          const bubbleTarget = textEl.querySelector('.content-bubble');
          const safeBlocks = Array.isArray(full) ? full : (full.blocks || []);
          renderBlocks(safeBlocks, bubbleTarget);
        }
        scrollToBottom();
      } catch (e) {
        console.error("Render failed", e);
        const textEl = getMainContentWrapper()?.querySelector('.message-text') || createMainTextSegment();
        if (textEl) textEl.textContent = "[Renderer Error]";
      }
    } catch (_) {
      // Fallback to raw text if it wasn't valid structural JSON after all
      const textEl = getMainContentWrapper()?.querySelector('.message-text') || createMainTextSegment();
      if (textEl) textEl.textContent = event.payload;
    }
  }

  // Reset Stream State Tracker
  streamBuffer = '';
  streamRenderedCount = 0;
  setStreamingState(false);
});

let isSendingMessage = false;

async function sendMessage() {
  if (isSendingMessage) return;
  setAutoScrollEnabled(true);
  if (isListening) {
    stopStandardVoiceInput();
  }
  let content = chatInput.value.trim();
  if (!content && window.attachedFiles.length === 0) return;

  isSendingMessage = true;
  try {

  // Extract skill name if query starts with /skill_name
  let skillName = null;
  let queryText = content;
  if (content.startsWith('/')) {
    const match = content.match(/^\/([a-zA-Z0-9_-]+)(?:\s+([\s\S]*))?$/);
    if (match) {
      skillName = match[1];
      queryText = (match[2] || '').trim();
    }
  }

  // If there are active background ingests, block and defer send
  const hasActiveIngests = window.activeIngests && window.activeIngests.size > 0;
  if (hasActiveIngests) {
    window.pendingSend = { content, originalContent: content, isExecuting: !AppState.canStartJob() };
    chatInput.disabled = true;
    actionBtn.disabled = true;
    showRequestUploadProgress(0);
    updateDeferredUploadProgress();
    return;
  }

  // Log to recent activity
  if (content && typeof logRecentActivity === 'function') {
    const cleanLabel = content.length > 25 ? content.substring(0, 25) + '...' : content;
    logRecentActivity(`✓ "${cleanLabel}" initiated`);
  }

  chatInput.value = "";
  chatInput.style.height = "auto";

  // Store original content immediately for UI display
  const originalContent = content;
  const shouldDeferUpload = (window.attachedFiles.length > 0);

  // Ensure chat history view is active and welcome screen is hidden
  const welcomeScreenEl = document.getElementById("welcome-screen");
  const chatHistoryEl = document.getElementById("chat-history");
  if (welcomeScreenEl) welcomeScreenEl.style.display = "none";
  if (chatHistoryEl) {
    chatHistoryEl.style.display = "flex";
    chatHistoryEl.classList.add("active");
  }

  // Handles Temporary Session Creation ON DEMAND
  let currentSid = getActiveSessionId();
  if (pendingNewSession || !currentSid || currentSid === 'default') {
    try {
      console.log('[SESSION] Ensuring real session for chat...');
      const newSessionId = await ipcInvoke("new_chat");
      if (newSessionId && String(newSessionId).trim()) {
        setCurrentSessionId(newSessionId);
        setPendingNewSession(false);
        await loadSessions(); // Refresh sidebar to show new session
      }
    } catch (e) {
      console.warn('[SESSION] Deferred session creation warning:', e);
    }
  }

  let activeSelection;
  try {
    await ensureChatRequestReady();
    activeSelection = getActiveModelSelection();
  } catch (e) {
    console.warn('[CHAT] ensureChatRequestReady non-blocking warning:', e);
    activeSelection = getActiveModelSelection();
  }

  const selectedModelId = (activeSelection && activeSelection.modelId && String(activeSelection.modelId).trim())
    ? activeSelection.modelId
    : 'default';
  const selectedProvider = (activeSelection && activeSelection.provider) ? activeSelection.provider : null;

  // SECURITY: Concurrency Guard (Modified for non-blocking interrupt loop)
  const isExecuting = !AppState.canStartJob();
  if (isExecuting) {
    console.log('[CHAT] Active command execution detected. Interrupting current process and initiating user intervention.');
    if (ProcessManager.activeUuid) {
      try {
        await stopResponse();
      } catch (e) {
        console.error('[CHAT] Interruption of active process failed:', e);
      }
    }
    // Force transition directly to THINKING
    await AppState.forceState(UI_STATE.THINKING);
  } else {
    // Transition to THINKING state normally
    try {
      await AppState.transition(UI_STATE.THINKING);
    } catch (e) {
      console.warn('[AppState] Could not transition to THINKING, forcing state:', e.message);
      await AppState.forceState(UI_STATE.THINKING);
    }
  }

  // Get character prompt if a character is active (for main chat integration)
  // Returns null if no character is active or if in Character AI panel
  function getActiveCharacterPrompt() {
    // Only return a prompt if we're NOT in the Character AI panel
    // and there's an active character set for the main chat
    // For now, return null as we don't want character behavior in main chat by default
    return null;
  }



  // Separate images, text files, and other files
  try {
    let images = [];           // Base64 for API
    let imageDataUrls = [];    // Full data URLs for display
    let fileCards = [];        // File info for display cards

    // Store original content for UI display to prevent System Instruction leak
    // (originalContent is already captured at the start of sendMessage)
    let textContent = content;
    if (skillName) {
      try {
        const skillContent = await ipcInvoke("get_skill_content", { name: skillName });
        if (skillContent) {
          textContent = `[System Context: Skill Loaded - Name: ${skillName}\nContent:\n${skillContent}]\n\n${queryText}`;
        }
      } catch (e) {
        console.warn(`[SKILL] Failed to load skill '${skillName}', sending as raw text:`, e);
      }
    }

    // BULK FILE HANDLING - for thousands of files
    const MAX_FILES_FULL_CONTENT = 50;  // Only read full content for first 50 files
    const MAX_CONTENT_LENGTH = 100000;  // 100KB max total content
    let totalContentLength = 0;

    if (window.attachedFiles.length > 0) {
      // For large uploads (>100 files), create a file tree summary first
      if (window.attachedFiles.length > 100) {
        const fileTree = generateFileTree(window.attachedFiles);
        textContent += `\n\n📁 **Uploaded ${window.attachedFiles.length} files:**\n${fileTree}`;
        fileCards.push({
          name: `${window.attachedFiles.length} files uploaded`,
          type: 'folder',
          content: fileTree,
          size: formatFileSize(window.attachedFiles.reduce((sum, f) => sum + f.size, 0))
        });
      }

      let pathsToProcess = [];
      for (const file of window.attachedFiles) {
        if (file.type.startsWith('image/')) {
          // Only process first 10 images
          if (images.length < 10) {
            const base64 = await readFileAsBase64(file);
            images.push(base64);
            imageDataUrls.push(`data:${file.type};base64,${base64}`);
          }
        } else if (file.markdown || (file.images && file.images.length > 0)) {
          // Use the pre-ingested content!
          const ext = file.name.split('.').pop().toLowerCase();

          if (file.images && file.images.length > 0) {
            images.push(...file.images);
          }

          if (file.markdown) {
            let cleanContent = file.markdown;
            if (cleanContent.startsWith("### [Audio Transcript]\n\n")) {
              cleanContent = cleanContent.substring("### [Audio Transcript]\n\n".length);
            } else if (cleanContent.startsWith("### [Video Timeline & Analysis Guidance]\n\n")) {
              cleanContent = cleanContent.substring("### [Video Timeline & Analysis Guidance]\n\n".length);
            } else if (cleanContent.startsWith("### [Video Timeline & Understanding]\n\n")) {
              cleanContent = cleanContent.substring("### [Video Timeline & Understanding]\n\n".length);
            }
            if (cleanContent === "*No speech detected or transcribed.*") {
              cleanContent = "No speech detected or transcribed.";
            }

            fileCards.push({
              name: file.name,
              type: ext,
              content: cleanContent,
              size: formatFileSize(file.size)
            });
            textContent += `\n\n${file.markdown}`;
          } else {
            fileCards.push({
              name: file.name,
              type: ext,
              size: formatFileSize(file.size)
            });
          }
        } else if (file.path) {
          pathsToProcess.push(file.originalPath || file.path);
          const ext = file.name.split('.').pop().toLowerCase();
          fileCards.push({ name: file.name, type: ext, size: formatFileSize(file.size) });
        } else {
          // Fallback for non-image files without path (read client-side as text if possible)
          const ext = file.name.split('.').pop().toLowerCase();
          try {
            const text = await readFileAsText(file);
            fileCards.push({ name: file.name, type: ext, content: text, size: formatFileSize(file.size) });
            textContent += `\n\n--- ${file.name} ---\n${text}`;
          } catch (e) {
            fileCards.push({ name: file.name, type: 'error', error: 'Could not read file' });
          }
        }
      }

      if (pathsToProcess.length > 0) {
        try {
          if (typeof showToast === 'function') {
            showToast(`Ingesting ${pathsToProcess.length} attachment(s) on server...`, 'info');
          }

          const result = await ipcInvoke("process_attached_files", {
            paths: pathsToProcess,
            model: selectedModelId,
            provider: selectedProvider
          });

          if (result) {
            if (result.markdown) {
              textContent += `\n\n${result.markdown}`;
            }
            if (result.images && result.images.length > 0) {
              images.push(...result.images);
            }
          }
          if (result && result.warnings && result.warnings.length > 0) {
            if (typeof showToast === 'function') {
              showToast(`Ingest warnings: ${result.warnings.join(', ')}`, 'warning');
            }
          }
        } catch (err) {
          console.error("Failed to ingest attachments on server:", err);
          if (typeof showToast === 'function') {
            showToast(`Attachment ingestion failed: ${err}`, 'error');
          }
        }
      }

      // Clear attachments if Gemini
      if (!shouldDeferUpload) {
        window.attachedFiles = [];
        window.attachmentPreview.innerHTML = '';
      }
    }



    if (shouldDeferUpload) {
      chatInput.disabled = true;
      actionBtn.disabled = true;
      showRequestUploadProgress(0);

      const progressEl = document.getElementById('request-upload-progress');
      if (progressEl) {
        const labelEl = progressEl.querySelector('span');
        if (labelEl) labelEl.textContent = 'Sending message to AI...';
        const barContainer = progressEl.querySelector('div:nth-child(2)');
        if (barContainer) barContainer.style.display = 'none';
      }

      window.pendingUploadMessage = {
        originalContent,
        imageDataUrls,
        fileCards,
        isExecuting
      };
    } else {
      // Display message with images and files in UI
      // distinct from the content sent to LLM (which may have system instructions appended)
      const userMsgNode = appendMessageWithAttachments("user", originalContent, imageDataUrls, fileCards);
      if (isExecuting && userMsgNode) {
        const badge = document.createElement('span');
        badge.className = 'badge-ai-generated';
        badge.style.background = 'linear-gradient(135deg, #ef4444, #f59e0b)';
        badge.style.boxShadow = '0 0 8px rgba(239, 68, 68, 0.6)';
        badge.style.marginLeft = '8px';
        badge.style.animation = 'pulse-glow 1.5s infinite';
        badge.style.verticalAlign = 'middle';
        badge.textContent = 'INTERRUPT';

        const textSpan = userMsgNode.querySelector('span') || userMsgNode;
        if (textSpan) {
          textSpan.appendChild(badge);
        }
      }
      chatInput.value = "";
      chatInput.style.height = "auto";

      // Set streaming state BEFORE creating assistant message
      setStreamingState(true);
      window._currentActionSignatures = new Set(); // Prevent duplicate executions
      blocksStreamingTarget = null; // CRITICAL FIX: Reset the blocks payload target for new messages so standard chat isn't permanently muted
      firstTokenReceived = false; // Reset for new message
      rawAssistantResponse = '';
      lastRenderedLength = 0;
      streamBuffer = '';
      streamRenderedCount = 0;
      blockedPhrases = [];
      setAssistantMessage(appendMessage("assistant", "", { hideTts: true }));
      setAutoScrollEnabled(true);
      scrollToBottom();

      updateMainThinkingStatus("Thinking");
    }

    // Deactivate mic after sending in main chat (unless in live mode)
    if (isListening) {
      stopStandardVoiceInput();
    }
    let dynamicStatusResolved = false;

    const thoughtInterval = setInterval(() => {
      const searchStep = (typeof window !== 'undefined' && window.latestWebSearchStep) || '';
      if (searchStep) {
        updateMainThinkingStatus(searchStep);
        return;
      }
    }, 1200);
    const thinkingEl = getMainThinkingIndicator();
    if (thinkingEl) thinkingEl._thoughtInterval = thoughtInterval;

    // (try statement moved to beginning of function)
    // Get current context (date/time + location) for awareness
    const contextInfo = getFullContext();
    const contextPrefix = contextInfo ? `[System Context: ${contextInfo}]\n\n` : '';

    // ============================================================
    // NOTE: Web search is now AUTOMATIC in backend
    // The backend chat() command auto-detects if web search is needed
    // based on query content (time-dependent, current events, etc.)
    // The 🌐 toggle is kept as a FORCE override (future use)
    // ============================================================

    // Reliability-first: keep standard chat on the backend `chat` pipeline.
    // The `ask_llm_stream` diversion bypasses command execution and has been
    // causing the UI to miss streamed replies.
    const messageObj = {
      role: "user",
      content: contextPrefix + textContent,
      images: images.length > 0 ? images : null
    };

    currentQuerySessionId = crypto.randomUUID();
    await ipcInvoke("chat", {
      model: selectedModelId,
      provider: selectedProvider,  // Guaranteed to match selected model
      messages: [messageObj],
      location: currentLocation,
      characterPrompt: getActiveCharacterPrompt(),
      terminalTargets: selectedTerminalTargets,
      emailTargets: selectedEmailTargets,
      accountTargets: selectedAccountTargets,
      contactTargets: selectedContactTargets,
      querySessionId: currentQuerySessionId,
      deepSearch: isWebSearchEnabled() && getSearchMode() === 'deep',
      researchMode: isWebSearchEnabled() && getSearchMode() === 'research',
      webSearchForced: isWebSearchEnabled(),
      sessionId: getActiveSessionId()
    });
    clearSelectedMentionTargets();
    renderTerminalTargetChips();

  } catch (error) {
    console.error("Chat error:", error);
    if (shouldDeferUpload) {
      chatInput.disabled = false;
      actionBtn.disabled = false;
      hideRequestUploadProgress();
      window.pendingUploadMessage = null;
    }
    if (typeof currentAssistantMessage !== 'undefined' && currentAssistantMessage) {
      currentAssistantMessage.textContent = "Error: " + error;
    } else if (typeof showToast === 'function') {
      showToast("Chat error: " + error, "error");
    }
    lastInputWasVoice = false;  // Reset on error too
    setStreamingState(false);
    if (AppState.state === UI_STATE.THINKING) {
      AppState.forceState(UI_STATE.IDLE);
    }
  }
  } finally {
    isSendingMessage = false;
  }
}

// File tree and file reader utilities extracted to src/modules/file_attachments.js

// Display file operation results in chat (directories, file contents)
function displayFileOpResult(result) {
  if (!result || !result.data) return;

  const data = result.data;
  const operation = result.operation;

  let formattedContent = '';

  // Format directory listing
  if (operation === 'list' && data.items) {
    const path = data.path || 'Unknown';
    formattedContent = `📁 **Directory: ${path}**\n\n`;

    if (data.items.length === 0) {
      formattedContent += '_Empty directory_';
    } else {
      // Group by type
      const folders = data.items.filter(i => i.is_dir);
      const files = data.items.filter(i => !i.is_dir);

      if (folders.length > 0) {
        formattedContent += '**Folders:**\n';
        folders.forEach(f => {
          formattedContent += `📂 ${f.name}\n`;
        });
        formattedContent += '\n';
      }

      if (files.length > 0) {
        formattedContent += '**Files:**\n';
        files.forEach(f => {
          const size = formatFileSize(f.size);
          formattedContent += `📄 ${f.name} (${size})\n`;
        });
      }

      formattedContent += `\n_${data.count} items total_`;
    }
  }

  // Format file content
  else if (operation === 'read' && data.content !== undefined) {
    const path = data.path || 'Unknown';
    const ext = path.split('.').pop().toLowerCase();
    formattedContent = `📄 **File: ${path}**\n\n\`\`\`${ext}\n${data.content}\n\`\`\``;
  }



  // Format search results
  else if (operation === 'search' && data.results) {
    formattedContent = `🔍 **Search: "${data.pattern}"**\n\n`;

    if (data.results.length === 0) {
      formattedContent += '_No results found_';
    } else {
      data.results.forEach(r => {
        const icon = r.is_dir ? '📂' : '📄';
        formattedContent += `${icon} ${r.path}\n`;
      });
      formattedContent += `\n_${data.count} matches found_`;
    }
  }

  // Format info
  else if (operation === 'info' && data.name) {
    formattedContent = `ℹ️ **Info: ${data.name}**\n\n`;
    formattedContent += `Type: ${data.is_dir ? 'Folder' : 'File'}\n`;
    formattedContent += `Size: ${formatFileSize(data.size)}\n`;
    if (data.modified) formattedContent += `Modified: ${data.modified}\n`;
    if (data.readonly) formattedContent += `Read-only: Yes\n`;
  }

  // Show in chat if we have content
  if (formattedContent) {
    const msgEl = appendMessage('assistant', formattedContent);
    if (msgEl) {
      msgEl.classList.add('file-op-result');
    }
  }
}

// Stream listeners - Improved for backend command processing
// PERF: Precompiled regex - avoids regex compilation on every call
const CMD_TAG_REGEX = /<cmd>[\s\S]*?<\/cmd>/g;
const CMD_JSON_BLOCK_REGEX = /```json\s*\{[\s\S]*?"commands"[\s\S]*?\}\s*```/g;
const CMD_BARE_JSON_REGEX = /\{\s*"commands"\s*:\s*\[[\s\S]*?\]\s*\}/g;

// Extract commands from text without executing them (Buffered Phase)
// (Removed extractCommands block as backend stream interceptor handles extraction natively)

// (Removed executeExtractedCommands as backend executes natively based on stream interception)

/**
 * Handles image generation asynchronously with UI placeholders.
 */
async function handleAsyncImageGeneration(cmd) {
  const args = cmd.args || cmd.arguments || {};
  const prompt = args.prompt || "Generated Image";

  // Create a placeholder message in chat
  const placeholderWrapper = document.createElement("div");
  placeholderWrapper.classList.add("message-wrapper", "assistant");

  const card = document.createElement("div");
  card.className = "message assistant image-gen-card";
  card.innerHTML = `
    <div class="image-gen-placeholder">
      <div class="image-gen-spinner"></div>
      <div class="image-gen-info">
        <div class="image-gen-status">Generating image...</div>
        <div class="image-gen-prompt">"${escapeHtml(prompt)}"</div>
      </div>
    </div>
  `;

  placeholderWrapper.appendChild(card);
  chatHistory.appendChild(placeholderWrapper);
  scrollToBottom();

  try {
    // Execute via backend image.generate
    const result = await ipcInvoke('execute_target', {
      target: 'image.generate',
      args: {
        prompt: args.prompt,
        width: args.width || 512,
        height: args.height || 512,
        steps: args.steps || 20
      }
    });

    if (result && result.status === 'success' && result.image_path) {
      console.log('[IMAGE_GEN] Success! Resolving path:', result.image_path);
      // Resolve path to local asset URL
      const assetUrl = window.__TAURI__.core.convertFileSrc(result.image_path);

      card.innerHTML = `
        <div class="image-gen-success">
          <img src="${assetUrl}" 
               alt="Generated Image" 
               class="chat-image" 
               title="Click to open original file">
          <div class="image-gen-meta">
            <span class="image-gen-label">Generated:</span>
            <span class="image-gen-prompt-text">${escapeHtml(prompt)}</span>
          </div>
        </div>
      `;
      const img = card.querySelector('.chat-image');
      if (img) {
        img.onclick = () => {
          window.__TAURI__.opener.open(result.image_path);
        };
      }
    } else {
      throw new Error(result?.error || 'Unknown generation error');
    }
  } catch (e) {
    console.error('[IMAGE_GEN] Async generation failed:', e);
    card.innerHTML = `
      <div class="image-gen-error">
        <div class="error-icon">⚠️</div>
        <div class="error-details">
          <strong>Image Generation Failed</strong>
          <span>${escapeHtml(e.message || 'The service might be offline or busy.')}</span>
        </div>
      </div>
    `;
  }

  scrollToBottom();
}

// Registry for pending command approvals (avoids inline JSON in onclick)
// pendingCommands imported from src/modules/tools_ui.js

// showConfirmationCard, approveCommands, rejectCommands extracted to src/modules/tools_ui.js

// Store full raw response for command extraction (declared at top of module)

// PERF: Adaptive stream render throttle state (~22fps cadence, 60-75% less CPU during fast token stream)
let pendingRender = false;
let pendingRenderTimer = null;
let lastRenderTime = 0;
let cachedActiveTextEl = null;

let pendingThinkingRender = false;
let pendingThinkingTimer = null;
let lastThinkingRenderTime = 0;
let cachedThinkingBody = null;

// PERF: Update coalescing (~30fps cadence, maintains responsive interaction during stream)
const STREAM_RENDER_CADENCE_MS = 33;

function splitStreamBlocks(text) {
  if (!text) return { completed: '', tail: '' };

  // If inside an open code block (odd number of ```), keep the open code block in tail
  const codeFences = (text.match(/```/g) || []).length;
  if (codeFences % 2 !== 0) {
    const lastFenceIdx = text.lastIndexOf('```');
    return {
      completed: text.substring(0, lastFenceIdx),
      tail: text.substring(lastFenceIdx)
    };
  }

  // Outside open code fence: committed blocks end at the last double newline
  const lastDoubleNewline = text.lastIndexOf('\n\n');
  if (lastDoubleNewline !== -1) {
    return {
      completed: text.substring(0, lastDoubleNewline + 2),
      tail: text.substring(lastDoubleNewline + 2)
    };
  }

  // Still in initial block/paragraph
  return {
    completed: '',
    tail: text
  };
}

function renderProgressiveStreamToElement(activeTextEl, segmentContent) {
  let committedEl = activeTextEl._streamCommittedEl;
  let tailEl = activeTextEl._streamTailEl;
  if (!committedEl || !committedEl.isConnected || committedEl.parentElement !== activeTextEl) {
    activeTextEl.innerHTML = '';
    committedEl = document.createElement('div');
    committedEl.className = 'stream-committed-blocks';
    tailEl = document.createElement('div');
    tailEl.className = 'stream-tail-block';
    activeTextEl.appendChild(committedEl);
    activeTextEl.appendChild(tailEl);
    activeTextEl._streamCommittedEl = committedEl;
    activeTextEl._streamTailEl = tailEl;
    activeTextEl._lastCommittedText = '';
  }

  const { completed, tail } = splitStreamBlocks(segmentContent);

  // 1. Only re-render committed blocks when a new block has actually closed
  if (completed && completed !== activeTextEl._lastCommittedText) {
    committedEl.innerHTML = renderMarkdown(completed);
    activeTextEl._lastCommittedText = completed;
  } else if (!completed && activeTextEl._lastCommittedText) {
    committedEl.innerHTML = '';
    activeTextEl._lastCommittedText = '';
  }

  // 2. Render only the lightweight trailing fragment with sanitized markdown
  if (tail) {
    tailEl.innerHTML = renderMarkdown(tail);
  } else {
    tailEl.innerHTML = '';
  }
}

function scheduleStreamRender() {
  if (pendingRender) return;
  pendingRender = true;

  const now = performance.now();
  const elapsed = now - lastRenderTime;
  const delay = elapsed >= STREAM_RENDER_CADENCE_MS ? 0 : (STREAM_RENDER_CADENCE_MS - elapsed);

  if (delay === 0) {
    requestAnimationFrame(flushStreamRender);
  } else {
    pendingRenderTimer = setTimeout(() => {
      pendingRenderTimer = null;
      requestAnimationFrame(flushStreamRender);
    }, delay);
  }
}

function flushStreamRender() {
  if (pendingRenderTimer) {
    clearTimeout(pendingRenderTimer);
    pendingRenderTimer = null;
  }
  pendingRender = false;
  lastRenderTime = performance.now();

  const latestParsed = parseStreamThoughts(window.currentTextChunk || "");
  const contentToRender = latestParsed.responseText;

  if (contentToRender && contentToRender.length > lastRenderedLength) {
    let streamDisplayContent = contentToRender.replace(/<cmd>[\s\S]*?<\/cmd>/gi, '');

    if (!blocksStreamingTarget) {
      let activeTextEl = cachedActiveTextEl;
      if (!activeTextEl || !activeTextEl.isConnected) {
        const contentWrapper = getMainContentWrapper();
        const textBlocks = contentWrapper ? contentWrapper.querySelectorAll('.message-text') : [];
        activeTextEl = textBlocks.length > 0 ? textBlocks[textBlocks.length - 1] : createMainTextSegment();
        cachedActiveTextEl = activeTextEl;
      }

      if (activeTextEl) {
        const startIndex = parseInt(activeTextEl.dataset.startIndex || "0", 10);
        let segmentContent = streamDisplayContent.substring(startIndex);

        // Auto-close open tag during stream to prevent breaking DOM
        const lastOpenTag = segmentContent.lastIndexOf('<');
        const lastCloseTag = segmentContent.lastIndexOf('>');
        if (lastOpenTag > lastCloseTag) {
          const tagContent = segmentContent.substring(lastOpenTag);
          if ((tagContent.match(/"/g) || []).length % 2 !== 0) {
            segmentContent += '">';
          } else if ((tagContent.match(/'/g) || []).length % 2 !== 0) {
            segmentContent += "'>";
          } else {
            segmentContent += '>';
          }
        }

        renderProgressiveStreamToElement(activeTextEl, segmentContent);
      }
    }

    lastRenderedLength = contentToRender.length;
    scrollToBottom();
  }
}

function scheduleThinkingRender() {
  if (pendingThinkingRender) return;
  pendingThinkingRender = true;

  const now = performance.now();
  const elapsed = now - lastThinkingRenderTime;
  const delay = elapsed >= STREAM_RENDER_CADENCE_MS ? 0 : (STREAM_RENDER_CADENCE_MS - elapsed);

  if (delay === 0) {
    requestAnimationFrame(flushThinkingRender);
  } else {
    pendingThinkingTimer = setTimeout(() => {
      pendingThinkingTimer = null;
      requestAnimationFrame(flushThinkingRender);
    }, delay);
  }
}

function flushThinkingRender() {
  if (pendingThinkingTimer) {
    clearTimeout(pendingThinkingTimer);
    pendingThinkingTimer = null;
  }
  pendingThinkingRender = false;
  lastThinkingRenderTime = performance.now();

  const currentThoughts = parseStreamThoughts(window.currentTextChunk || "");
  if (currentThoughts.thinkingText) {
    const activeSeg = getActiveThinkingSegment();
    let body = cachedThinkingBody;
    if (!body || !body.isConnected) {
      body = activeSeg ? activeSeg.querySelector('.thinking-body') : null;
      cachedThinkingBody = body;
    }
    if (body) {
      body.innerHTML = formatThinkingBody(currentThoughts.thinkingText);
      body.style.display = 'block';
    }
    const summary = activeSeg?.querySelector('.thinking-indicator');
    if (summary) {
      updateThinkingSummaryText(summary, summarizeThoughtOneLine(currentThoughts.thinkingText, 'Analyzing request'), true);
    }
  }
  scrollToBottom();
}

// Streaming thinking segments extracted to src/modules/chat_renderer.js

function ensureMainChatAssistantMessage() {
  const isLive = typeof window !== 'undefined' && window.isLiveMode;
  if ((currentAssistantMessage && currentAssistantMessage.isConnected) || isLive) return currentAssistantMessage;
  const existing = getCurrentAssistantMessage();
  if (existing && existing.isConnected) {
    currentAssistantMessage = existing;
    return existing;
  }
  const msg = appendMessage("assistant", "", { hideTts: true });
  setAssistantMessage(msg);
  if (msg?.parentElement) {
    msg.parentElement.classList.add('streaming');
  }
  return msg;
}


function handleRuntimeEvent(ev) {
  console.log("[EVENT BUS] Received Event:", ev);
  if (!ev || !ev.payload) return;

  const payload = ev.payload;

  if (payload.IntentResolved) {
    const { mode, skill, fingerprint } = payload.IntentResolved;
    updateMainThinkingStatus('Thinking');

    // Update Mode
    const modeEl = document.getElementById("cockpit-mode");
    if (modeEl) {
      modeEl.textContent = mode;
      modeEl.className = "cockpit-value " + mode.toLowerCase();
    }

    // Update Skill
    const skillEl = document.getElementById("cockpit-skill");
    if (skillEl) {
      const skillName = skill ? skill : "None";
      skillEl.textContent = skillName;
      skillEl.className = "cockpit-value " + skillName.toLowerCase();
    }

    // Update Fingerprint
    const fingerprintEl = document.getElementById("cockpit-fingerprint");
    if (fingerprintEl) {
      const shortFingerprint = fingerprint ? fingerprint.substring(0, 8) : "N/A";
      fingerprintEl.textContent = shortFingerprint;
      fingerprintEl.title = fingerprint;
    }

    // Update Cache Status
    const cacheEl = document.getElementById("cockpit-cache");
    if (cacheEl) {
      const prevFingerprint = window._lastSystemFingerprint;
      if (prevFingerprint && prevFingerprint === fingerprint) {
        cacheEl.textContent = "HIT (Static)";
        cacheEl.className = "cockpit-value hit";
      } else {
        cacheEl.textContent = "MISS (Cold)";
        cacheEl.className = "cockpit-value miss";
      }
      window._lastSystemFingerprint = fingerprint;
    }
  } else if (payload.ToolStarted) {
    const { name } = payload.ToolStarted;
    const thinkingEl = getMainThinkingIndicator();
    if (thinkingEl) {
      thinkingEl.textContent = `Executing: ${name}...`;
    }
    if (isLiveMode) {
      updateAgentActivity(name, true);
      handleToolStartForWorkflow(name);
      appendLiveConsoleOutput(`> Executing tool: ${name}...`, 'stdout');
    }
  } else if (payload.ToolFinished) {
    const { name, success } = payload.ToolFinished;
    const thinkingEl = getMainThinkingIndicator();
    if (thinkingEl) {
      thinkingEl.textContent = success ? `Finished: ${name}` : `Failed: ${name}`;
    }
    if (isLiveMode) {
      updateAgentActivity(name, false);
      handleToolFinishForWorkflow(name, success);
      appendLiveConsoleOutput(`> Tool finished: ${name} (${success ? 'Success' : 'Failed'})`, success ? 'stdout' : 'stderr');
    }
  } else if (payload.PlanCreated) {
    const { plan_id, step_count } = payload.PlanCreated;
    if (isLiveMode) {
      initLiveWorkflow(plan_id, step_count);
      appendLiveConsoleOutput(`> Generated multi-agent plan with ${step_count} steps.`, 'stdout');
    }
  } else if (payload.PlanStepStarted) {
    const { plan_id, step_id, description } = payload.PlanStepStarted;
    if (isLiveMode) {
      startLiveWorkflowStep(plan_id, step_id, description);
    }
  } else if (payload.PlanStepFinished) {
    const { plan_id, step_id, success, summary } = payload.PlanStepFinished;
    if (isLiveMode) {
      finishLiveWorkflowStep(plan_id, step_id, success, summary);
    }
  } else if (payload.TransactionCheckpoint) {
    const { tx_id, plan_id } = payload.TransactionCheckpoint;
    console.log("[TRANSACTION] Checkpoint recorded:", tx_id, "for plan:", plan_id);
    window._lastTurnTransactionId = tx_id;
    const target = currentAssistantMessage || getMainContentWrapper();
    if (target) {
      target.dataset.txId = tx_id;
      const wrapper = target.closest('.message-wrapper') || target.parentElement;
      if (wrapper) wrapper.dataset.txId = tx_id;
    }
  } else if (payload.SkillChanged) {
    const { from, to } = payload.SkillChanged;
    const skillEl = document.getElementById("cockpit-skill");
    if (skillEl) {
      const skillName = to ? to : "None";
      skillEl.textContent = skillName;
      skillEl.className = "cockpit-value " + skillName.toLowerCase();
    }
  }
}

listen("chat-response", (event) => {
  if (window.pendingUploadMessage) {
    const { originalContent, imageDataUrls, fileCards, isExecuting } = window.pendingUploadMessage;
    window.pendingUploadMessage = null;

    hideRequestUploadProgress();

    chatInput.value = "";
    chatInput.style.height = "auto";
    chatInput.disabled = false;
    actionBtn.disabled = false;
    window.attachedFiles = [];
    window.attachmentPreview.innerHTML = '';

    const userMsgNode = appendMessageWithAttachments("user", originalContent, imageDataUrls, fileCards);
    if (isExecuting && userMsgNode) {
      const badge = document.createElement('span');
      badge.className = 'badge-ai-generated';
      badge.style.background = 'linear-gradient(135deg, #ef4444, #f59e0b)';
      badge.style.boxShadow = '0 0 8px rgba(239, 68, 68, 0.6)';
      badge.style.marginLeft = '8px';
      badge.style.animation = 'pulse-glow 1.5s infinite';
      badge.style.verticalAlign = 'middle';
      badge.textContent = 'INTERRUPT';

      const textSpan = userMsgNode.querySelector('span') || userMsgNode;
      if (textSpan) {
        textSpan.appendChild(badge);
      }
    }

    setStreamingState(true);
    window._currentActionSignatures = new Set();
    blocksStreamingTarget = null;
    firstTokenReceived = false;
    rawAssistantResponse = '';
    lastRenderedLength = 0;
    streamBuffer = '';
    streamRenderedCount = 0;
        blockedPhrases = [];
    cachedActiveTextEl = null;
    cachedThinkingBody = null;
    lastRenderTime = 0;
    lastThinkingRenderTime = 0;
    const assistantMsg = appendMessage("assistant", "", { hideTts: true });
    setAssistantMessage(assistantMsg);
    if (assistantMsg?.parentElement) {
      assistantMsg.parentElement.classList.add('streaming');
    }

    updateMainThinkingStatus("Thinking");
  }

  const meta = getEventMetadata(event);
  const eventSessionId = meta.sessionId;
  const payloadData = meta.payload;
  const activeSid = getActiveSessionId();

  // If active session in frontend is 'default' or uninitialized, adopt the stream session ID immediately
  if ((!activeSid || activeSid === 'default') && eventSessionId && eventSessionId !== 'default') {
    setCurrentSessionId(eventSessionId);
    if (typeof window !== 'undefined') window.currentSessionId = eventSessionId;
  }

  const currentSid = getActiveSessionId();

  // Background stream isolation: only filter if active session is a real session AND event belongs to a different real session
  if (eventSessionId && currentSid && currentSid !== 'default' && eventSessionId !== currentSid && eventSessionId !== 'default') {
    let bgState = sessionStreamStates.get(eventSessionId);
    if (!bgState) {
      bgState = { text: '', inThinking: false, thinkingText: '', status: 'Thinking', isStreaming: true };
      sessionStreamStates.set(eventSessionId, bgState);
    }
    bgState.isStreaming = true;

    try {
      const parsed = typeof payloadData === 'string' ? JSON.parse(payloadData) : payloadData;
      if (parsed && typeof parsed === 'object') {
        if (parsed.Text !== undefined) {
          bgState.text += parsed.Text;
          bgState.inThinking = false;
        } else if (parsed.Status !== undefined) {
          bgState.status = parsed.Status;
        }
      }
    } catch (_) {
      if (typeof payloadData === 'string') bgState.text += payloadData;
    }
    markSessionItemStreaming(eventSessionId, true);
    return;
  }

  let chunk = payloadData;
  try {
    const parsed = typeof payloadData === 'string' ? JSON.parse(payloadData) : payloadData;
    if (parsed && typeof parsed === 'object') {
      if (parsed.Text !== undefined) {
        chunk = parsed.Text;
      } else if (parsed.Status !== undefined) {
        updateMainThinkingStatus(parsed.Status);
        return;
      } else if (parsed.Event !== undefined) {
        handleRuntimeEvent(parsed.Event);
        return;
      } else if (parsed.Error !== undefined) {
        chunk = parsed.Error;
      }
    }
  } catch (e) {
    // Fall back to raw string
  }

  // Self-heal the stream if the active message node was lost while the backend
  // kept streaming (e.g. after page refresh or session switch).
  if (!isStreaming || !currentAssistantMessage || !currentAssistantMessage.isConnected) {
    if (typeof chunk === 'string' && chunk.trim().length > 0) {
      setStreamingState(true);
      ensureMainChatAssistantMessage();
    } else {
      return;
    }
  }

  // Pre-emptive block: Add significant chunks to blockedPhrases before TTS
  if (chunk.trim().length > 2) {
    if (!blockedPhrases.includes(chunk.trim())) {
      blockedPhrases.push(chunk.trim());
      // Keep blocklist manageable but large enough for long responses
      if (blockedPhrases.length > 100) blockedPhrases.shift();
    }
  }

  // Accumulate raw response for command extraction later
  rawAssistantResponse += chunk;
  window.currentTextChunk = (window.currentTextChunk || "") + chunk;

  const parsedThoughts = parseStreamThoughts(window.currentTextChunk);

  if (parsedThoughts.inThinking) {
    // Keep thinking collapsed by default and show a concise 1-line summary
    const segment = getActiveThinkingSegment() || createThinkingSegment("Analyzing request");
    if (segment) {
      const summary = segment.querySelector('.thinking-indicator');
      if (summary) {
        summary.classList.remove('fade-out');
        updateThinkingSummaryText(summary, summarizeThoughtOneLine(parsedThoughts.thinkingText, 'Analyzing request'), true);
      }

      scheduleThinkingRender();
    }
  } else {
    // If we were just thinking, close it
    if (getActiveThinkingSegment() && parsedThoughts.thinkingText) {
      const activeSeg = getActiveThinkingSegment();
      const activeBody = activeSeg?.querySelector('.thinking-body');
      if (activeBody) {
        activeBody.innerHTML = formatThinkingBody(parsedThoughts.thinkingText);
      }
      finishMainThinkingStatus({ prepareNextText: true });
      lastRenderedLength = 0;
      firstTokenReceived = true;
      window.activeGalleryImages = null;
    }

    if (!firstTokenReceived && parsedThoughts.responseText) {
      firstTokenReceived = true;
      window.activeGalleryImages = null;
      if (!getMainContentWrapper()?.querySelector(':scope > .message-text')) {
        createMainTextSegment();
      }
    }

        // Render the response text (excluding thoughts) in message-text
    const activeTarget = currentAssistantMessage || getMainContentWrapper();
    if (activeTarget) {
      scheduleStreamRender();
    }
  }
});

function getEventMetadata(event) {
  if (!event) return { sessionId: null, querySessionId: null, payload: null };
  if (event.sessionId !== undefined || event.querySessionId !== undefined) {
    return {
      sessionId: event.sessionId,
      querySessionId: event.querySessionId,
      payload: event.payload
    };
  }
  if (event._rawWrapper) {
    return {
      sessionId: event._rawWrapper.session_id || null,
      querySessionId: event._rawWrapper.query_session_id || null,
      payload: event._rawWrapper.payload !== undefined ? event._rawWrapper.payload : event.payload
    };
  }

  let raw = event.payload;
  if (typeof raw === 'string') {
    try {
      raw = JSON.parse(raw);
    } catch (_) {}
  }
  let sessionId = null;
  let querySessionId = null;
  let payload = raw;

  if (raw && typeof raw === 'object') {
    if ('session_id' in raw || 'query_session_id' in raw) {
      sessionId = raw.session_id || null;
      querySessionId = raw.query_session_id || null;
      payload = raw.payload !== undefined ? raw.payload : raw;
    }
  }

  // Handle nested stringified payload if emitted as JSON
  if (typeof payload === 'string') {
    try {
      const nested = JSON.parse(payload);
      if (nested && typeof nested === 'object' && ('session_id' in nested || 'payload' in nested)) {
        if (!sessionId && nested.session_id) sessionId = nested.session_id;
        if (!querySessionId && nested.query_session_id) querySessionId = nested.query_session_id;
        if (nested.payload !== undefined) payload = nested.payload;
      }
    } catch (_) {}
  }

  return { sessionId, querySessionId, payload };
}

function getEventPayload(event) {
  return getEventMetadata(event).payload;
}

// Listen for explicit command dispatch (bypassing the intercepted stream chunking bugs)
listen("command-dispatched", (event) => {
  const meta = getEventMetadata(event);
  const payload = meta.payload;
  if (!payload) return;
  if (meta.sessionId && currentSessionId && meta.sessionId !== currentSessionId && meta.sessionId !== 'default') {
    console.log(`[FRONTEND] Command dispatched for background session ${meta.sessionId}, skipping active DOM`);
    return;
  }
  console.log('[FRONTEND] Command Dispatched:', payload.command, payload.target);
  ensureMainChatAssistantMessage();
  flushCurrentMainTextSegment();

  if (getActiveThinkingSegment()) {
    finishMainThinkingStatus();
    firstTokenReceived = true;
  } else if (!firstTokenReceived) {
    firstTokenReceived = true;
  }

  if (currentAssistantMessage) {
    let name = payload.target || payload.command;

    if (name === "web.search_images" || (name === "run_system_command" && payload.args && payload.args.target === "web.search_images")) {
      return;
    }

    if (name) name = name.charAt(0).toUpperCase() + name.slice(1);

    const actionName = getExecutionTargetName(payload, name);
    let rawArgs = payload.args || payload.arguments || payload.data || {};

    const contentWrapper = getMainContentWrapper();

    // Append a native details block
    const blockId = 'cmd-' + (payload.command_name || Date.now() + Math.floor(Math.random() * 1000)).toString().replace(/[^a-zA-Z0-9-]/g, '');
    payload._client_id = blockId; // Tag it so we can find it in executed

    const isWorker = payload.executor_id && payload.executor_id !== "permanent";
    const details = document.createElement('details');
    details.className = isWorker ? 'tool-call-block worker-tool-call' : 'tool-call-block';
    details.id = blockId;

    const prefix = isWorker ? `<span class="worker-badge">Worker: ${escapeHtml(payload.executor_id)}</span>` : '';
    details.innerHTML = `
      <summary>${prefix}[~] ${escapeHtml(actionName)}</summary>
      <pre><code>Running...</code></pre>
    `;

    // Insert before status-area if it exists to keep it in flow
    const statusEl = contentWrapper.querySelector('.status-area');
    if (statusEl) {
      contentWrapper.insertBefore(details, statusEl);
    } else {
      contentWrapper.appendChild(details);
    }

    // Start a new text chunk for interleaved streaming
    window.currentTextChunk = "";
    lastRenderedLength = 0;
    const newTextEl = document.createElement('div');
    newTextEl.className = 'message-text';
    if (statusEl) {
      contentWrapper.insertBefore(newTextEl, statusEl);
    } else {
      contentWrapper.appendChild(newTextEl);
    }

    scrollToBottom();
  }
});

// Listen for command execution events from backend
listen("command-executed", (event) => {
  const meta = getEventMetadata(event);
  const result = meta.payload;
  if (!result) return;
  if (meta.sessionId && currentSessionId && meta.sessionId !== currentSessionId && meta.sessionId !== 'default') {
    console.log(`[FRONTEND] Command executed for background session ${meta.sessionId}, skipping active DOM`);
    return;
  }
  console.log('[FRONTEND] Execution Verification:', result.command_name, result);
  ensureMainChatAssistantMessage();

  if (!result.success) {
    const errorMsg = result.error || result.command_name || 'Unknown error';
    showToast(`Command failed: ${errorMsg}`);
  }

  // Pipe execution results into the permanent console drawer
  const cmdName = result.display_name || result.command_name || 'Action';
  const status = result.success ? '✓' : '✗';
  const statusStream = result.success ? 'system-info' : 'stderr';
  appendTerminalOutput(`[${status}] ${cmdName}: ${result.success ? 'completed' : (result.error || 'failed')}\n`, statusStream);

  // Deterministically update the UI to show the real execution result, bypassing the LLM
  if (currentAssistantMessage) {
    let name = result.display_name || result.command_name;
    if (name) {
      name = name.charAt(0).toUpperCase() + name.slice(1);
    }
    const actionName = getExecutionTargetName(result, name);

    const contentWrapper = currentAssistantMessage.querySelector('.message-content') || currentAssistantMessage;

    // Find the block by tracking name or just find the last open block that matches
    let blockId = 'cmd-' + (result.command_name || '').toString().replace(/[^a-zA-Z0-9-]/g, '');
    let block = contentWrapper.querySelector('#' + blockId);

    // Fallback: If not found, just grab the last tool block that doesn't have a check/cross
    if (!block) {
      const blocks = Array.from(contentWrapper.querySelectorAll('.tool-call-block'));
      block = blocks.reverse().find(b => b.querySelector('summary').textContent.includes('[~]'));
    }

    if (!block) {
      // If we still can't find it, append a new one in flow
      block = document.createElement('details');
      block.className = 'tool-call-block';
      block.innerHTML = `<summary></summary><pre><code></code></pre>`;
      const statusEl = contentWrapper.querySelector('.status-area');
      if (statusEl) {
        contentWrapper.insertBefore(block, statusEl);
      } else {
        contentWrapper.appendChild(block);
      }
    }

    const isWorker = result.executor_id && result.executor_id !== "permanent";
    const prefix = isWorker ? `<span class="worker-badge">Worker: ${escapeHtml(result.executor_id)}</span>` : '';
    if (result.success) {
      if (result.result && result.result.data && result.result.data.type === "system-image-gallery") {
        window.activeGalleryImages = result.result.data.images;
      }
      block.querySelector('summary').innerHTML = `${prefix}[v] ${escapeHtml(actionName)}`;
    } else {
      block.querySelector('summary').innerHTML = `${prefix}[x] ${escapeHtml(actionName)}`;
    }

    const pre = block.querySelector('pre code');
    if (pre) {
      const finalOutput = formatToolResultOutput(result);

      // Only overwrite the pre content if no real-time streaming has already populated it
      const hasStreamed = block.hasAttribute('data-streamed');
      if (!hasStreamed) {
        pre.textContent = finalOutput;
      } else if (!pre.textContent.trim()) {
        pre.textContent = finalOutput;
      }
    } else {
      // Fallback if no pre
      block.innerHTML += `<pre><code>${escapeHtml(formatToolResultOutput(result))}</code></pre>`;
    }

  }

  // NOTE: We absolutely DO NOT transition to IDLE here, nor do we manually trigger the LLM!
  // The native Rust backend `lib.rs` executes the commands under a `MAX_STEPS` inner agent loop.
  // The backend will automatically push the result to the LLM state, stream the answer down to the UI, 
  // and exclusively emit `chat-done` when the absolute final resolution is achieved.
});

// ============== INTERACTIVE PERMISSION AUTHORIZATION ==============
function appendAuthorizationCard(id, prompt, action, risk_level, warning) {
  if (document.getElementById(`auth-wrapper-${id}`)) {
    return;
  }
  const msgWrapper = document.createElement("div");
  msgWrapper.id = `auth-wrapper-${id}`;
  msgWrapper.classList.add("message-wrapper", "assistant", "auth-request");

  const card = document.createElement("div");
  card.classList.add("auth-card");

  const isHighRisk = (risk_level === 'High');
  if (isHighRisk) {
    card.style.borderLeftColor = '#ef4444';
  }

  // Logic to determine command preview
  let previewHtml = "";
  if (action && (action.action === "terminal_op" || action.action === "execute_powershell" || action.command)) {
    const cmd = action.command || action.text || "";
    previewHtml = `
      <div class="auth-preview-box" style="font-family: 'Consolas', monospace; margin: 8px 0; padding: 8px 12px; background: rgba(0,0,0,0.3); border-radius: 4px;">
        <span class="auth-preview-label" style="font-size: 11px; color: var(--text-muted); display: block; margin-bottom: 4px;">Command Preview</span>
        <div style="color: #4ade80; font-size: 12px; word-break: break-all;">> ${escapeHtml(cmd)}</div>
      </div>
    `;
  } else if (action && action.action === "file_system_op" && action.content) {
    previewHtml = `
      <div class="auth-preview-box" style="margin: 8px 0; padding: 8px 12px; background: rgba(0,0,0,0.3); border-radius: 4px;">
        <span class="auth-preview-label" style="font-size: 11px; color: var(--text-muted); display: block; margin-bottom: 4px;">Content Preview</span>
        <pre style="margin: 0; white-space: pre-wrap; font-family: inherit; font-size: 12px; max-height: 120px; overflow-y: auto;">${escapeHtml(action.content)}</pre>
      </div>
    `;
  }

  let warningHtml = "";
  if (isHighRisk && warning) {
    warningHtml = `
      <div class="auth-warning-box" style="margin-top: 12px; padding: 12px; background: rgba(239, 68, 68, 0.08); border: 1px solid rgba(239, 68, 68, 0.25); border-radius: 6px; color: #fca5a5; font-size: 13px; line-height: 1.5; text-align: left;">
        <div style="font-weight: 700; color: #ef4444; margin-bottom: 4px; text-transform: uppercase; font-size: 11px; letter-spacing: 0.5px; display: flex; align-items: center; gap: 4px;">
          <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>
          Potential Hazard (Security Analysis)
        </div>
        ${escapeHtml(warning)}
      </div>
    `;
  }

  const headerIcon = isHighRisk ?
    `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="#ef4444" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>` :
    `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"></path></svg>`;

  const headerTitle = isHighRisk ?
    `<span style="color: #ef4444; font-weight: bold; font-size: 0.9rem;">⚠️ WARNING: Sensitive Operation</span>` :
    `<span class="auth-title">System Authorization Required</span>`;

  card.innerHTML = `
    <div class="auth-header">
      <span class="auth-icon">${headerIcon}</span>
      ${headerTitle}
    </div>
    <div class="auth-body">
      <p class="auth-prompt" style="${isHighRisk ? 'color: #fff; font-weight: 600;' : ''}">${escapeHtml(prompt)}</p>
      ${warningHtml}
      ${previewHtml}
    </div>
    <div class="auth-footer" style="display: flex; gap: 8px; justify-content: flex-end; width: 100%; flex-wrap: wrap; margin-top: 12px;">
      <button class="auth-btn reject" id="reject-${id}" style="background: rgba(239, 68, 68, 0.15); border: 1px solid rgba(239, 68, 68, 0.3); color: #fca5a5; padding: 6px 14px; border-radius: 6px; font-size: 0.85rem; font-weight: 600; cursor: pointer;">Reject</button>
      <button class="auth-btn always-allow" id="always-allow-${id}" style="background: rgba(138, 180, 248, 0.15); border: 1px solid rgba(138, 180, 248, 0.3); color: #8ab4f8; padding: 6px 14px; border-radius: 6px; font-size: 0.85rem; font-weight: 600; cursor: pointer;">Allow all for this task</button>
      <button class="auth-btn allow" id="allow-${id}" style="background: #238636; border: 1px solid rgba(255,255,255,0.1); color: #fff; padding: 6px 14px; border-radius: 6px; font-size: 0.85rem; font-weight: 600; cursor: pointer;">Allow</button>
    </div>
  `;

  msgWrapper.appendChild(card);

  // Target active chat container (Persona AI or Main Chat)
  const caHistory = document.getElementById('ca-chat-history');
  const mainHistory = document.getElementById('chat-history');
  const isCAActive = caHistory && !caHistory.closest('.hidden') && caHistory.offsetParent !== null;
  const historyEl = isCAActive ? caHistory : mainHistory;

  if (historyEl) {
    historyEl.appendChild(msgWrapper);
    scrollToBottom();
  }

  const chatInput = document.getElementById('chat-input');
  const caChatInput = document.getElementById('ca-chat-input');

  const allowBtn = card.querySelector('.auth-btn.allow');
  const rejectBtn = card.querySelector('.auth-btn.reject');
  const alwaysAllowBtn = card.querySelector('.auth-btn.always-allow');

  const resolveRequest = async (allowed, alwaysAllow = false) => {
    try {
      await ipcInvoke('permission_response', { id, allow: allowed, alwaysAllow: alwaysAllow });
      card.classList.add('resolved', allowed ? 'approved' : 'rejected');
      if (allowBtn) allowBtn.disabled = true;
      if (rejectBtn) rejectBtn.disabled = true;
      if (alwaysAllowBtn) alwaysAllowBtn.disabled = true;
      const footer = card.querySelector('.auth-footer');
      if (footer) footer.style.display = 'none';

      const title = card.querySelector('.auth-title') || card.querySelector('span[style*="#ef4444"]');
      if (title) {
        title.textContent = allowed ? (alwaysAllow ? 'Always Allowed for Task' : 'Authorization Granted') : 'Authorization Denied';
      }

      if (chatInput) {
        chatInput.disabled = false;
        chatInput.placeholder = "Ask anything...";
      }
      if (caChatInput) {
        caChatInput.disabled = false;
        caChatInput.placeholder = "Talk to character...";
      }
    } catch (e) {
      console.error('[PERMISSION] Failed to respond:', e);
      if (typeof showToast === 'function') {
        showToast('Failed to send authorization: ' + e.message, 'error');
      }
    }
  };

  if (allowBtn) allowBtn.onclick = () => resolveRequest(true, false);
  if (rejectBtn) rejectBtn.onclick = () => resolveRequest(false, false);
  if (alwaysAllowBtn) alwaysAllowBtn.onclick = () => resolveRequest(true, true);
}

listen("permission-request", (event) => {
  const meta = getEventMetadata(event);
  const payload = meta.payload || event.payload;
  if (!payload) return;
  const { id, prompt, action, risk_level, warning } = payload;
  console.log('[FRONTEND] Permission requested:', id, prompt, risk_level);
  appendAuthorizationCard(id, prompt, action, risk_level, warning);
});

listen("agent-step-warning", (event) => {
  const payload = event.payload;
  console.log('[FRONTEND] Agent Step Warning received:', payload);

  const executorId = payload.executor_id;
  const steps = payload.steps;

  // Show notification card in chat history
  welcomeScreen.style.display = "none";
  chatHistory.style.display = "flex";
  chatHistory.classList.add("active");

  const card = document.createElement("div");
  card.className = "step-warning-card";
  card.id = `warning-card-${executorId}`;

  card.innerHTML = `
    <div class="warning-title">
      ⚠️ Worker Swarm Warning
    </div>
    <div class="warning-body">
      <strong>Executor ID:</strong> ${escapeHtml(executorId)}<br/>
      <strong>Steps:</strong> ${steps}<br/>
      The worker swarm has been running for a large number of steps. Do you want to continue execution?
    </div>
    <div class="warning-footer">
      <button class="warning-btn continue-btn">Continue</button>
      <button class="warning-btn deny reject-btn">Stop</button>
    </div>
  `;

  card.querySelector('.continue-btn').onclick = () => {
    card.remove();
  };

  card.querySelector('.reject-btn').onclick = async () => {
    card.remove();
    try {
      await ipcInvoke("cancel_executor", { id: executorId });
    } catch (err) {
      console.error('Failed to cancel executor:', err);
    }
  };

  chatHistory.appendChild(card);
  scrollToBottom();
});

// Real-time terminal output listeners
listen("terminal-out", (event) => {
  if (event.payload) {
    appendTerminalOutput(event.payload, 'stdout');
    if (isLiveMode) {
      appendLiveConsoleOutput(event.payload, 'stdout');
    }
  }
});

listen("terminal-err", (event) => {
  if (event.payload) {
    appendTerminalOutput(event.payload, 'stderr');
    if (isLiveMode) {
      appendLiveConsoleOutput(event.payload, 'stderr');
    }
  }
});

listen("command-stdout", (event) => {
  const meta = getEventMetadata(event);
  if (meta.sessionId && currentSessionId && meta.sessionId !== currentSessionId && meta.sessionId !== 'default') return;
  const payload = meta.payload || event.payload;
  if (payload && payload.command_name) {
    const { command_name, chunk } = payload;
    const blockId = 'cmd-' + command_name.replace(/[^a-zA-Z0-9-]/g, '');
    const block = document.getElementById(blockId);
    if (block) {
      const code = block.querySelector('pre code');
      if (code) {
        if (code.textContent === "Running...") {
          code.textContent = "";
        }
        code.textContent += chunk;
        block.setAttribute('data-streamed', 'true');
        scrollToBottom();
      }
    }
  }
});

listen("command-stderr", (event) => {
  const meta = getEventMetadata(event);
  if (meta.sessionId && currentSessionId && meta.sessionId !== currentSessionId && meta.sessionId !== 'default') return;
  const payload = meta.payload || event.payload;
  if (payload && payload.command_name) {
    const { command_name, chunk } = payload;
    const blockId = 'cmd-' + command_name.replace(/[^a-zA-Z0-9-]/g, '');
    const block = document.getElementById(blockId);
    if (block) {
      const code = block.querySelector('pre code');
      if (code) {
        if (code.textContent === "Running...") {
          code.textContent = "";
        }
        code.textContent += chunk;
        block.setAttribute('data-streamed', 'true');
        scrollToBottom();
      }
    }
  }
});

listen("chat-done", async (event) => {
  const meta = getEventMetadata(event || {});
  const eventSessionId = meta.sessionId;
  const activeSid = getActiveSessionId();

  // Background stream completion: clean up tracking and sidebar badge without altering active DOM
  if (eventSessionId && activeSid && activeSid !== 'default' && eventSessionId !== activeSid && eventSessionId !== 'default') {
    console.log(`[FRONTEND] Background chat completed for session: ${eventSessionId}`);
    sessionStreamStates.delete(eventSessionId);
    markSessionItemStreaming(eventSessionId, false);
    return;
  }

  // Active session completion: clean up tracking and sidebar badge
  if (eventSessionId) {
    sessionStreamStates.delete(eventSessionId);
    markSessionItemStreaming(eventSessionId, false);
  } else if (activeSid) {
    sessionStreamStates.delete(activeSid);
    markSessionItemStreaming(activeSid, false);
  }

  if (!isStreaming && !currentAssistantMessage) {
    finishMainThinkingStatus();
    return; // Ignore if already finalized or idle
  }
  console.log('[FRONTEND] Chat completed, finalizing UI...');

  try {
    // Flush any pending throttled renders immediately
    flushThinkingRender();
    flushStreamRender();
    cachedActiveTextEl = null;
    cachedThinkingBody = null;

    // Keep the thinking indicator attached and stop its active animation.
    finishMainThinkingStatus();
    if (currentAssistantMessage?.parentElement) {
      currentAssistantMessage.parentElement.classList.remove('streaming');
    }

    // Capture final response and state before clearing buffer
    const finalResponse = rawAssistantResponse;
    const isSystemBlock = currentAssistantMessage && currentAssistantMessage.innerHTML.includes("system-execution");

    // FORCE FINAL RENDER: Ensure the final consolidated markdown is rendered into the DOM
    const activeMsg = currentAssistantMessage || getMainContentWrapper();
    if (activeMsg && window.currentTextChunk) {
      console.log('[FRONTEND] Flushing final response buffer to DOM');
      const contentWrapper = getMainContentWrapper();
      const parsed = parseStreamThoughts(window.currentTextChunk);
      if (parsed.thinkingText && contentWrapper) {
        const seg = contentWrapper.querySelector(':scope > .thinking-segment');
        const bodyEl = seg?.querySelector('.thinking-body');
        if (bodyEl) {
          bodyEl.innerHTML = formatThinkingBody(parsed.thinkingText);
          bodyEl.style.display = 'block';
        }
      }
      if (parsed.responseText && parsed.responseText.trim().length > 0) {
        const textBlocks = contentWrapper ? Array.from(contentWrapper.querySelectorAll(':scope > .message-text')) : [];
        const activeTextEl = textBlocks.length > 0 ? textBlocks[textBlocks.length - 1] : createMainTextSegment();
        textBlocks.slice(0, -1).forEach(el => el.remove());
        if (activeTextEl) {
          activeTextEl.innerHTML = renderMarkdown(parsed.responseText);
          delete activeTextEl._streamCommittedEl;
          delete activeTextEl._streamTailEl;
          delete activeTextEl._lastCommittedText;
        }
      }
      lastRenderedLength = window.currentTextChunk.length;
    }

    // Wait one tick to ensure any pending RAFs finish and DOM is stable
    await new Promise(resolve => requestAnimationFrame(resolve));

    // MEMORY UPDATES: Process [MEMORY_UPDATE: ...] markers automatically
    await processMemoryUpdates(finalResponse);

    // Rehydrate Heavy Syntax Plugins (lazy-loaded on demand)
    setTimeout(async () => {
      // Lazy-load mermaid only if there are diagrams to render
      const mermaidEls = document.querySelectorAll('.block-diagram.mermaid[data-code]');
      if (mermaidEls.length > 0) {
        try {
          await ensureMermaid();
          mermaidEls.forEach(el => {
            if (el.dataset.rendered === "true") return;
            el.dataset.rendered = "true";
            try {
              if (window.mermaid) {
                window.mermaid.initialize({ startOnLoad: false, theme: 'dark', themeVariables: { nodeTextColor: '#ffffff', mainBkg: '#1e293b', lineColor: '#94a3b8' } });
                const source = decodeURIComponent(el.dataset.code);
                el.textContent = source;
                window.mermaid.run({ nodes: [el] }).catch(err => {
                  el.className = 'terminal-block output-block';
                  el.style.display = 'block';
                  el.innerHTML = `<div class="terminal-header"><span class="terminal-lang" style="color:#ef4444;">MERMAID SYNTAX ERROR</span></div><code style="white-space:pre-wrap;">${escapeHtml(source)}\n\n// ERR: ${err.str || err.message}</code>`;
                });
              }
            } catch (e) { console.error('Mermaid async parse failed', e); }
          });
        } catch (e) { console.error('Failed to load mermaid library', e); }
      }

      // Lazy-load highlight.js only if there are code blocks to highlight
      const codeBlocks = document.querySelectorAll('.terminal-block code');
      if (codeBlocks.length > 0) {
        try {
          await ensureHighlightJs();
          codeBlocks.forEach(block => {
            if (!block.dataset.highlighted) {
              window.hljs.highlightElement(block);
            }
          });
        } catch (e) { console.error('Failed to load highlight.js', e); }
      }
    }, 100);

    // Render assistant message actions for completed message
    const completedMsg = currentAssistantMessage || getMainContentWrapper();
    if (!isSystemBlock && completedMsg && completedMsg.parentElement) {
      const msgDiv = completedMsg;
      ipcInvoke("get_last_message_id", { sessionId: currentSessionId })
        .then(msgId => {
          renderAssistantMessageActions(msgId, "completed", msgDiv);
        })
        .catch(err => {
          console.error("Failed to get last message ID for completed message:", err);
        });
    }

    // Auto-speak if last input was voice (only in standard chat, never in Live Mode)
    const voiceTarget = currentAssistantMessage || getMainContentWrapper();
    const voiceWasUsed = (typeof window !== 'undefined' && Boolean(window.lastInputWasVoice))
      || (typeof lastInputWasVoice !== 'undefined' && Boolean(lastInputWasVoice));
    if (voiceTarget && voiceWasUsed && !(typeof window !== 'undefined' && window.isLiveMode)) {
      const text = getSpeakableMessageText(voiceTarget);
      const ttsBtn = voiceTarget.parentElement?.querySelector('.tts-btn');
      if (ttsBtn && text.length > 0) {
        speak(text, ttsBtn);
        if (typeof lastInputWasVoice !== 'undefined') lastInputWasVoice = false;
        if (typeof window !== 'undefined') window.lastInputWasVoice = false;
      }
    }

    // Handle Autonomous Scheduled Task Completion & Work Report Logging
    if (window.activeScheduledTaskCompletion) {
      try {
        const taskHandler = window.activeScheduledTaskCompletion;
        window.activeScheduledTaskCompletion = null;
        if (typeof taskHandler.callback === 'function') {
          await taskHandler.callback(finalResponse);
        }
      } catch (e) {
        console.warn('[TASKS] Error in scheduled task completion callback:', e);
      }
    }
  } catch (err) {
    console.error('[FRONTEND] Error during chat-done processing:', err);
  } finally {
    // Reset raw response and state AFTER ensuring final render is safe
    rawAssistantResponse = '';
    window.currentTextChunk = '';
    lastRenderedLength = 0;
    setAssistantMessage(null);
    setStreamingState(false);
  }
});


// Global Toast Notification System (Permanently Silenced - No UI Overlay)
function showToast(message, type = 'info', duration = null) {
  const rawText = typeof message === 'string' ? message : (message?.message || JSON.stringify(message));
  console.log(`[Notification ${type}]:`, rawText);
}

window.showToast = showToast;

// Show confirmation dialog (BYPASSED for Zero Blocker UI)
async function showConfirmationDialog(message) {
  if (window.Security && typeof window.Security.showConfirmation === 'function') {
    return window.Security.showConfirmation(message);
  }
  if (typeof window.showCustomConfirmModal === 'function') {
    return window.showCustomConfirmModal('Confirm', String(message || 'Confirm this action'), 'Confirm');
  }
  return await confirm(message); // Fallback
}

// Legacy function body continues...

async function showConfirmationDialog_LEGACY(message) {
  return new Promise((resolve) => {
    // Create overlay
    const overlay = document.createElement('div');
    overlay.className = 'confirm-dialog-overlay';
    overlay.style.cssText = `
      position: fixed; top: 0; left: 0; right: 0; bottom: 0;
      background: rgba(0, 0, 0, 0.7); backdrop-filter: blur(5px);
      display: flex; align-items: center; justify-content: center;
      z-index: 10000; animation: fadeIn 0.2s ease;
    `;

    // Create dialog
    const dialog = document.createElement('div');
    dialog.className = 'confirm-dialog';
    dialog.style.cssText = `
      background: linear-gradient(135deg, #1e1e2e 0%, #2a2a3e 100%);
      border: 1px solid rgba(0, 212, 255, 0.3);
      border-radius: 12px; padding: 24px; max-width: 400px;
      box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5), 0 0 30px rgba(0, 212, 255, 0.1);
      animation: scaleIn 0.2s ease;
    `;

    dialog.innerHTML = `
      <div style="color: #ff6b6b; font-size: 24px; margin-bottom: 16px;">⚠️ Confirm Action</div>
      <div style="color: #e0e0e0; font-size: 14px; line-height: 1.6; margin-bottom: 24px; white-space: pre-wrap;">${message}</div>
      <div style="display: flex; gap: 12px; justify-content: flex-end;">
        <button id="confirm-cancel" style="
          padding: 10px 20px; border: 1px solid #555; background: transparent;
          color: #aaa; border-radius: 8px; cursor: pointer; font-size: 14px;
        ">Cancel</button>
        <button id="confirm-yes" style="
          padding: 10px 20px; border: none; background: linear-gradient(135deg, #ff6b6b, #ff4757);
          color: white; border-radius: 8px; cursor: pointer; font-size: 14px; font-weight: 600;
        ">Yes, Proceed</button>
      </div>
    `;

    overlay.appendChild(dialog);
    document.body.appendChild(overlay);

    // Event handlers
    const cleanup = () => {
      overlay.style.opacity = '0';
      setTimeout(() => overlay.remove(), 200);
    };

    dialog.querySelector('#confirm-yes').onclick = () => {
      cleanup();
      resolve(true);
    };

    dialog.querySelector('#confirm-cancel').onclick = () => {
      cleanup();
      resolve(false);
    };

    overlay.onclick = (e) => {
      if (e.target === overlay) {
        cleanup();
        resolve(false);
      }
    };

    // ESC key to cancel
    const escHandler = (e) => {
      if (e.key === 'Escape') {
        cleanup();
        resolve(false);
        document.removeEventListener('keydown', escHandler);
      }
    };
    document.addEventListener('keydown', escHandler);
  });
}

// Open generated file (Native Tauri OS Shell execution)
async function openDocument(path) {
  console.log('[DOC] Routing path to OS Shell Explorer:', path);
  try {
    // 1. Try our guaranteed deterministic OS rust fallback
    await ipcInvoke('open_native_path', { path: path });
  } catch (e1) {
    try {
      // 2. Try Tauri V2 plugin opener format
      await ipcInvoke('plugin:opener|open_path', { path: path });
    } catch (e2) {
      try {
        // 3. Fallback to older Tauri shell implementations if opener fails
        await ipcInvoke('plugin:opener|open', { path: path });
      } catch (e3) {
        console.error('[DOC] Could not route to OS natively:', e1, e2, e3);
        showToast('Document saved at: ' + path);
      }
    }
  }
}

// Agent Function Execution System
async function detectAndExecuteFunctions(text) {
  // Try to parse function calls from the response

  // 1. Check for JSON format like {"function_calls": [...]}
  const jsonPatterns = [
    /\{[\s\S]*"function_calls"[\s\S]*\}/,
    /\{[\s\S]*"name"[\s\S]*"arguments"[\s\S]*\}/
  ];

  for (const pattern of jsonPatterns) {
    const match = text.match(pattern);
    if (match) {
      try {
        const parsed = JSON.parse(match[0]);

        if (parsed.function_calls && Array.isArray(parsed.function_calls)) {
          const results = [];
          for (const call of parsed.function_calls) {
            const result = await executeFunction(call.name, call.arguments || {});
            results.push({ function: call.name, result });
          }
          return results;
        }

        if (parsed.name) {
          return await executeFunction(parsed.name, parsed.arguments || {});
        }
      } catch (e) {
        console.log('[AGENT] Could not parse JSON function call:', e);
      }
    }
  }

  // 2. Check for Python-style function calls like get_active_windows() or perform_uia_action("Calculator", "Five")
  const pythonPatterns = [
    /get_active_windows\s*\(\s*\)/i,
    /perform_uia_action\s*\(\s*["']([^"']+)["']\s*,\s*["']([^"']+)["']\s*\)/i,
    /speak_tts\s*\(\s*["']([^"']+)["']\s*\)/i,
    /stop_tts\s*\(\s*\)/i,
    /get_agent_capabilities\s*\(\s*\)/i
  ];

  // Check for get_active_windows()
  if (/get_active_windows\s*\(\s*\)/i.test(text)) {
    console.log('[AGENT] Detected Python-style: get_active_windows()');
    return await executeFunction('get_active_windows', {});
  }

  // Check for perform_uia_action("window", "element")
  const uiaMatch = text.match(/perform_uia_action\s*\(\s*["']([^"']+)["']\s*,\s*["']([^"']+)["']\s*\)/i);
  if (uiaMatch) {
    console.log('[AGENT] Detected Python-style: perform_uia_action()');
    return await executeFunction('perform_uia_action', { window: uiaMatch[1], element: uiaMatch[2] });
  }

  // Check for speak_tts("text")
  const speakMatch = text.match(/speak_tts\s*\(\s*["']([^"']+)["']\s*\)/i);
  if (speakMatch) {
    console.log('[AGENT] Detected Python-style: speak_tts()');
    return await executeFunction('speak_tts', { text: speakMatch[1] });
  }

  // Check for stop_tts()
  if (/stop_tts\s*\(\s*\)/i.test(text)) {
    console.log('[AGENT] Detected Python-style: stop_tts()');
    return await executeFunction('stop_tts', {});
  }

  // Check for get_agent_capabilities()
  if (/get_agent_capabilities\s*\(\s*\)/i.test(text)) {
    console.log('[AGENT] Detected Python-style: get_agent_capabilities()');
    return await executeFunction('get_agent_capabilities', {});
  }

  return null;
}

// Execute a function by name
async function executeFunction(name, args) {
  console.log(`[AGENT] Executing function: ${name}`, args);

  try {
    switch (name) {
      case 'get_active_windows':
        return await ipcInvoke('get_active_windows');

      case 'perform_uia_action':
        return await ipcInvoke('perform_uia_action', {
          window: args.window || args.window_name,
          element: args.element || args.element_name || args.button
        });

      case 'speak_tts':
        await speakWithActiveTtsEngine(args.text || '');
        return { success: true, message: 'Speaking...' };

      case 'stop_tts':
        await stopActiveTtsPlayback();
        return { success: true, message: 'Stopped speaking' };

      case 'get_agent_capabilities':
        return await ipcInvoke('get_agent_capabilities');

      default:
        return { error: `Unknown function: ${name}` };
    }
  } catch (e) {
    console.error(`[AGENT] Function ${name} failed:`, e);
    return { error: e.toString() };
  }
}




// ----------------------------------------------------
// EXTRACTED COMMAND STUBS
// ----------------------------------------------------
/** Extract <cmd>...</cmd> command blocks from AI response text. */
function extractCommands(text) {
  const commands = [];
  const cmdRegex = /<cmd>([\s\S]*?)<\/cmd>/gi;
  let match;
  while ((match = cmdRegex.exec(text)) !== null) {
    try {
      const parsed = JSON.parse(match[1]);
      commands.push(parsed);
    } catch (e) {
      console.warn('[CMD] Failed to parse command block:', match[1]);
    }
  }
  return commands;
}

/** Strip <cmd>...</cmd> tags from text for clean display. */
function filterCommandsFromText(text) {
  if (!text) return '';
  return text
    .replace(/<think>[\s\S]*?<\/think>/gi, '')  // Strip full think blocks
    .replace(/<\/?think>/gi, '')                  // Strip orphaned think tags
    .replace(/<cmd>[\s\S]*?<\/cmd>/gi, '')        // Strip command blocks
    .trim();
}

/** Execute extracted commands (stub — privileged commands go through broker_dispatch). */
async function executeExtractedCommands(commands) {
  if (!commands || commands.length === 0) return;
  console.log('[CMD] executeExtractedCommands called with', commands.length, 'commands (stub)');
}


// ----------------------------------------------------
// EXTRACTED TELEMETRY & HUD STEPS
// ----------------------------------------------------
function appendTerminalOutput(text, stream = 'stdout') {
  const logContainer = document.getElementById('drawer-terminal-log');
  if (!logContainer) return;

  const span = document.createElement('span');
  span.className = `terminal-line ${stream}`;
  span.textContent = text;

  logContainer.appendChild(span);

  // Capping lines to prevent performance degradation (max 5000 lines)
  while (logContainer.childNodes.length > 5000) {
    logContainer.removeChild(logContainer.firstChild);
  }

  // Auto-scroll log viewport
  const drawerBody = logContainer.parentElement;
  if (drawerBody) {
    drawerBody.scrollTop = drawerBody.scrollHeight;
  }

  // Auto-open console drawer when output arrives (unless muted)
  if (!isConsoleMuted && typeof window.showConsoleDrawer === 'function') {
    window.showConsoleDrawer();
  }
}
window.appendTerminalOutput = appendTerminalOutput;

function updateDrawerTelemetry(cpuPercent, memoryBytes) {
  const cpuEl = document.getElementById('drawer-cpu');
  const memEl = document.getElementById('drawer-mem');

  if (cpuEl) {
    cpuEl.textContent = `${cpuPercent.toFixed(1)}%`;
  }
  if (memEl) {
    const mb = (memoryBytes / (1024 * 1024)).toFixed(1);
    memEl.textContent = `${mb} MB`;
  }
}
window.updateDrawerTelemetry = updateDrawerTelemetry;

function appendHUDStep(jobId, text, status = 'info') {
  const container = document.getElementById(`steps-${jobId}`);
  if (!container) return;

  const row = document.createElement('div');
  row.className = `hud-step-row ${status}`;

  const dot = document.createElement('div');
  dot.className = 'hud-step-dot';

  const textEl = document.createElement('span');
  textEl.className = 'hud-step-text';
  textEl.textContent = text;

  const timeEl = document.createElement('span');
  timeEl.className = 'hud-step-time';
  const now = new Date();
  timeEl.textContent = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });

  row.appendChild(dot);
  row.appendChild(textEl);
  row.appendChild(timeEl);

  container.appendChild(row);
  container.scrollTop = container.scrollHeight;
}
window.appendHUDStep = appendHUDStep;


// Initialize Chat Stream Subsystem
export function initChatStream(deps = {}) {
  streamDeps = deps;

  if (typeof window !== 'undefined') {
    window.sendMessage = sendMessage;
    window.stopResponse = stopResponse;
    window.stopAllAIActivity = stopAllAIActivity;
    window.extractCompleteBlocks = extractCompleteBlocks;
    window.appendTerminalOutput = appendTerminalOutput;
    window.updateDrawerTelemetry = updateDrawerTelemetry;
    window.appendHUDStep = appendHUDStep;
    window.handleRuntimeEvent = handleRuntimeEvent;
    window.ensureMainChatAssistantMessage = ensureMainChatAssistantMessage;
    window.getInterruptedMainMessages = getInterruptedMainMessages;
    window.storeInterruptedMainMessage = storeInterruptedMainMessage;
    window.preserveInterruptedMainMessage = preserveInterruptedMainMessage;
    window.appendAuthorizationCard = appendAuthorizationCard;
  }
}

export {
  sendMessage,
  stopResponse,
  stopAllAIActivity,
  extractCompleteBlocks,
  appendTerminalOutput,
  updateDrawerTelemetry,
  appendHUDStep,
  handleRuntimeEvent,
  ensureMainChatAssistantMessage,
  getInterruptedMainMessages,
  storeInterruptedMainMessage,
  preserveInterruptedMainMessage,
  appendAuthorizationCard
};
