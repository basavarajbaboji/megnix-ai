/**
 * Live Operator Console & WebRTC AEC Bridge Module
 * Handles real-time operator duplex state machine (IDLE/LISTENING/PROCESSING/SPEAKING),
 * hardware echo cancellation bridge, live speech visualizer, mission control logs,
 * tool workflow cards, and wake-word listener integration.
 * Extracted from main.js into a modular component.
 */

import { speakWithActiveTtsEngine, stopActiveTtsPlayback } from './audio_tts.js';
import { stopStandardVoiceInput } from './audio_stt.js';
import { ensureNeuralParticles } from './lazy_loader.js';
import { getVoiceOrbInstance } from './voice_orb.js';
import { getCurrentSessionId } from './chat_sessions.js';
import { getActiveModelSelection, resolveSelectedModelId } from './model_registry.js';
import { AppState, UI_STATE } from './state.js';
import { processMemoryUpdates } from './memory_manager.js';
import { activeSttEngine } from './settings_voice.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};
const showToast = (msg, type) => (typeof window.showToast === 'function' ? window.showToast(msg, type) : console.log(msg));

// ============================================================
// LIVE OPERATOR CONSOLE IMPLEMENTATION
// ============================================================
// Live Mode - Duplex Control State Machine
// States: IDLE | LISTENING | PROCESSING | SPEAKING
// Browser STT remains active in SPEAKING for barge-in; backend Piper handles playback.

const LIVE_STATE = {
  IDLE: 'IDLE',
  LISTENING: 'LISTENING',
  PROCESSING: 'PROCESSING',
  SPEAKING: 'SPEAKING',
  INTERRUPTED: 'INTERRUPTED'
};


const livePanel = document.getElementById('live-panel');
const liveCloseBtn = document.getElementById('live-close-btn');
const liveEndBtn = document.getElementById('live-end-btn');
const liveMuteBtn = document.getElementById('live-mute-btn');
const liveSpeakerBtn = document.getElementById('live-speaker-btn');
const liveStatus = document.getElementById('live-status');
const liveTranscript = document.getElementById('live-transcript');
const liveTranscriptText = document.getElementById('live-transcript-text');
const liveResponse = document.getElementById('live-response');
const liveScrollContainer = document.querySelector('.live-scroll-container');
const liveStateChip = document.getElementById('live-state-chip');
const liveSessionClock = document.getElementById('live-session-clock');
const liveTurnMetric = document.getElementById('live-turn-metric');
const liveLatencyMetric = document.getElementById('live-latency-metric');
const liveQueueMetric = document.getElementById('live-queue-metric');
const liveMemoryMetric = document.getElementById('live-memory-metric');
const actionBtn = document.getElementById('action-btn');

let isLiveMode = false;
let liveMuted = false;
let liveSpeakerOn = true;
let liveRecognition = null;
let currentQuerySessionId = null;
let lastBargeInTime = 0;
let liveConversationHistory = [];

let liveCurrentResponse = '';
let currentLiveState = LIVE_STATE.IDLE;
let liveSilenceTimer = null;
let sttRestartBackoff = 50; // Fast 50ms backoff for instant restarts
let sttNoSpeechCount = 0;    // Track consecutive no-speech errors
let systemSttRestartTimer = null;
let systemSttManualStop = false;
let accumulatedTranscript = '';
let liveInterrupting = false;
let liveInterimCommitTimer = null;
let liveLastInterimTranscript = '';
let liveLastCommittedTranscript = '';
let liveLastCommittedAt = 0;
let liveResponseRenderScheduled = false;
let livePendingResponseText = '';
let liveRenderedResponseText = '';
let liveSpeechDrainResolvers = [];
let liveSessionStartedAt = 0;
let liveClockTimer = null;
let liveConversationTurn = 0;
let livePendingLatencyStartAt = 0;
let liveLatencyMs = 0;
const LIVE_INTERIM_COMMIT_MS = 80;
const LIVE_SHORT_UTTERANCE_COMMIT_MS = 80;
const LIVE_MAX_TTS_QUEUE = 10;
const LIVE_TRANSCRIPT_DISPLAY_LIMIT = 220;

function requestLiveFrame(callback) {
  if (typeof window.requestAnimationFrame === 'function') {
    window.requestAnimationFrame(callback);
  } else {
    setTimeout(callback, 16);
  }
}

function formatLiveClock(elapsedMs) {
  const totalSeconds = Math.max(0, Math.floor(elapsedMs / 1000));
  const minutes = String(Math.floor(totalSeconds / 60)).padStart(2, '0');
  const seconds = String(totalSeconds % 60).padStart(2, '0');
  return `${minutes}:${seconds}`;
}

// Recent assistant speech history buffer for robust multi-layer echo cancellation
const recentAssistantUtterances = [];
let lastTtsEndTime = 0;

function tokenizeWords(str) {
  if (!str) return [];
  return str.toLowerCase().replace(/[^a-z0-9\s]/g, ' ').split(/\s+/).filter(w => w.length > 1);
}

export function recordAssistantSpeech(text) {
  if (!text || typeof text !== 'string') return;
  const clean = text.trim();
  if (clean.length < 2) return;
  recentAssistantUtterances.push({
    text: clean,
    tokens: tokenizeWords(clean),
    time: Date.now()
  });
  const cutoff = Date.now() - 25000;
  while (recentAssistantUtterances.length > 6 || (recentAssistantUtterances.length > 0 && recentAssistantUtterances[0].time < cutoff)) {
    recentAssistantUtterances.shift();
  }
}

const BARGE_IN_WHITELIST = new Set([
  'stop', 'wait', 'cancel', 'hold', 'pause', 'enough', 'quiet', 'mute', 'exit', 'listen'
]);

function isEcho(transcript) {
  if (!transcript || transcript.trim().length < 2) return false;

  const candidateTokens = tokenizeWords(transcript);
  if (candidateTokens.length === 0) return false;

  // Never suppress explicit user barge-in commands when <= 3 words
  if (candidateTokens.length <= 3 && candidateTokens.some(t => BARGE_IN_WHITELIST.has(t))) {
    return false;
  }

  const now = Date.now();
  const isWithinReverbWindow = (now - lastTtsEndTime) < 600;
  const isCurrentlySpeaking = currentLiveState === LIVE_STATE.SPEAKING || isLivePlaybackActive();

  if (!isCurrentlySpeaking && !isWithinReverbWindow) {
    return false;
  }

  const referenceTokens = new Set();
  if (liveCurrentResponse) {
    tokenizeWords(liveCurrentResponse).forEach(t => referenceTokens.add(t));
  }
  const latestUtterance = recentAssistantUtterances[recentAssistantUtterances.length - 1];
  if (latestUtterance && (now - latestUtterance.time) < 8000) {
    latestUtterance.tokens.forEach(t => referenceTokens.add(t));
  }

  if (referenceTokens.size === 0) return false;

  let matchingWords = 0;
  for (const token of candidateTokens) {
    if (referenceTokens.has(token)) {
      matchingWords += 1;
    }
  }

  const matchRatio = matchingWords / candidateTokens.length;
  if (candidateTokens.length === 1) {
    return matchingWords === 1 && candidateTokens[0].length > 3;
  }
  if (matchRatio >= 0.65) {
    return true;
  }

  if (candidateTokens.length >= 2) {
    const shinglesTotal = candidateTokens.length - 1;
    let shinglesMatched = 0;
    const refString = ' ' + Array.from(referenceTokens).join(' ') + ' ';
    for (let i = 0; i < shinglesTotal; i++) {
      const shingle = ' ' + candidateTokens[i] + ' ' + candidateTokens[i + 1] + ' ';
      if (refString.includes(shingle)) {
        shinglesMatched += 1;
      }
    }
    if (shinglesMatched / shinglesTotal >= 0.6) {
      return true;
    }
  }

  return false;
}

function updateLiveTelemetry() {
  if (liveTurnMetric) {
    liveTurnMetric.textContent = String(liveConversationTurn);
  }
  if (liveLatencyMetric) {
    liveLatencyMetric.textContent = liveLatencyMs > 0 ? `${Math.round(liveLatencyMs)} ms` : 'Ready';
  }
  if (liveQueueMetric) {
    liveQueueMetric.textContent = String(liveTTSQueue.length);
  }
  if (liveMemoryMetric) {
    const bufferedChars = accumulatedTranscript.length
      + liveCurrentResponse.length
      + liveTTSQueue.reduce((sum, item) => sum + item.length, 0);
    liveMemoryMetric.textContent = `${(bufferedChars / 1024).toFixed(bufferedChars > 0 ? 1 : 0)} KB`;
  }
}

function ensureLiveRecognition() {
  // Live mode is native-only. Browser SpeechRecognition is intentionally not
  // used here because it competes with the Rust full-duplex audio pipeline.
  return null;
}

function startLiveSessionClock() {
  if (liveClockTimer) clearInterval(liveClockTimer);
  liveSessionStartedAt = Date.now();
  if (liveSessionClock) {
    liveSessionClock.textContent = '00:00';
  }
  liveClockTimer = setInterval(() => {
    if (!liveSessionClock || !liveSessionStartedAt) return;
    liveSessionClock.textContent = formatLiveClock(Date.now() - liveSessionStartedAt);
  }, 1000);
}

function stopLiveSessionClock() {
  if (liveClockTimer) {
    clearInterval(liveClockTimer);
    liveClockTimer = null;
  }
  if (liveSessionClock) {
    liveSessionClock.textContent = '00:00';
  }
}

function setLiveTranscriptDisplay(text, type = 'user') {
  if (!liveTranscriptText) return;

  let raw = text;
  if (raw && typeof raw === 'object') {
    raw = raw.text || raw.transcript || raw.data || '';
  }
  let normalized = String(raw || '').trim();
  if (normalized.includes('[object Object]')) {
    normalized = normalized.replace(/\[object Object\]/g, '').trim();
  }

  if (!normalized) {
    liveTranscriptText.className = 'transcript-hint';
    liveTranscriptText.textContent = 'Speak to start the conversation';
    const heroUserText = document.getElementById('live-hero-user-text');
    if (heroUserText) {
      heroUserText.className = 'hologram-sub-text hint';
      heroUserText.textContent = 'Speak to start...';
    }
    return;
  }

  const displayText = normalized.length > LIVE_TRANSCRIPT_DISPLAY_LIMIT
    ? `...${normalized.slice(-LIVE_TRANSCRIPT_DISPLAY_LIMIT)}`
    : normalized;

  liveTranscriptText.className = type === 'hint' ? 'transcript-hint' : 'user-text';
  liveTranscriptText.textContent = displayText;

  const heroUserText = document.getElementById('live-hero-user-text');
  if (heroUserText) {
    heroUserText.className = type === 'hint' ? 'hologram-sub-text hint' : 'hologram-sub-text';
    heroUserText.textContent = normalized || 'Speak to start...';
  }
}

function scheduleLiveResponseRender(text) {
  let raw = text;
  if (raw && typeof raw === 'object') {
    raw = raw.text || raw.Text || raw.content || raw.chunk || '';
  }
  let clean = String(raw || '');
  if (clean.includes('[object Object]')) {
    clean = clean.replace(/\[object Object\]/g, '').trim();
  }
  livePendingResponseText = clean;
  if (liveResponseRenderScheduled) return;
  liveResponseRenderScheduled = true;

  requestLiveFrame(() => {
    liveResponseRenderScheduled = false;
    if (!liveResponse) return;
    if (liveRenderedResponseText !== livePendingResponseText) {
      liveRenderedResponseText = livePendingResponseText;
      liveResponse.textContent = liveRenderedResponseText;
      if (liveScrollContainer) {
        liveScrollContainer.scrollTop = liveScrollContainer.scrollHeight;
      }
      const heroAgentText = document.getElementById('live-hero-agent-text');
      if (heroAgentText) {
        heroAgentText.textContent = liveRenderedResponseText || 'Listening for voice command...';
      }
    }
    updateLiveTelemetry();
  });
}

function resolveLiveSpeechDrain() {
  if (liveSpeechDrainResolvers.length === 0) return;
  const resolvers = liveSpeechDrainResolvers.splice(0, liveSpeechDrainResolvers.length);
  resolvers.forEach(resolve => resolve());
}

function waitForLiveSpeechDrain() {
  if (!liveTTSSpeaking && liveTTSQueue.length === 0 && liveTTSActiveRequests === 0) {
    return Promise.resolve();
  }
  return new Promise(resolve => {
    liveSpeechDrainResolvers.push(resolve);
  });
}

function enqueueLiveSpeech(text) {
  let raw = text;
  if (raw && typeof raw === 'object') {
    raw = raw.text || raw.Text || raw.content || raw.chunk || '';
  }
  let sentence = String(raw || '').trim();
  if (sentence.includes('[object Object]')) {
    sentence = sentence.replace(/\[object Object\]/g, '').trim();
  }
  if (sentence.length <= 2) return;

  if (liveTTSQueue.length >= LIVE_MAX_TTS_QUEUE) {
    liveTTSQueue[liveTTSQueue.length - 1] = `${liveTTSQueue[liveTTSQueue.length - 1]} ${sentence}`.trim();
  } else {
    liveTTSQueue.push(sentence);
  }

  updateLiveTelemetry();
}

function createLiveRecognition() {
  if (!SpeechRecognition) return null;

  const recognition = new SpeechRecognition();
  recognition.continuous = true;
  recognition.interimResults = true;
  recognition.lang = 'en-US';

  recognition.onresult = (event) => {
    if (!isLiveMode || liveMuted) return;

    const lastResult = event.results[event.results.length - 1];
    const transcript = lastResult?.[0]?.transcript?.trim() || '';
    if (!transcript) return;

    // IF IT'S AN ECHO, DO NOT DISPLAY IT IN THE INPUT BOX OR PROCESS IT
    if (isEcho(transcript)) {
      console.debug('[LIVE_STT] Interim echo suppressed from UI:', transcript);
      return;
    }

    setLiveTranscriptDisplay(transcript);

    if (isLivePlaybackActive() && transcript.length >= 2) {
      console.log('[LIVE_STT] Low-latency barge-in:', transcript);
      if (liveInterimCommitTimer) {
        clearTimeout(liveInterimCommitTimer);
        liveInterimCommitTimer = null;
      }
      liveLastInterimTranscript = '';
      interruptLiveForDuplex(transcript);
      return;
    }

    // User speech always goes through — echo filter handles AI words

    if (lastResult.isFinal) {
      if (liveInterimCommitTimer) {
        clearTimeout(liveInterimCommitTimer);
        liveInterimCommitTimer = null;
      }
      liveLastInterimTranscript = '';
      console.log('[LIVE_STT] Final result:', transcript);
      handleLiveRecognitionFinal(transcript);
    } else if (currentLiveState === LIVE_STATE.LISTENING) {
      liveLastInterimTranscript = transcript;
      if (liveInterimCommitTimer) clearTimeout(liveInterimCommitTimer);
      const wordCount = transcript.split(/\s+/).filter(Boolean).length;
      const delay = wordCount <= 3 ? LIVE_SHORT_UTTERANCE_COMMIT_MS : LIVE_INTERIM_COMMIT_MS;
      liveInterimCommitTimer = setTimeout(() => {
        const pending = liveLastInterimTranscript.trim();
        liveLastInterimTranscript = '';
        liveInterimCommitTimer = null;
        if (pending && isLiveMode && !liveMuted && currentLiveState === LIVE_STATE.LISTENING && !isEcho(pending)) {
          console.log('[LIVE_STT] Interim commit:', pending);
          handleLiveRecognitionFinal(pending);
        }
      }, delay);
    }
  };

  recognition.onstart = () => {
    console.log('[LIVE_STT] Recognition started');
    if (currentLiveState === LIVE_STATE.LISTENING || currentLiveState === LIVE_STATE.SPEAKING) {
      updateLiveStatus(currentLiveState === LIVE_STATE.SPEAKING ? 'Duplex listening...' : 'Listening...');
    }
  };

  recognition.onerror = (event) => {
    if (event.error === 'no-speech') {
      sttNoSpeechCount++;
      sttRestartBackoff = Math.min(sttRestartBackoff * 1.5, 5000);
      console.warn('[LIVE_STT] No speech detected, backing off restart...');
    } else if (event.error !== 'aborted') {
      console.error('[LIVE_STT] Recognition Error:', event.error);
      sttNoSpeechCount = 0;
      sttRestartBackoff = 300;
    }
  };

  recognition.onend = () => {
    if (!isLiveMode || liveMuted || !liveRecognition) {
      console.log('[LIVE_STT] Recognition ended (Live Mode off or Muted).');
      return;
    }

    // Always restart STT unless we're IDLE — microphone must never stop
    if (currentLiveState !== LIVE_STATE.IDLE) {
      const delay = sttNoSpeechCount > 0 ? sttRestartBackoff : 50;
      setTimeout(() => {
        if (!isLiveMode || liveMuted || !liveRecognition) return;
        if (currentLiveState !== LIVE_STATE.IDLE) {
          console.log('[LIVE_STT] Restarting recognition...');
          try { liveRecognition.start(); } catch (e) {
            // If already started, this will throw, which is fine
          }
        }
      }, delay);
    }
  };

  return recognition;
}


// ==========================================
// MISSION CONTROL / LIVE OPERATOR CONSOLE HELPERS
// ==========================================
let liveWorkflowPlanId = null;
let liveWorkflowSteps = [];

function initLiveWorkflow(planId, stepCount) {
  liveWorkflowPlanId = planId;
  liveWorkflowSteps = [];
  const container = document.getElementById('live-workflow-timeline');
  if (container) {
    container.innerHTML = '';
  }
  const taskMetric = document.getElementById('live-task-metric');
  if (taskMetric) {
    taskMetric.textContent = `0/${stepCount}`;
  }
}

function startLiveWorkflowStep(planId, stepId, description) {
  if (liveWorkflowPlanId !== planId) {
    initLiveWorkflow(planId, 0);
  }

  const container = document.getElementById('live-workflow-timeline');
  if (!container) return;

  let stepIndex = liveWorkflowSteps.findIndex(s => s.id === stepId);
  if (stepIndex === -1) {
    const stepObj = { id: stepId, description: description, status: 'running' };
    liveWorkflowSteps.push(stepObj);

    if (container.querySelector('.pending') && liveWorkflowSteps.length === 1) {
      container.innerHTML = '';
    }

    const row = document.createElement('div');
    row.id = `live-step-${stepId}`;
    row.className = 'workflow-step-item active';
    row.innerHTML = `
      <span class="step-status-icon active-spin">●</span>
      <span class="step-text">${description}</span>
    `;
    container.appendChild(row);
  } else {
    liveWorkflowSteps[stepIndex].status = 'running';
    const row = document.getElementById(`live-step-${stepId}`);
    if (row) {
      row.className = 'workflow-step-item active';
      const icon = row.querySelector('.step-status-icon');
      if (icon) {
        icon.className = 'step-status-icon active-spin';
        icon.textContent = '●';
        icon.style.color = '#10b981';
      }
    }
  }

  const taskMetric = document.getElementById('live-task-metric');
  if (taskMetric) {
    const completedCount = liveWorkflowSteps.filter(s => s.status === 'completed').length;
    taskMetric.textContent = `${completedCount}/${liveWorkflowSteps.length}`;
  }

  container.scrollTop = container.scrollHeight;
}

function finishLiveWorkflowStep(planId, stepId, success, summary) {
  const container = document.getElementById('live-workflow-timeline');
  const row = document.getElementById(`live-step-${stepId}`);
  if (row) {
    row.className = success ? 'workflow-step-item completed' : 'workflow-step-item failed';
    const icon = row.querySelector('.step-status-icon');
    if (icon) {
      icon.className = 'step-status-icon';
      icon.textContent = success ? '✓' : '✗';
      icon.style.color = success ? '#10b981' : '#ef4444';
    }
    if (summary) {
      const text = row.querySelector('.step-text');
      if (text) text.textContent = summary;
    }
  }

  let stepIndex = liveWorkflowSteps.findIndex(s => s.id === stepId);
  if (stepIndex !== -1) {
    liveWorkflowSteps[stepIndex].status = success ? 'completed' : 'failed';
  }

  const taskMetric = document.getElementById('live-task-metric');
  if (taskMetric) {
    const completedCount = liveWorkflowSteps.filter(s => s.status === 'completed').length;
    taskMetric.textContent = `${completedCount}/${liveWorkflowSteps.length}`;
  }
}

function handleToolStartForWorkflow(toolName) {
  if (liveWorkflowPlanId) return;

  const container = document.getElementById('live-workflow-timeline');
  if (!container) return;

  if (container.querySelector('.pending')) {
    container.innerHTML = '';
  }

  const description = `Running: ${toolName}`;

  container.querySelectorAll('.workflow-step-item.active').forEach(item => {
    item.className = 'workflow-step-item completed';
    const icon = item.querySelector('.step-status-icon');
    if (icon) {
      icon.className = 'step-status-icon';
      icon.textContent = '✓';
      icon.style.color = '#10b981';
    }
  });

  const row = document.createElement('div');
  row.id = `live-step-${toolName}`;
  row.className = 'workflow-step-item active';
  row.innerHTML = `
    <span class="step-status-icon active-spin">●</span>
    <span class="step-text">${description}</span>
  `;
  container.appendChild(row);
  container.scrollTop = container.scrollHeight;

  const taskMetric = document.getElementById('live-task-metric');
  if (taskMetric) {
    taskMetric.textContent = toolName;
  }
}

function handleToolFinishForWorkflow(toolName, success) {
  if (liveWorkflowPlanId) return;
  const row = document.getElementById(`live-step-${toolName}`);
  if (row) {
    row.className = success ? 'workflow-step-item completed' : 'workflow-step-item failed';
    const icon = row.querySelector('.step-status-icon');
    if (icon) {
      icon.className = 'step-status-icon';
      icon.textContent = success ? '✓' : '✗';
      icon.style.color = success ? '#10b981' : '#ef4444';
    }
  }
}

function updateAgentActivity(toolName, isActive) {
  let agentId = null;
  let statusText = isActive ? 'Active' : 'Idle';

  const name = toolName.toLowerCase();
  if (name.includes('web_search') || name.includes('curl') || name.includes('fetch_page') || name.includes('search_web') || name.includes('read_url')) {
    agentId = 'live-agent-web';
    statusText = isActive ? 'Searching...' : 'Idle';
  } else if (name.includes('file') || name.includes('read_file') || name.includes('write_file') || name.includes('list_dir') || name.includes('find_files') || name.includes('pdf')) {
    agentId = 'live-agent-file';
    statusText = isActive ? 'Accessing...' : 'Idle';
  } else if (name.includes('run_command') || name.includes('execute_process') || name.includes('terminal') || name.includes('shell')) {
    agentId = 'live-agent-terminal';
    statusText = isActive ? 'Executing...' : 'Idle';
  } else if (name.includes('screenshot') || name.includes('view_image') || name.includes('analyze_image') || name.includes('vision') || name.includes('image')) {
    agentId = 'live-agent-vision';
    statusText = isActive ? 'Analyzing...' : 'Idle';
  }

  if (agentId) {
    const row = document.getElementById(agentId);
    if (row) {
      const dot = row.querySelector('.agent-indicator-dot');
      const statusSpan = row.querySelector('.agent-status-text');
      if (isActive) {
        row.classList.add('active');
        if (dot) {
          dot.className = 'agent-indicator-dot active';
          dot.textContent = '●';
        }
      } else {
        row.classList.remove('active');
        if (dot) {
          dot.className = 'agent-indicator-dot idle';
          dot.textContent = '●';
        }
      }
      if (statusSpan) {
        statusSpan.textContent = statusText;
      }
    }
  }
}

function appendLiveConsoleOutput(text, streamType = 'stdout') {
  const consoleLog = document.getElementById('live-console-log');
  if (!consoleLog) return;

  const row = document.createElement('div');
  row.className = `console-line ${streamType}`;
  row.textContent = text;
  consoleLog.appendChild(row);

  while (consoleLog.childNodes.length > 1000) {
    consoleLog.removeChild(consoleLog.firstChild);
  }

  consoleLog.scrollTop = consoleLog.scrollHeight;
}

// State transition function
function setLiveState(newState) {
  if (!newState) {
    console.warn('[DUPLEX] setLiveState called with invalid state:', newState);
    return;
  }
  const prevState = currentLiveState;
  currentLiveState = newState;
  console.log(`[DUPLEX] State: ${prevState} -> ${newState}`);

  // Update neural particle visualization
  if (typeof window !== 'undefined' && typeof window.setNeuralState === 'function') {
    window.setNeuralState(String(newState).toLowerCase());
  }
  try {
    getVoiceOrbInstance().setState(newState);
  } catch (e) { }

  if (liveStateChip) {
    liveStateChip.textContent = newState;
  }

  // Update UI
  if (newState === LIVE_STATE.LISTENING) {
    stopActiveTtsPlayback();
    updateLiveStatus('Listening...');

    const stateText = document.getElementById('live-state-text');
    const stateDot = document.getElementById('live-state-dot');
    if (stateText) stateText.textContent = 'Listening';
    if (stateDot) stateDot.className = 'status-dot green';

    const consoleLog = document.getElementById('live-console-log');
    if (consoleLog) {
      consoleLog.innerHTML = '<div class="console-line system">> Operator Console connected. Waiting for action...</div>';
    }
    const timeline = document.getElementById('live-workflow-timeline');
    if (timeline) {
      timeline.innerHTML = '<div class="workflow-step-item pending"><span class="step-status-icon">○</span><span class="step-text">Ready to receive objective...</span></div>';
    }
    const taskMetric = document.getElementById('live-task-metric');
    if (taskMetric) {
      taskMetric.textContent = 'Idle';
    }

    ['live-agent-vision', 'live-agent-web', 'live-agent-file', 'live-agent-terminal'].forEach(id => {
      const row = document.getElementById(id);
      if (row) {
        row.classList.remove('active');
        const dot = row.querySelector('.agent-indicator-dot');
        const statusSpan = row.querySelector('.agent-status-text');
        if (dot) {
          dot.className = 'agent-indicator-dot idle';
          dot.textContent = '●';
        }
        if (statusSpan) {
          statusSpan.textContent = 'Idle';
        }
      }
    });

    liveWorkflowPlanId = null;
    liveWorkflowSteps = [];

    livePanel.classList.add('listening');
    livePanel.classList.remove('speaking');
    livePanel.classList.remove('thinking');
    sttNoSpeechCount = 0; // Reset backoff on state change
    sttRestartBackoff = 300;
    startRecognitionSafely();

    // If there's a leftover transcript from a previous state (e.g. user spoke during thinking),
    // process it now that we are ready to listen.
    if (accumulatedTranscript.trim().length > 0 && !liveInterrupting) {
      console.log('[LIVE_STT] Processing buffered transcript on return to LISTENING.');
      const textToSend = accumulatedTranscript.trim();
      accumulatedTranscript = '';
      processLiveInput(textToSend);
    }
  } else if (newState === LIVE_STATE.PROCESSING) {
    if (liveInterimCommitTimer) {
      clearTimeout(liveInterimCommitTimer);
      liveInterimCommitTimer = null;
    }
    liveLastInterimTranscript = '';
    updateLiveStatus('Thinking...');

    const stateText = document.getElementById('live-state-text');
    const stateDot = document.getElementById('live-state-dot');
    if (stateText) stateText.textContent = 'Thinking';
    if (stateDot) stateDot.className = 'status-dot green';

    livePanel.classList.remove('listening');
    livePanel.classList.remove('speaking');
    livePanel.classList.add('thinking');
    // STT stays active — user can speak at any time.
    // Echo filter handles AI words, not state gating.
    startRecognitionSafely();
  } else if (newState === LIVE_STATE.SPEAKING) {
    updateLiveStatus('Speaking...');

    const stateText = document.getElementById('live-state-text');
    const stateDot = document.getElementById('live-state-dot');
    if (stateText) stateText.textContent = 'Speaking';
    if (stateDot) stateDot.className = 'status-dot green';

    livePanel.classList.remove('listening');
    livePanel.classList.remove('thinking');
    livePanel.classList.add('speaking');
    // FULL-DUPLEX: Keep STT active during SPEAKING so barge-in works at all times
  } else if (newState === LIVE_STATE.INTERRUPTED) {
    updateLiveStatus('Interrupted');

    const stateText = document.getElementById('live-state-text');
    const stateDot = document.getElementById('live-state-dot');
    if (stateText) stateText.textContent = 'Interrupted';
    if (stateDot) stateDot.className = 'status-dot red';

    livePanel.classList.remove('speaking');
    livePanel.classList.remove('thinking');
    try { getVoiceOrbInstance().setState('interrupted'); } catch (e) {}
  } else if (newState === LIVE_STATE.IDLE) {
    updateLiveStatus('Idle');

    const stateText = document.getElementById('live-state-text');
    const stateDot = document.getElementById('live-state-dot');
    if (stateText) stateText.textContent = 'Ready';
    if (stateDot) stateDot.className = 'status-dot';

    livePanel.classList.remove('listening');
    livePanel.classList.remove('speaking');
    livePanel.classList.remove('thinking');
    stopRecognitionImmediately();
  }

  updateLiveTelemetry();
}

// Forcefully stop recognition - no delays
function stopRecognitionImmediately() {
  stopSystemSpeechRecognition();
  livePanel.classList.remove('listening');
}

function isSystemSttEngine(engine = activeSttEngine) {
  return engine === 'windows-wvs';
}

function scheduleSystemSpeechRecognitionRestart(delay = sttRestartBackoff) {
  if (systemSttManualStop || !isLiveMode || liveMuted || !isSystemSttEngine()) return;
  if (systemSttRestartTimer) clearTimeout(systemSttRestartTimer);
  systemSttRestartTimer = setTimeout(() => {
    systemSttRestartTimer = null;
    startSystemSpeechRecognition();
  }, delay);
  sttRestartBackoff = Math.min(Math.max(delay, 300) * 2, 5000);
}

function startSystemSpeechRecognition() {
  if (!isLiveMode || liveMuted || !isSystemSttEngine()) return;
  if (liveRecognition) return;
  systemSttManualStop = false;
  if (systemSttRestartTimer) {
    clearTimeout(systemSttRestartTimer);
    systemSttRestartTimer = null;
  }

  const SpeechRecognition = window.SpeechRecognition || window.webkitSpeechRecognition;
  if (!SpeechRecognition) {
    console.warn('[STT] System speech recognition is not available in this WebView.');
    return;
  }

  try {
    const recognizer = new SpeechRecognition();
    recognizer.continuous = true;
    recognizer.interimResults = true;
    recognizer.lang = 'en-US';
    recognizer.maxAlternatives = 1;

    recognizer.onresult = (event) => {
      if (!isLiveMode || liveMuted || !isSystemSttEngine()) return;
      let interim = '';
      for (let i = event.resultIndex; i < event.results.length; i += 1) {
        const transcript = event.results[i][0]?.transcript || '';
        if (event.results[i].isFinal) {
          handleLiveRecognitionFinal(transcript);
        } else {
          interim += transcript;
        }
      }
      const partial = interim.trim();
      if (partial.length >= 2 && !isEcho(partial)) {
        setLiveTranscriptDisplay(partial);
      }
    };

    recognizer.onerror = (event) => {
      const error = event.error || String(event);
      console.warn('[STT] System recognizer error:', error);
      liveRecognition = null;
      if (error === 'not-allowed' || error === 'service-not-allowed') {
        updateLiveStatus('Microphone permission needed');
        return;
      }
      if (error === 'network') {
        console.warn('[STT] Web Speech API network error (WebView2 lacks cloud STT). Native backend handles speech.');
        return;
      }
      if (error === 'aborted' && systemSttManualStop) return;
      scheduleSystemSpeechRecognitionRestart(error === 'no-speech' ? 250 : sttRestartBackoff);
    };

    recognizer.onend = () => {
      liveRecognition = null;
      scheduleSystemSpeechRecognitionRestart(sttRestartBackoff);
    };

    recognizer.start();
    liveRecognition = recognizer;
    sttRestartBackoff = 300;
    console.log('[STT] System speech recognition started:', activeSttEngine);
  } catch (e) {
    liveRecognition = null;
    console.warn('[STT] Failed to start system speech recognition:', e);
  }
}

function stopSystemSpeechRecognition() {
  systemSttManualStop = true;
  if (systemSttRestartTimer) {
    clearTimeout(systemSttRestartTimer);
    systemSttRestartTimer = null;
  }
  if (!liveRecognition) return;
  const recognizer = liveRecognition;
  liveRecognition = null;
  try {
    recognizer.onend = null;
    recognizer.onerror = null;
    recognizer.abort();
  } catch (e) { }
}

// Native STT is started by Rust SmartLiveMode. System STT routes use the
// WebView SpeechRecognition bridge when selected.
function startRecognitionSafely() {
  if (currentLiveState === LIVE_STATE.IDLE) {
    return;
  }
  if (liveMuted || !isLiveMode) return;

  if (currentLiveState === LIVE_STATE.LISTENING) {
    livePanel.classList.add('listening');
  }

  // Native Rust SmartLiveMode handles continuous full-duplex STT
}

// Start Live Mode
function startLiveMode() {
  if (isLiveMode) {
    stopLiveMode();
  }

  // Stop main chat mic if active
  if (typeof stopStandardVoiceInput === 'function') {
    try { stopStandardVoiceInput(); } catch (e) { }
  }
  if (typeof window !== 'undefined' && window.isListening) {
    console.log('[LIVE] Stopping main chat mic for Live Mode');
    window.isListening = false;
    if (window.recognition) {
      try { window.recognition.stop(); } catch (e) { }
    }
  }

  isLiveMode = true;
  liveInterrupting = false;
  if (actionBtn) actionBtn.classList.add('active');
  livePanel.classList.add('active');
  setLiveTranscriptDisplay('', 'hint');
  scheduleLiveResponseRender('');
  accumulatedTranscript = '';
  liveConversationHistory = [];
  liveLastCommittedTranscript = '';
  liveLastCommittedAt = 0;

  // Native Rust pipeline (cpal + WebRTC AEC3) manages microphone capture directly
  liveLastCommittedAt = 0;
  liveConversationTurn = 0;
  liveLatencyMs = 0;
  livePendingLatencyStartAt = 0;
  startLiveSessionClock();
  updateLiveTelemetry();

  // Clear echo-blocking phrases on fresh start
  const bp = window.blockedPhrases || (window.blockedPhrases = []);
  bp.length = 0;

  // Initialize neural particle visualization
  // Lazy-load neural particles only when live mode activates
  ensureNeuralParticles().then(() => {
    if (typeof window !== 'undefined' && typeof window.initNeuralParticles === 'function') {
      window.initNeuralParticles();
    }
  }).catch(e => console.warn('[LIVE] Neural particles failed to load', e));

  // Start Rust smart live mode (Audio capture for AEC but not STT)
  console.log('[LIVE] Starting backend smart live mode...');
  const voiceMode = localStorage.getItem('voiceMode') || 'hybrid';
  let engineToUse = 'adaptive-hybrid';
  if (voiceMode === 'offline') {
    engineToUse = 'windows-wvs';
  } else if (voiceMode === 'online') {
    engineToUse = 'whisper-api';
  }
  ipcInvoke('start_smart_live', { engine: engineToUse }).catch(e => console.log('[LIVE] Smart live start error:', e));

  // Set state to LISTENING and start
  try {
    const orb = getVoiceOrbInstance();
    orb.start();
    orb.setState('listening');
    const badge = document.getElementById('live-hologram-engine-badge');
    if (badge) {
      const mode = localStorage.getItem('voiceMode') || 'hybrid';
      if (mode === 'offline') {
        badge.textContent = 'Pure Offline • Piper TTS (Local)';
      } else if (mode === 'online') {
        badge.textContent = 'Pure Online • Whisper + Cloud Neural';
      } else {
        badge.textContent = 'Adaptive Hybrid • Offline + Online Mesh';
      }
    }
  } catch (e) { }

  setLiveState(LIVE_STATE.LISTENING);
}

// Stop Live Mode
function stopLiveMode() {
  console.log('[LIVE] stopLiveMode called');

  // 1. Clear timers first
  if (liveSilenceTimer) {
    clearTimeout(liveSilenceTimer);
    liveSilenceTimer = null;
  }
  if (liveInterimCommitTimer) {
    clearTimeout(liveInterimCommitTimer);
    liveInterimCommitTimer = null;
  }
  liveLastInterimTranscript = '';
  liveLastCommittedTranscript = '';
  liveLastCommittedAt = 0;
  resolveLiveSpeechDrain();
  stopLiveSessionClock();

  // 2. Set flags BEFORE touching recognition (prevents restart in onend)
  isLiveMode = false;
  currentLiveState = LIVE_STATE.IDLE;
  try { getVoiceOrbInstance().stop(); } catch (e) { }
  accumulatedTranscript = '';
  liveConversationHistory = [];

  // 3. Abort recognition without destroying the reusable instance
  if (liveRecognition) {
    console.log('[LIVE] Aborting recognition...');
    try {
      liveRecognition.abort();
    } catch (e) {
      console.log('[LIVE] Abort error (safe to ignore):', e);
    }
  }

  // 5. Stop all audio immediately
  stopActiveTtsPlayback().catch(e => console.log('[LIVE] Stop TTS error:', e));

  // 6. Update UI
  if (actionBtn) actionBtn.classList.remove('active');
  livePanel.classList.remove('active', 'listening', 'speaking', 'thinking');
  liveCurrentResponse = '';
  livePendingResponseText = '';
  liveRenderedResponseText = '';
  setLiveTranscriptDisplay('', 'hint');
  scheduleLiveResponseRender('');
  liveLatencyMs = 0;
  livePendingLatencyStartAt = 0;
  updateLiveTelemetry();

  // 7. Reset streaming TTS state
  liveTTSSpoken = 0;
  liveTTSQueue = [];
  liveTTSSpeaking = false;

  // 7. Stop Rust voice session
  ipcInvoke('stop_live').catch(e => console.log('[LIVE] Stop error:', e));

  // 8. Stop Rust smart live mode explicitly
  ipcInvoke('stop_smart_live').catch(e => console.log('[LIVE] Smart live stop error:', e));

  // 9. Resume wake word listener for hands-free reactivation
  if (wakeWordEnabled) {
    ipcInvoke('resume_wake_listener').catch(e => console.log('[WAKE] Resume error:', e));
  }

  console.log('[LIVE] stopLiveMode complete');
}

// Update status text
function updateLiveStatus(text) {
  const stateText = document.getElementById('live-state-text');
  if (stateText) {
    stateText.textContent = text;
    return;
  }
  if (liveStatus) {
    const statusText = liveStatus.querySelector('.status-text');
    if (statusText) statusText.textContent = text;
  }
}

// Process live input - CRITICAL: Transition to PROCESSING state FIRST
async function processLiveInput(text) {
  if (!isLiveMode) return;
  let cleanInput = text;
  if (cleanInput && typeof cleanInput === 'object') {
    cleanInput = cleanInput.text || cleanInput.transcript || cleanInput.content || '';
  }
  cleanInput = typeof cleanInput === 'string' ? cleanInput.trim() : '';
  if (cleanInput.includes('[object Object]')) {
    cleanInput = cleanInput.replace(/\[object Object\]/g, ' ').trim();
  }
  if (!cleanInput) return;

  // STEP 1: Immediately enter PROCESSING state (stops STT)
  setLiveState(LIVE_STATE.PROCESSING);
  liveInterrupting = false;

  updateLiveStatus('Thinking...');
  livePanel.classList.remove('listening');
  scheduleLiveResponseRender('');
  liveCurrentResponse = '';
  liveLatencyMs = 0;
  livePendingLatencyStartAt = performance.now();

  // Reset streaming TTS state for new response
  liveTTSSpoken = 0;
  liveTTSQueue = [];
  liveTTSSpeaking = false;
  resolveLiveSpeechDrain();
  updateLiveTelemetry();

  try {
    // STT stays active — never abort recognition
    currentQuerySessionId = crypto.randomUUID();
    if (typeof window !== 'undefined') {
      window.currentQuerySessionId = currentQuerySessionId;
    }

    const activeSel = (typeof getActiveModelSelection === 'function' ? getActiveModelSelection() : null)
      || (typeof window !== 'undefined' && typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null);

    const resolvedModel = activeSel?.modelId
      || (typeof resolveSelectedModelId === 'function' ? resolveSelectedModelId() : null)
      || (typeof window !== 'undefined' && typeof window.resolveSelectedModelId === 'function' ? window.resolveSelectedModelId() : '')
      || 'default';

    const resolvedProvider = activeSel?.provider || null;

    const resolvedSessionId = (typeof getCurrentSessionId === 'function' ? getCurrentSessionId() : null)
      || (typeof window !== 'undefined' && window.currentSessionId ? window.currentSessionId : 'default');

    const resolvedLocation = (typeof window !== 'undefined' && window.currentLocation)
      || (typeof localStorage !== 'undefined' && localStorage.getItem('userLocation'))
      || '';

    liveConversationHistory.push({ role: 'user', content: cleanInput });
    if (liveConversationHistory.length > 20) {
      liveConversationHistory = liveConversationHistory.slice(-20);
    }

    await ipcInvoke('chat', {
      model: resolvedModel,
      provider: resolvedProvider,
      messages: [
        {
          role: 'system',
          content: 'You are in Live Voice Mode. Your responses MUST be extremely brief, concise, and conversational. Do not use markdown, lists, or long explanations. Give a short, natural, human-like voice response.'
        },
        ...liveConversationHistory
      ],
      location: resolvedLocation,
      querySessionId: currentQuerySessionId,
      sessionId: resolvedSessionId
    });

  } catch (error) {
    console.error('Live chat error:', error);
    scheduleLiveResponseRender('Error: ' + error);
    updateLiveStatus('Error occurred');

    // CRITICAL: On error, ensure we return to LISTENING so user isn't stuck
    if (isLiveMode && !liveMuted) {
      setLiveState(LIVE_STATE.LISTENING);
    }
  }
}

// Live response listener
// Streaming TTS state
let liveTTSSentenceBuffer = '';
let liveTTSSpoken = 0; // Track how much we've already spoken
let liveTTSQueue = [];
let liveTTSSpeaking = false;
let liveTTSActiveRequests = 0;
let liveTTSGlobalSeq = 1;

function isLivePlaybackActive() {
  return currentLiveState === LIVE_STATE.SPEAKING
    || liveTTSSpeaking
    || liveTTSQueue.length > 0
    || liveTTSActiveRequests > 0
    || speechSynthesis.speaking;
}

function clearLiveTtsStreamingState() {
  liveTTSSentenceBuffer = '';
  liveTTSQueue = [];
  liveTTSSpeaking = false;
  liveTTSActiveRequests = 0;
  liveTTSSpoken = 0;
  liveTTSGlobalSeq = 1;
  stopActiveTtsPlayback();
  resolveLiveSpeechDrain();
  updateLiveTelemetry();
}

// Helper to speak next sentence in queue sequentially
async function speakNextLiveSentence() {
  if (liveTTSSpeaking) return; // Guard against parallel execution of the loop
  liveTTSSpeaking = true;
  updateLiveTelemetry();

  try {
    while (isLiveMode && liveSpeakerOn && liveTTSQueue.length > 0) {
      const sentence = liveTTSQueue.shift();
      updateLiveTelemetry();

      if (!isLiveMode || !sentence || sentence.trim().length === 0) continue;

      const bp = window.blockedPhrases || (window.blockedPhrases = []);
      bp.push(sentence.trim());
      if (bp.length > 50) bp.shift();

      console.log('[LIVE TTS] Speaking sequentially:', sentence.substring(0, 50) + '...');

      liveTTSActiveRequests++;
      const seqId = liveTTSGlobalSeq++;

      try {
        await speakWithActiveTtsEngine(sentence, seqId);
      } catch (e) {
        console.warn('[LIVE TTS] Speak error:', e);
      } finally {
        liveTTSActiveRequests = Math.max(0, liveTTSActiveRequests - 1);
        if (liveTTSActiveRequests === 0 && liveTTSQueue.length === 0) {
          resolveLiveSpeechDrain();
        }
      }
    }
  } finally {
    liveTTSSpeaking = false;
    updateLiveTelemetry();
  }
}

/** Strip <cmd>...</cmd> and <think>...</think> tags from text for clean display and voice TTS. */
function filterCommandsFromText(text) {
  if (!text) return '';
  let str = text;
  if (str && typeof str === 'object') {
    str = str.text || str.Text || str.content || str.chunk || '';
  }
  str = String(str || '');
  if (str.includes('[object Object]')) {
    str = str.replace(/\[object Object\]/g, ' ').trim();
  }
  return str
    .replace(/<think>[\s\S]*?<\/think>/gi, '')
    .replace(/<\/?think>/gi, '')
    .replace(/<cmd>[\s\S]*?<\/cmd>/gi, '')
    .trim();
}

/** Extract <cmd>...</cmd> command blocks from AI response text. */
function extractCommands(text) {
  if (!text) return [];
  const str = typeof text === 'string' ? text : String(text || '');
  const commands = [];
  const cmdRegex = /<cmd>([\s\S]*?)<\/cmd>/gi;
  let match;
  while ((match = cmdRegex.exec(str)) !== null) {
    try {
      const parsed = JSON.parse(match[1]);
      commands.push(parsed);
    } catch (e) {
      console.warn('[CMD] Failed to parse command block:', match[1]);
    }
  }
  return commands;
}

/** Execute extracted commands in live mode. */
async function executeExtractedCommands(commands) {
  if (!commands || commands.length === 0) return;
  if (typeof window !== 'undefined' && typeof window.executeExtractedCommands === 'function') {
    return window.executeExtractedCommands(commands);
  }
  console.log('[LIVE_CMD] executeExtractedCommands called with', commands.length, 'commands');
}

// Helper to safely unwrap Tauri stream events across IPC wrappers
function unwrapLiveStreamEvent(event) {
  if (!event) return { text: null, status: null, isError: false, querySessionId: null, sessionId: null };

  let raw = event.payload !== undefined ? event.payload : event;

  // If double-wrapped or serialized JSON
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('"') && trimmed.endsWith('"'))) {
      try {
        raw = JSON.parse(trimmed);
      } catch (_) {}
    }
  }

  let sessionId = null;
  let querySessionId = null;
  let innerPayload = raw;

  if (raw && typeof raw === 'object') {
    if ('session_id' in raw || 'query_session_id' in raw) {
      sessionId = raw.session_id || null;
      querySessionId = raw.query_session_id || null;
      innerPayload = raw.payload !== undefined ? raw.payload : raw;
    }
  }

  // If innerPayload is also a stringified JSON
  if (typeof innerPayload === 'string') {
    const trimmed = innerPayload.trim();
    if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('"') && trimmed.endsWith('"'))) {
      try {
        innerPayload = JSON.parse(trimmed);
      } catch (_) {}
    }
  }

  if (typeof innerPayload === 'string') {
    return { text: innerPayload, status: null, isError: false, querySessionId, sessionId };
  }

  if (innerPayload && typeof innerPayload === 'object') {
    if (innerPayload.Status !== undefined && typeof innerPayload.Status === 'string') {
      return { text: null, status: innerPayload.Status, isError: false, querySessionId, sessionId };
    }
    if (innerPayload.Event !== undefined || innerPayload.Timing !== undefined) {
      return { text: null, status: null, isError: false, querySessionId, sessionId };
    }
    if (innerPayload.Error !== undefined) {
      return { text: String(innerPayload.Error), status: null, isError: true, querySessionId, sessionId };
    }

    const possibleText = innerPayload.Text ?? innerPayload.text ?? innerPayload.content ?? innerPayload.delta ?? innerPayload.chunk ?? null;
    if (possibleText !== null && possibleText !== undefined) {
      return { text: String(possibleText), status: null, isError: false, querySessionId, sessionId };
    }
  }

  // Never return an object or [object Object]
  return { text: null, status: null, isError: false, querySessionId, sessionId };
}

listen('chat-response', (event) => {
  if (isLiveMode) {
    if (liveInterrupting) {
      return;
    }

    const { text, status, isError, querySessionId } = unwrapLiveStreamEvent(event);

    if (querySessionId && currentQuerySessionId && querySessionId !== currentQuerySessionId) {
      return;
    }

    if (status) {
      updateLiveStatus(status);
      return;
    }

    if (!text || typeof text !== 'string') {
      return;
    }

    liveCurrentResponse += text;
    if (livePendingLatencyStartAt > 0 && liveLatencyMs === 0) {
      liveLatencyMs = performance.now() - livePendingLatencyStartAt;
    }
    // Filter out <cmd> tags from display - user should not see raw commands
    scheduleLiveResponseRender(filterCommandsFromText(liveCurrentResponse));
    updateLiveStatus(isError ? 'Error occurred' : 'AI is responding...');

    // Ensure we're in PROCESSING or SPEAKING state (STT blocked)
    if (currentLiveState === LIVE_STATE.LISTENING) {
      setLiveState(LIVE_STATE.PROCESSING);
    }

    // STREAMING TTS: Speak sentences as they complete
    if (liveSpeakerOn) {
      const cleanText = filterCommandsFromText(liveCurrentResponse);
      let unspoken = cleanText.substring(liveTTSSpoken);

      // LOOP to catch ALL complete sentences in the current buffer
      let foundAny = false;
      let sentenceMatch;
      while ((sentenceMatch = unspoken.match(/^(.+?[.!?\n])\s*/))) {
        const sentence = sentenceMatch[1].trim();
        if (sentence.length > 2) {
          liveTTSSpoken += sentenceMatch[0].length;
          enqueueLiveSpeech(sentence);
          unspoken = cleanText.substring(liveTTSSpoken);
          foundAny = true;
        } else {
          // Skip tiny fragments to avoid infinite loop
          liveTTSSpoken += sentenceMatch[0].length;
          unspoken = cleanText.substring(liveTTSSpoken);
        }
      }

      // Fast first-clause flush: start speaking immediately on a natural pause if no full sentence yet
      if (!foundAny && liveTTSSpoken === 0 && unspoken.length >= 45) {
        const clauseMatch = unspoken.match(/^(.{25,}?[,;:\u2014])\s+/);
        if (clauseMatch) {
          const clause = clauseMatch[1].trim();
          liveTTSSpoken += clauseMatch[0].length;
          enqueueLiveSpeech(clause);
          foundAny = true;
        }
      }

      // Start speaking if not already and we found something to say
      if (foundAny && !liveTTSSpeaking && liveTTSQueue.length > 0) {
        setLiveState(LIVE_STATE.SPEAKING);
        speakNextLiveSentence();
      }
    }
  }
});

listen('chat-done', async () => {
  if (liveInterrupting) {
    return;
  }
  if (isLiveMode && liveCurrentResponse) {
    // Populate historical buffer for robust echo cancellation in next turn
    liveLastCommittedTranscript = liveCurrentResponse;
    liveLastCommittedAt = Date.now();

    const cleanAssistantReply = filterCommandsFromText(liveCurrentResponse);
    if (cleanAssistantReply) {
      liveConversationHistory.push({ role: 'assistant', content: cleanAssistantReply });
      if (liveConversationHistory.length > 20) {
        liveConversationHistory = liveConversationHistory.slice(-20);
      }
    }

    // LIVE MODE COMMAND EXECUTION
    const livePendingCmds = extractCommands(liveCurrentResponse);

    if (livePendingCmds.length > 0) {
      console.log(`[LIVE] Detected ${livePendingCmds.length} commands in live response. Executing...`);
      updateLiveStatus('Executing commands...');

      // Execute commands before TTS (Live Mode special case: use forceState)
      try {
        // Live Mode bypasses normal state flow - force to COMMAND_PENDING
        await AppState.forceState(UI_STATE.COMMAND_PENDING);

        // Call executeExtractedCommands which sets pending job and transitions to EXECUTING
        await executeExtractedCommands(livePendingCmds);

        // Wait for job to complete (poll for state change)
        await new Promise(resolve => {
          const checkInterval = setInterval(() => {
            if (AppState.state !== UI_STATE.EXECUTING) {
              clearInterval(checkInterval);
              resolve();
            }
          }, 100);
          // Timeout after 60s
          setTimeout(() => {
            clearInterval(checkInterval);
            resolve();
          }, 60000);
        });

        console.log('[LIVE] Command execution finished');
      } catch (e) {
        console.error('[LIVE] Command execution error:', e);
      }
    }

    // MEMORY UPDATES: Check for [MEMORY_UPDATE: ...] markers in AI response
    await processMemoryUpdates(liveCurrentResponse);

    // TTS: Speak any remaining unspoken text (if speaker is on)
    if (liveSpeakerOn) {
      const cleanText = filterCommandsFromText(liveCurrentResponse);
      const remaining = cleanText.substring(liveTTSSpoken).trim();

      // Queue any remaining text that wasn't spoken during streaming
      if (remaining.length > 2) {
        console.log('[LIVE TTS] Speaking remaining:', remaining.substring(0, 50) + '...');
        enqueueLiveSpeech(remaining);
        if (!liveTTSSpeaking) {
          setLiveState(LIVE_STATE.SPEAKING);
          speakNextLiveSentence();
        }
      }

      try {
        await waitForLiveSpeechDrain();
        console.log('[LIVE] Audio drain complete.');
      } catch (e) {
        console.error('[LIVE] Audio drain error:', e);
      }
    } // <--- RE-ADD MISSING BRACE FOR if (liveSpeakerOn)

    // Reset streaming TTS state
    if (isLiveMode) {
      liveTTSSpoken = 0;
      liveTTSQueue = [];
      liveTTSSpeaking = false;
      livePanel.classList.remove('speaking');

      if (!liveMuted) {
        setLiveState(LIVE_STATE.LISTENING);
        updateLiveStatus('Listening...');
      } else {
        setLiveState(LIVE_STATE.IDLE);
      }
    }
  } else if (isLiveMode) {
    livePanel.classList.remove('speaking');
    // No TTS - go directly back to LISTENING
    if (!liveMuted) {
      setLiveState(LIVE_STATE.LISTENING);
    }
  }
});

function fallbackToBrowserTTS(text) {
  console.log('[TTS] Fallback using current engine...');
  speakWithActiveTtsEngine(text).then(() => {
    livePanel.classList.remove('speaking');
    if (isLiveMode && !liveMuted) {
      setLiveState(LIVE_STATE.LISTENING);
    } else {
      setLiveState(LIVE_STATE.IDLE);
    }
  }).catch(e => {
    console.error('[TTS] Fallback failed:', e);
    livePanel.classList.remove('speaking');
    setLiveState(LIVE_STATE.IDLE);
  });
}

async function interruptLiveForDuplex(transcript, options = {}) {
  const preserveTranscript = options.preserveTranscript === true;
  liveInterrupting = true;
  currentQuerySessionId = null;
  if (typeof window !== 'undefined') {
    window.currentQuerySessionId = null;
  }

  try {
    clearLiveTtsStreamingState();
    await stopActiveTtsPlayback();
    livePanel.classList.remove('speaking');
    livePanel.classList.remove('thinking');

    const incoming = (typeof transcript === 'string') ? transcript.trim() : '';
    if (incoming.length >= 2 && !isEcho(incoming)) {
      accumulatedTranscript = (accumulatedTranscript + ' ' + incoming).trim();
    } else if (!preserveTranscript && incoming.length === 0 && accumulatedTranscript.length < 2) {
      accumulatedTranscript = '';
    }

    if (liveSilenceTimer) {
      clearTimeout(liveSilenceTimer);
      liveSilenceTimer = null;
    }

    if (accumulatedTranscript.length >= 2) {
      setLiveTranscriptDisplay(accumulatedTranscript);
    } else if (!preserveTranscript && accumulatedTranscript.length < 2) {
      setLiveTranscriptDisplay('', 'hint');
    }

    try {
      await ipcInvoke('interrupt_live');
    } catch (e) {
      console.warn('[LIVE] Duplex interrupt error:', e);
    }
  } finally {
    liveInterrupting = false;
  }

  if (isLiveMode && !liveMuted) {
    setLiveState(LIVE_STATE.LISTENING);
    updateLiveStatus('Listening...');

    if (accumulatedTranscript.trim().length >= 2) {
      const wordCount = accumulatedTranscript.split(/\s+/).length;
      const threshold = wordCount < 5 ? 350 : 450;
      liveSilenceTimer = setTimeout(() => {
        if (isLiveMode && currentLiveState === LIVE_STATE.LISTENING && accumulatedTranscript.trim().length > 0) {
          const textToSend = accumulatedTranscript.trim();
          accumulatedTranscript = '';
          liveConversationTurn += 1;
          updateLiveTelemetry();
          processLiveInput(textToSend);
        }
      }, threshold);
    }
  }

  console.log('[DUPLEX] Barge-in complete. Active accumulated transcript:', accumulatedTranscript);
}

function handleLiveRecognitionFinal(transcript) {
  if (!isLiveMode) return;
  const cleanTranscript = transcript.trim();
  if (cleanTranscript.length < 2) return;

  handleSpeechResult(cleanTranscript);
}

// UNIFIED SPEECH HANDLER (V7): Accumulate results and wait for silence before chat
function handleSpeechResult(transcript) {
  if (!isLiveMode || liveMuted) return;
  if (wakeWordTimeout) {
    clearTimeout(wakeWordTimeout);
    wakeWordTimeout = null;
  }

  let text = transcript;
  if (text && typeof text === 'object') {
    text = text.text || text.transcript || text.data || text.result || '';
  }
  if (typeof text === 'string') {
    const trimmed = text.trim();
    if (trimmed.startsWith('{') && trimmed.endsWith('}')) {
      try {
        const parsed = JSON.parse(trimmed);
        text = parsed.text || parsed.transcript || text;
      } catch (_) {}
    }
  }
  text = typeof text === 'string' ? text.trim() : '';
  if (text.includes('[object Object]')) {
    text = text.replace(/\[object Object\]/g, ' ').trim();
  }
  if (text.length < 2) return;
  if (isEcho(text)) {
    console.debug('[SPEECH] Final echo suppressed:', text);
    return;
  }

  console.log('[SPEECH] Received:', text);

  // Accumulate partials into running transcript
  accumulatedTranscript = (accumulatedTranscript + ' ' + text).trim();

  // Display accumulated transcript in live panel
  setLiveTranscriptDisplay(accumulatedTranscript);
  if (liveScrollContainer) liveScrollContainer.scrollTop = liveScrollContainer.scrollHeight;
  updateLiveTelemetry();

  // Native STT results are trusted. If speech lands while the AI is speaking OR processing,
  // interrupt immediately and preserve this transcript without clobbering the silence timer.
  if ((currentLiveState === LIVE_STATE.SPEAKING || currentLiveState === LIVE_STATE.PROCESSING) && !liveInterrupting) {
    interruptLiveForDuplex('', { preserveTranscript: true })
      .catch(e => console.warn('[LIVE] Native transcript interrupt failed:', e));
    return;
  }

  // Reset silence debounce timer
  if (liveSilenceTimer) clearTimeout(liveSilenceTimer);

  // Short coalesce window: Rust STT already applies endpointing
  const wordCount = accumulatedTranscript.split(/\s+/).length;
  const threshold = wordCount < 3 ? 120 : 180;

  liveSilenceTimer = setTimeout(async () => {
    if (isLiveMode && currentLiveState === LIVE_STATE.LISTENING && accumulatedTranscript.trim().length > 0) {
      console.log('[LIVE_STT] Silence threshold reached. Triggering chat...');
      const textToSend = accumulatedTranscript.trim();
      accumulatedTranscript = '';
      liveConversationTurn += 1;
      updateLiveTelemetry();
      processLiveInput(textToSend);
    } else if (isLiveMode && (currentLiveState === LIVE_STATE.PROCESSING || currentLiveState === LIVE_STATE.SPEAKING)) {
      console.log('[LIVE_STT] User spoke during active turn. Interrupting for duplex response...');
      const textToSend = accumulatedTranscript.trim();
      accumulatedTranscript = '';
      await interruptLiveForDuplex(textToSend, { preserveTranscript: true });
      if (textToSend.length >= 2) {
        liveConversationTurn += 1;
        updateLiveTelemetry();
        processLiveInput(textToSend);
      }
    }
  }, threshold);
}

// BACKEND STT: Listen for native offline Vosk transcriptions.
listen('smart-stt-result', (event) => {
  handleSpeechResult(event.payload);
});

listen('smart-stt-partial', (event) => {
  if (!isLiveMode || liveMuted || currentLiveState === LIVE_STATE.IDLE) return;
  if (wakeWordTimeout) {
    clearTimeout(wakeWordTimeout);
    wakeWordTimeout = null;
  }
  let partial = event.payload;
  if (partial && typeof partial === 'object') {
    partial = partial.text || partial.partial || partial.transcript || '';
  }
  partial = typeof partial === 'string' ? partial.trim() : '';
  if (partial.includes('[object Object]')) {
    partial = partial.replace(/\[object Object\]/g, ' ').trim();
  }
  if (partial.length < 2 || isEcho(partial)) return;
  setLiveTranscriptDisplay(partial);
});

listen('smart-live-error', (event) => {
  console.error('[SMART_LIVE]', event.payload);
  if (isLiveMode) {
    updateLiveStatus('Native voice setup error');
  }
});

listen('smart-live-warning', (event) => {
  console.warn('[SMART_LIVE]', event.payload);
});

// SMART BARGE-IN: Verified user talk-over speech detection during active TTS playback
listen('smart-barge-in', (event) => {
  lastBargeInTime = Date.now();
  if (isLiveMode && (currentLiveState === LIVE_STATE.SPEAKING || isLivePlaybackActive())) {
    console.log('[SMART_BARGE_IN] Verified user speech detected over speaker output. Immediate duplex interruption triggered.');
    const orb = getVoiceOrbInstance();
    if (orb) {
      orb.triggerShockwave();
      orb.setState(LIVE_STATE.INTERRUPTED);
    }
    interruptLiveForDuplex('', { preserveTranscript: true })
      .catch(e => console.warn('[LIVE] Smart barge-in interrupt error:', e));
  }
});

function handleLiveTtsStart() {
  if (liveInterrupting) return;
  if (isLiveMode && liveSpeakerOn) {
    setLiveState(LIVE_STATE.SPEAKING);
    updateLiveStatus('Speaking...');
  }
}

function handleLiveTtsDone() {
  if (liveInterrupting) {
    if (isLiveMode && !liveMuted) {
      setLiveState(LIVE_STATE.LISTENING);
      updateLiveStatus('Listening...');
    }
    return;
  }
  if (isLiveMode) {
    console.log('[LIVE] TTS speech done');
    lastTtsEndTime = Date.now();
    recordAssistantSpeech(liveCurrentResponse || liveLastCommittedTranscript);

    if (liveTTSSpeaking || liveTTSQueue.length > 0) {
      setLiveState(LIVE_STATE.SPEAKING);
      updateLiveStatus('Speaking...');
    } else if (currentLiveState === LIVE_STATE.SPEAKING) {
      setLiveState(LIVE_STATE.LISTENING);
    }
  }
}

function handleLiveTtsError(payload) {
  console.warn('[LIVE] Received TTS error from engine:', payload);
  if (liveInterrupting) {
    if (isLiveMode && !liveMuted) {
      setLiveState(LIVE_STATE.LISTENING);
      updateLiveStatus('Listening...');
    }
    return;
  }
  setLiveState(LIVE_STATE.LISTENING);
}

// SMART BARGE-IN: Reset filter when speech completes or fails
listen('tts-speech-start', () => {
  handleLiveTtsStart();
});

listen('tts-speech-done', () => {
  handleLiveTtsDone();
});

listen('tts-speech-error', (event) => {
  handleLiveTtsError(event.payload);
});

function syncLiveStateFromRust(event) {
  const rustState = event.payload;
  console.log('[DUPLEX] Rust state:', rustState);

  // Sync JS state with Rust state
  if (rustState === 'LISTENING') {
    setLiveState(LIVE_STATE.LISTENING);
  } else if (rustState === 'SPEAKING') {
    setLiveState(LIVE_STATE.SPEAKING);
  } else if (rustState === 'THINKING' || rustState === 'PROCESSING') {
    setLiveState(LIVE_STATE.PROCESSING);
  } else if (rustState === 'IDLE') {
    setLiveState(LIVE_STATE.IDLE);
  }
}

// Listen for Rust voice state changes
listen('voice-state-change', syncLiveStateFromRust);

// Wake Word Detection - hands-free activation
let wakeWordEnabled = localStorage.getItem('wakeWordEnabled') === 'true';
let wakeWordTimeout = null;
const WAKE_TIMEOUT_MS = 7000; // Auto-stop after 7 seconds of silence

// Play wake chime when detected
function playWakeChime() {
  try {
    const audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const oscillator = audioCtx.createOscillator();
    const gainNode = audioCtx.createGain();

    oscillator.connect(gainNode);
    gainNode.connect(audioCtx.destination);

    // Pleasant two-note chime
    oscillator.frequency.setValueAtTime(880, audioCtx.currentTime); // A5
    oscillator.frequency.setValueAtTime(1046.5, audioCtx.currentTime + 0.1); // C6

    gainNode.gain.setValueAtTime(0.3, audioCtx.currentTime);
    gainNode.gain.exponentialRampToValueAtTime(0.01, audioCtx.currentTime + 0.3);

    oscillator.start(audioCtx.currentTime);
    oscillator.stop(audioCtx.currentTime + 0.3);
  } catch (e) {
    console.log('[WAKE] Chime error:', e);
  }
}

// Show wake toast notification
function showWakeToast(phrase) {
  const toast = document.createElement('div');
  toast.className = 'wake-toast';
  toast.innerHTML = `
    <span class="wake-icon">🎤</span>
    <span class="wake-text">Wake phrase detected: "${phrase}"</span>
  `;
  toast.style.cssText = `
    position: fixed;
    top: 20px;
    left: 50%;
    transform: translateX(-50%);
    background: linear-gradient(135deg, rgba(0, 212, 255, 0.9), rgba(0, 150, 200, 0.9));
    color: white;
    padding: 12px 24px;
    border-radius: 12px;
    font-size: 14px;
    z-index: 10000;
    display: flex;
    align-items: center;
    gap: 10px;
    animation: wakeSlideIn 0.3s ease-out;
    box-shadow: 0 4px 20px rgba(0, 212, 255, 0.4);
  `;

  // Add animation keyframes if not already present
  if (!document.getElementById('wake-toast-styles')) {
    const style = document.createElement('style');
    style.id = 'wake-toast-styles';
    style.textContent = `
      @keyframes wakeSlideIn {
        from { transform: translateX(-50%) translateY(-20px); opacity: 0; }
        to { transform: translateX(-50%) translateY(0); opacity: 1; }
      }
      @keyframes wakeSlideOut {
        from { transform: translateX(-50%) translateY(0); opacity: 1; }
        to { transform: translateX(-50%) translateY(-20px); opacity: 0; }
      }
    `;
    document.head.appendChild(style);
  }

  document.body.appendChild(toast);

  setTimeout(() => {
    toast.style.animation = 'wakeSlideOut 0.3s ease-out forwards';
    setTimeout(() => toast.remove(), 300);
  }, 2000);
}

listen('wake-word-detected', (event) => {
  console.log('[WAKE] Detected:', event.payload);

  const { phrase_detected, transcript } = event.payload;

  // Skip if already in live mode
  if (isLiveMode) {
    console.log('[WAKE] Already in live mode, ignoring');
    return;
  }

  // Play chime and show toast
  playWakeChime();
  showWakeToast(phrase_detected);

  // Auto-start live mode
  console.log('[WAKE] Activating live mode...');
  startLiveMode();

  // Set timeout to auto-stop if no input
  if (wakeWordTimeout) clearTimeout(wakeWordTimeout);
  wakeWordTimeout = setTimeout(() => {
    if (isLiveMode && currentLiveState === LIVE_STATE.LISTENING) {
      console.log('[WAKE] Timeout - no speech detected, returning to wake mode');
      stopLiveMode();
      // Resume wake listener
      ipcInvoke('resume_wake_listener').catch(e => console.log('[WAKE] Resume error:', e));
    }
  }, WAKE_TIMEOUT_MS);

  // Pause wake listener while in live mode (prevent double detection)
  ipcInvoke('pause_wake_listener').catch(e => console.log('[WAKE] Pause error:', e));
});

// Start wake listener on app load if enabled
document.addEventListener('DOMContentLoaded', () => {
  if (wakeWordEnabled) {
    console.log('[WAKE] Auto-starting wake listener...');
    setTimeout(() => {
      ipcInvoke('start_wake_listener').catch(e => console.log('[WAKE] Start error:', e));
    }, 3000); // Delay to let app fully initialize
  }
});

// Toggle wake word from settings
function toggleWakeWord(enabled) {
  wakeWordEnabled = enabled;
  localStorage.setItem('wakeWordEnabled', enabled);

  if (enabled) {
    ipcInvoke('start_wake_listener').catch(e => console.log('[WAKE] Start error:', e));
  } else {
    ipcInvoke('stop_wake_listener').catch(e => console.log('[WAKE] Stop error:', e));
  }
}

// Event listeners
// Live mode is now triggered via unified action button
liveCloseBtn.onclick = () => stopLiveMode();
liveEndBtn.onclick = () => stopLiveMode();

liveMuteBtn.onclick = () => {
  liveMuted = !liveMuted;
  liveMuteBtn.classList.toggle('muted', liveMuted);

  if (liveMuted) {
    if (liveRecognition) liveRecognition.abort();
    stopActiveTtsPlayback().catch(() => { });
    ipcInvoke('stop_smart_live').catch(e => console.warn('[LIVE] Stop smart live error on mute:', e));
    updateLiveStatus('Muted');
  } else {
    // User wants to speak - INSTANTLY stop TTS
    stopActiveTtsPlayback().catch(() => { });
    livePanel.classList.remove('speaking');
    const voiceMode = localStorage.getItem('voiceMode') || 'hybrid';
    let engineToUse = 'adaptive-hybrid';
    if (voiceMode === 'offline') {
      engineToUse = 'windows-wvs';
    } else if (voiceMode === 'online') {
      engineToUse = 'whisper-api';
    }
    ipcInvoke('start_smart_live', { engine: engineToUse }).catch(e => console.warn('[LIVE] Start smart live error on unmute:', e));

    if (isLiveMode) {
      setLiveState(LIVE_STATE.LISTENING);
      updateLiveStatus('Listening...');
    }
  }
};

liveSpeakerBtn.onclick = () => {
  liveSpeakerOn = !liveSpeakerOn;
  liveSpeakerBtn.classList.toggle('active', liveSpeakerOn);
  if (!liveSpeakerOn) {
    stopActiveTtsPlayback().catch(() => { });
    // If we were speaking, go back to listening
    if (currentLiveState === LIVE_STATE.SPEAKING) {
      setLiveState(LIVE_STATE.LISTENING);
    }
  }
};

// Allow clicking anywhere on the live panel to interrupt TTS
document.getElementById('live-panel')?.addEventListener('click', async (e) => {
  // Only if clicking on the main content area (not buttons or scroll container's interactive parts if any)
  if (e.target.closest('.live-controls') || e.target.closest('.live-header') || e.target.tagName === 'BUTTON') return;

  // If currently speaking OR thinking, allow interruption to return to listening
  if (currentLiveState === LIVE_STATE.PROCESSING || isLivePlaybackActive()) {
    console.log('[LIVE] Manual click interruption triggered');

    await interruptLiveForDuplex('');

    // 3. UI feedback
    if (isLiveMode && !liveMuted) {
      livePanel.classList.add('interrupted');
      setTimeout(() => livePanel.classList.remove('interrupted'), 300);

      setLiveState(LIVE_STATE.LISTENING);
      updateLiveStatus('Interrupted by click');
    }
  }
});


// Listen for real-time microphone volume from Rust cpal/WASAPI
listen('assistant-volume-update', (event) => {
  const rms = typeof event.payload === 'number' ? event.payload : 0.0;
  if (isLiveMode && !liveMuted) {
    try {
      getVoiceOrbInstance().setVolume(rms);
    } catch (e) { }
  }
});

export function initLiveConsole(deps = {}) {
  // Expose functions and state on window
  window.isLiveMode = isLiveMode;
  window.startLiveMode = startLiveMode;
  window.stopLiveMode = stopLiveMode;
  window.startLiveWorkflowStep = startLiveWorkflowStep;
  window.finishLiveWorkflowStep = finishLiveWorkflowStep;
  window.handleToolStartForWorkflow = handleToolStartForWorkflow;
  window.handleToolFinishForWorkflow = handleToolFinishForWorkflow;
  window.appendLiveConsoleOutput = appendLiveConsoleOutput;
  window.updateAgentActivity = updateAgentActivity;
  window.interruptLiveForDuplex = interruptLiveForDuplex;
  window.LIVE_STATE = LIVE_STATE;
  window.startSystemSpeechRecognition = startSystemSpeechRecognition;
  window.stopSystemSpeechRecognition = stopSystemSpeechRecognition;

  // Wire View Mode Switch (Hologram vs Operator Grid)
  const tabHologramBtn = document.getElementById('live-tab-hologram-btn');
  const tabConsoleBtn = document.getElementById('live-tab-console-btn');
  const hologramStage = document.getElementById('live-hologram-stage');
  const operatorGrid = document.getElementById('live-operator-grid') || document.querySelector('.live-workspace-grid');

  if (tabHologramBtn && tabConsoleBtn) {
    tabHologramBtn.onclick = (e) => {
      e.stopPropagation();
      tabHologramBtn.classList.add('active');
      tabConsoleBtn.classList.remove('active');
      if (hologramStage) hologramStage.classList.remove('hidden');
      if (operatorGrid) operatorGrid.classList.add('hidden');
      try { getVoiceOrbInstance().handleResize(); } catch (err) { }
    };

    tabConsoleBtn.onclick = (e) => {
      e.stopPropagation();
      tabConsoleBtn.classList.add('active');
      tabHologramBtn.classList.remove('active');
      if (hologramStage) hologramStage.classList.add('hidden');
      if (operatorGrid) operatorGrid.classList.remove('hidden');
    };
  }

  // Wire Voice Action Suggestion Chips
  document.querySelectorAll('.hologram-action-chip').forEach(chip => {
    chip.onclick = (e) => {
      e.stopPropagation();
      const cmd = chip.dataset.cmd;
      if (cmd && isLiveMode) {
        setLiveTranscriptDisplay(cmd);
        processLiveInput(cmd);
      }
    };
  });

  Object.defineProperty(window, 'isLiveMode', {
    get() { return isLiveMode; },
    set(val) { isLiveMode = val; },
    configurable: true
  });

  Object.defineProperty(window, 'liveCurrentResponse', {
    get() { return liveCurrentResponse; },
    set(val) { liveCurrentResponse = val; },
    configurable: true
  });
}

export function setLiveCurrentResponse(val) {
  liveCurrentResponse = val;
  if (typeof window !== 'undefined') window.liveCurrentResponse = val;
}

export {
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
};
