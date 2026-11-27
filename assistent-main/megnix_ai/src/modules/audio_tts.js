/**
 * Audio TTS (Text-to-Speech) & Playback Queue Module
 * Handles browser and backend TTS speech synthesis, prosody inference,
 * neural voice loading, audio queue sequencing, and message bubble speech triggers.
 * Extracted from main.js into a modular component.
 */

import {
  currentTTSEngine,
  ttsSettingsLoaded,
  setCurrentTTSEngine,
  setTTSSettingsLoaded
} from './settings_voice.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error(`[TTS] Tauri invoke is not available for ${args[0] || 'call'}`));
};
const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};
const showToast = (msg, type) => (typeof window.showToast === 'function' ? window.showToast(msg, type) : console.log(msg));
let blockedPhrases = window.blockedPhrases || (window.blockedPhrases = []);

// ============================================================
// PART 1: BROWSER VOICE LOADING & LANGUAGE DETECTION
// ============================================================
// Text-to-Speech Setup - Prioritize high-quality neural voices
let voices = [];
let selectedVoice = null;

// Priority list: Best quality voices first (Microsoft Neural > Google > Standard)
const voicePriority = [
  'Microsoft Aria',      // Windows 11 neural voice (best)
  'Microsoft Jenny',     // Windows 11 neural voice
  'Microsoft Guy',       // Windows 11 neural voice
  'Microsoft Ana',       // Windows neural
  'Google US English',   // Chrome's high-quality voice
  'Google UK English',
  'Microsoft Zira',      // Windows standard (better than David)
  'Microsoft David',     // Windows standard
  'Samantha',            // macOS
  'Alex'                 // macOS fallback
];

function loadVoices() {
  voices = speechSynthesis.getVoices();
  if (voices.length > 0) {
    console.log('[TTS] Available voices:', voices.map(v => v.name).join(', '));

    const savedWebVoiceName = localStorage.getItem('webTtsVoiceName');
    if (savedWebVoiceName) {
      const savedVoice = voices.find(v => v.name === savedWebVoiceName);
      if (savedVoice) {
        selectedVoice = savedVoice;
        console.log('[TTS] Restored saved browser voice:', selectedVoice.name);
        return;
      }
    }

    // FALLBACK: Find the best voice from our priority list
    for (const preferred of voicePriority) {
      const found = voices.find(v => v.name.toLowerCase().includes(preferred.toLowerCase()));
      if (found) {
        selectedVoice = found;
        console.log('[TTS] Auto-selected voice:', found.name);
        break;
      }
    }

    // Last resort fallback to any English voice
    if (!selectedVoice) {
      selectedVoice = voices.find(v => v.lang.startsWith('en')) || voices[0];
      console.log('[TTS] Fallback voice:', selectedVoice?.name);
    }
  }
}

loadVoices();
// Unified voice change handler with debouncing to prevent excessive IPC calls & UI flashes
let onVoicesChangedDebounceTimer = null;
speechSynthesis.onvoiceschanged = () => {
  loadVoices();
  if (onVoicesChangedDebounceTimer) clearTimeout(onVoicesChangedDebounceTimer);
  onVoicesChangedDebounceTimer = setTimeout(() => {
    if (typeof loadVoiceSettings === 'function' && document.getElementById('voice-submenu')?.classList.contains('active')) {
      loadVoiceSettings({ silent: true });
    }
  }, 1500);
};

// TTS Language - stores selected language for multi-language support
let ttsLanguage = localStorage.getItem('ttsLanguage') || 'en';

// Emoji regex pattern - matches most emoji ranges
const EMOJI_REGEX = /[\u{1F600}-\u{1F64F}]|[\u{1F300}-\u{1F5FF}]|[\u{1F680}-\u{1F6FF}]|[\u{1F1E0}-\u{1F1FF}]|[\u{2600}-\u{26FF}]|[\u{2700}-\u{27BF}]|[\u{1F900}-\u{1F9FF}]|[\u{1FA00}-\u{1FA6F}]|[\u{231A}-\u{231B}]|[\u{23E9}-\u{23F3}]|[\u{23F8}-\u{23FA}]|[\u{25AA}-\u{25AB}]|[\u{25B6}]|[\u{25C0}]|[\u{25FB}-\u{25FE}]|[\u{2614}-\u{2615}]|[\u{2648}-\u{2653}]|[\u{267F}]|[\u{2693}]|[\u{26A1}]|[\u{26AA}-\u{26AB}]|[\u{26BD}-\u{26BE}]|[\u{26C4}-\u{26C5}]|[\u{26CE}]|[\u{26D4}]|[\u{26EA}]|[\u{26F2}-\u{26F3}]|[\u{26F5}]|[\u{26FA}]|[\u{26FD}]|[\u{2702}]|[\u{2705}]|[\u{2708}-\u{270D}]|[\u{270F}]|[\u{2712}]|[\u{2714}]|[\u{2716}]|[\u{271D}]|[\u{2721}]|[\u{2728}]|[\u{2733}-\u{2734}]|[\u{2744}]|[\u{2747}]|[\u{274C}]|[\u{274E}]|[\u{2753}-\u{2755}]|[\u{2757}]|[\u{2763}-\u{2764}]|[\u{2795}-\u{2797}]|[\u{27A1}]|[\u{27B0}]|[\u{27BF}]|[\u{2934}-\u{2935}]|[\u{2B05}-\u{2B07}]|[\u{2B1B}-\u{2B1C}]|[\u{2B50}]|[\u{2B55}]|[\u{3030}]|[\u{303D}]|[\u{3297}]|[\u{3299}]/gu;

// Strip emojis from text for clean TTS output
function stripEmojis(text) {
  return text.replace(EMOJI_REGEX, '').replace(/\s+/g, ' ').trim();
}

// Get voices filtered by language code (e.g., 'en', 'hi', 'es')
function getVoicesForLanguage(langCode) {
  return voices.filter(v => v.lang.toLowerCase().startsWith(langCode.toLowerCase()));
}

// Auto-detect language from text based on Unicode script ranges
function detectLanguage(text) {
  const scripts = {
    // Indian scripts
    devanagari: /[\u0900-\u097F]/g,    // Hindi, Marathi, Sanskrit
    tamil: /[\u0B80-\u0BFF]/g,          // Tamil
    telugu: /[\u0C00-\u0C7F]/g,         // Telugu
    kannada: /[\u0C80-\u0CFF]/g,        // Kannada
    malayalam: /[\u0D00-\u0D7F]/g,      // Malayalam
    bengali: /[\u0980-\u09FF]/g,        // Bengali
    gujarati: /[\u0A80-\u0AFF]/g,       // Gujarati
    gurmukhi: /[\u0A00-\u0A7F]/g,       // Punjabi
    odia: /[\u0B00-\u0B7F]/g,           // Odia

    // East Asian
    cjk: /[\u4E00-\u9FFF]/g,            // Chinese
    hiragana: /[\u3040-\u309F]/g,       // Japanese
    katakana: /[\u30A0-\u30FF]/g,       // Japanese
    hangul: /[\uAC00-\uD7AF]/g,         // Korean

    // Middle Eastern
    arabic: /[\u0600-\u06FF]/g,         // Arabic
    hebrew: /[\u0590-\u05FF]/g,         // Hebrew

    // European
    cyrillic: /[\u0400-\u04FF]/g,       // Russian
    greek: /[\u0370-\u03FF]/g,          // Greek
    thai: /[\u0E00-\u0E7F]/g,           // Thai
  };

  const counts = {};
  for (const [script, regex] of Object.entries(scripts)) {
    const matches = text.match(regex);
    counts[script] = matches ? matches.length : 0;
  }

  // Find dominant script
  const dominant = Object.entries(counts).sort((a, b) => b[1] - a[1])[0];

  if (dominant && dominant[1] > 3) {
    const scriptToLang = {
      devanagari: 'hi-IN',
      tamil: 'ta-IN',
      telugu: 'te-IN',
      kannada: 'kn-IN',
      malayalam: 'ml-IN',
      bengali: 'bn-IN',
      gujarati: 'gu-IN',
      gurmukhi: 'pa-IN',
      odia: 'or-IN',
      cjk: 'zh-CN',
      hiragana: 'ja-JP',
      katakana: 'ja-JP',
      hangul: 'ko-KR',
      arabic: 'ar-SA',
      hebrew: 'he-IL',
      cyrillic: 'ru-RU',
      greek: 'el-GR',
      thai: 'th-TH',
    };
    return scriptToLang[dominant[0]] || 'en-US';
  }

  return 'en-US'; // Default to English
}

// Get best voice for detected language
function getVoiceForLanguage(langCode) {
  const langVoices = voices.filter(v => v.lang.toLowerCase().startsWith(langCode.split('-')[0].toLowerCase()));
  // Prefer Microsoft voices if available
  const msVoice = langVoices.find(v => v.name.includes('Microsoft'));
  return msVoice || langVoices[0] || selectedVoice;
}


// ============================================================
// PART 2: TTS PLAYBACK QUEUE & SYNTHESIS CONTROLS
// ============================================================
// Global state for TTS
let currentSpeakingButton = null;
let currentWebUtterance = null;
let currentWebUtteranceToken = 0;

function setTtsButtonState(button, isSpeaking) {
  if (!button) return;
  const speakerSvg = `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg>`;
  const stopSvg = `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><rect x="4" y="4" width="16" height="16" rx="2" ry="2"></rect></svg>`;

  if (button.classList.contains('action-icon-btn')) {
    if (isSpeaking) {
      button.innerHTML = stopSvg.replace('style="', 'style="margin-right: 4px; ') + '<span>Stop</span>';
    } else {
      button.innerHTML = speakerSvg.replace('style="', 'style="margin-right: 4px; ') + '<span>Speak</span>';
    }
  } else {
    button.innerHTML = isSpeaking ? stopSvg : speakerSvg;
  }
}

function resetCurrentSpeakingButton() {
  if (currentSpeakingButton) {
    currentSpeakingButton.classList.remove('speaking');
    setTtsButtonState(currentSpeakingButton, false);
    currentSpeakingButton = null;
  }
  document.querySelectorAll('.message-action-btn.tts-trigger.speaking, .ca-tts-btn.speaking').forEach(btn => {
    btn.classList.remove('speaking');
    setTtsButtonState(btn, false);
  });
}

function getCurrentTtsEngine() {
  const engineSelect = document.getElementById('tts-engine-select');
  const voiceMenuOpen = document.getElementById('voice-submenu')?.classList.contains('active');
  const selected = engineSelect && (ttsSettingsLoaded || voiceMenuOpen || engineSelect.dataset.settingsLoaded === 'true')
    ? engineSelect.value
    : null;
  const engine = selected || currentTTSEngine || localStorage.getItem('ttsEngine') || 'windows';
  setCurrentTTSEngine(engine);
  return engine;
}

function normalizeTtsText(text) {
  let raw = text;
  if (raw && typeof raw === 'object') {
    raw = raw.Text || raw.text || raw.content || raw.chunk || raw.delta || '';
  }
  let str = String(raw || '');
  if (str.includes('[object Object]')) {
    str = str.replace(/\[object Object\]/g, ' ').trim();
  }
  return str
    .replace(/<[^>]*>/g, '')
    .replace(/[\u{1F600}-\u{1F64F}]/gu, '')
    .replace(/[\u{1F300}-\u{1F5FF}]/gu, '')
    .replace(/[\u{1F680}-\u{1F6FF}]/gu, '')
    .replace(/[\u{1F1E0}-\u{1F1FF}]/gu, '')
    .replace(/[\u{2600}-\u{26FF}]/gu, '')
    .replace(/[\u{2700}-\u{27BF}]/gu, '')
    .replace(/[\u{1F900}-\u{1F9FF}]/gu, '')
    .replace(/[\u{1FA00}-\u{1FA6F}]/gu, '')
    .replace(/[^\p{L}\p{M}\p{N}\s.,!?;:'"()\-]/gu, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

function inferTtsProsody(text) {
  const value = String(text || '').trim();
  const profile = {
    rate: 1.0,
    pitch: 1.0,
    volume: 1.0
  };

  if (!value) return profile;

  const isQuestion = /\?\s*$/.test(value);
  const isExcited = /!\s*$/.test(value) || /\b(great|awesome|excellent|nice|perfect|done)\b/i.test(value);
  const isCareful = /\b(sorry|unfortunately|careful|warning|failed|error|issue|problem)\b/i.test(value);
  const isLong = value.length > 180;

  if (isQuestion) {
    profile.pitch += 0.06;
  }
  if (isExcited) {
    profile.rate += 0.04;
    profile.pitch += 0.08;
  }
  if (isCareful) {
    profile.rate -= 0.06;
    profile.pitch -= 0.04;
  }
  if (isLong) {
    profile.rate -= 0.03;
  }

  profile.rate = Math.max(0.82, Math.min(1.18, profile.rate));
  profile.pitch = Math.max(0.82, Math.min(1.18, profile.pitch));
  return profile;
}

function stripHiddenSystemContext(text = '') {
  const content = typeof text === 'string' ? text : String(text ?? '');
  const contextRegex = /^\[System Context:[\s\S]*?\]\n\n/;
  if (contextRegex.test(content)) {
    return content.replace(contextRegex, '').trimStart();
  }
  if (content.startsWith('[System Context:')) {
    const endPos = content.indexOf(']\n\n');
    if (endPos !== -1) {
      return content.substring(endPos + 3).trimStart();
    }
    const bracketEnd = content.indexOf(']');
    if (bracketEnd !== -1) {
      return content.substring(bracketEnd + 1).trimStart();
    }
  }
  return content;
}

function getSpeakableMessageText(source) {
  let rawText = '';

  if (typeof source === 'string') {
    rawText = source;
  } else if (source instanceof Element) {
    const clone = source.cloneNode(true);
    clone.querySelectorAll(
      'button, .tts-controls, .tts-btn, .ca-tts-btn, .copy-btn, .copy-trigger, .terminal-copy-trigger, .terminal-copy-raw-trigger, .file-expand-btn, .thinking-indicator, .thinking-segment, .llm-thought-process, .thought-content, .character-thought'
    ).forEach((node) => node.remove());
    rawText = clone.innerText || clone.textContent || '';
  } else {
    rawText = String(source ?? '');
  }

  return stripHiddenSystemContext(rawText).replace(/\s+/g, ' ').trim();
}

function bindMessageTtsButton(button, messageEl) {
  if (!button || !messageEl) return;
  button.onclick = async () => {
    const text = getSpeakableMessageText(messageEl);
    if (!text) {
      showToast('Nothing to read in this message');
      return;
    }
    await speak(text, button);
  };
}

function getSelectedBrowserVoice() {
  const available = speechSynthesis.getVoices();
  const wanted = document.getElementById('web-voice-select')?.value
    || localStorage.getItem('webTtsVoiceName')
    || selectedVoice?.name;

  if (wanted) {
    const exact = available.find(v => v.name === wanted);
          if (exact) return exact;
  }

  return selectedVoice
    || available.find(v => v.lang?.toLowerCase().startsWith('en'))
    || available[0]
    || null;
}

function speakWithBrowserTts(text, customOptions = null) {
  return new Promise((resolve, reject) => {
    try {
      speechSynthesis.cancel();

      const utterance = new SpeechSynthesisUtterance(text);
      let voice = null;
      if (customOptions?.voice && window.speechSynthesis) {
        const voices = window.speechSynthesis.getVoices();
        voice = voices.find(v => v.name.toLowerCase().includes(customOptions.voice.toLowerCase())) || null;
      }
      if (!voice) {
        voice = getSelectedBrowserVoice();
      }

      if (voice) {
        utterance.voice = voice;
        utterance.lang = voice.lang || detectLanguage(text);
      } else {
        utterance.lang = detectLanguage(text);
      }

      const speedControl = document.getElementById('tts-speed-slider');
      const configuredSpeed = customOptions?.speed !== undefined
        ? customOptions.speed
        : parseFloat(speedControl?.value || localStorage.getItem('ttsSpeed') || '1');
      const prosody = inferTtsProsody(text);
      utterance.rate = Math.max(0.5, Math.min(2.0, (Number.isFinite(configuredSpeed) ? configuredSpeed : 1.0) * prosody.rate));
      utterance.pitch = customOptions?.pitch !== undefined ? customOptions.pitch : prosody.pitch;
      utterance.volume = prosody.volume;
      currentWebUtterance = utterance;
      const utteranceToken = ++currentWebUtteranceToken;

      if (typeof handleLiveTtsStart === 'function') {
        handleLiveTtsStart();
      }
      ipcInvoke('notify_voice_state', { sessionId: utteranceToken, voiceState: 'Playing' }).catch(() => { });

      utterance.onend = () => {
        ipcInvoke('notify_voice_state', { sessionId: utteranceToken, voiceState: 'Finished' }).catch(() => { });
        if (utteranceToken !== currentWebUtteranceToken) {
          resolve();
          return;
        }
        if (currentWebUtterance === utterance) currentWebUtterance = null;
        resetCurrentSpeakingButton();
        if (window.blockedPhrases) window.blockedPhrases.length = 0;
        blockedPhrases = window.blockedPhrases || [];

        if (typeof handleLiveTtsDone === 'function') {
          handleLiveTtsDone();
        }
        resolve();
      };

      utterance.onerror = (e) => {
        ipcInvoke('notify_voice_state', { sessionId: utteranceToken, voiceState: 'Finished' }).catch(() => { });
        if (utteranceToken !== currentWebUtteranceToken) {
          resolve();
          return;
        }
        console.error('[TTS] Web speech error:', e);
        if (currentWebUtterance === utterance) currentWebUtterance = null;
        resetCurrentSpeakingButton();
        if (typeof handleLiveTtsDone === 'function') {
          handleLiveTtsDone();
        }
        resolve();
      };

      speechSynthesis.speak(utterance);
    } catch (e) {
      console.error('[TTS] Web speech exception:', e);
      resetCurrentSpeakingButton();
      resolve();
    }
  });
}

// Voice request from backend (for Web TTS)
listen('play-voice-tts', async (event) => {
  const { text } = event.payload;
  console.log('[TTS] Received voice request from backend:', text);
  try {
    await speakWithBrowserTts(text);
  } catch (e) {
    console.error('[TTS] Frontend voice request failed:', e);
  }
});

async function stopActiveTtsPlayback() {
  try {
    currentWebUtteranceToken += 1;
    speechSynthesis.cancel();
    currentWebUtterance = null;
  } catch (e) { }

  try {
    await ipcInvoke('stop_tts');
  } catch (e) { }
}

listen('frontend-tts-request', async (event) => {
  const payload = event?.payload;
  const text = typeof payload === 'string' ? payload : (payload?.text || '');
  const cleanText = normalizeTtsText(text);
  if (!cleanText) return;

  try {
    await stopActiveTtsPlayback();
    await speakWithActiveTtsEngine(cleanText);
  } catch (e) {
    console.error('[TTS] Frontend voice request failed:', e);
  }
});

async function speakWithActiveTtsEngine(text, sequenceId = null, customOptions = null) {
  const cleanText = normalizeTtsText(text);
  if (!cleanText) return;

  const engine = customOptions?.engine || getCurrentTtsEngine();
  console.log('[TTS] Speaking with engine:', engine, 'customOptions:', customOptions);
  const engineKey = String(engine || '').toLowerCase();

  if (engineKey === 'web' || engineKey === 'browser') {
    await speakWithBrowserTts(cleanText, customOptions);
    return;
  }

  const payload = { text: cleanText, engine, sequenceId };
  if (customOptions?.voice) payload.voice = customOptions.voice;
  if (customOptions?.speed !== undefined) payload.speed = customOptions.speed;
  if (customOptions?.pitch !== undefined) payload.pitch = customOptions.pitch;

  await ipcInvoke('speak_tts', payload);
}

/**
 * Unified TTS entry point. Honors character-specific or global voice settings.
 */
async function speak(text, button, customOptions = null) {
  // Toggle off if already speaking
  if (button && button.classList && button.classList.contains('speaking')) {
    await stopActiveTtsPlayback();
    button.classList.remove('speaking');
    setTtsButtonState(button, false);
    currentSpeakingButton = null;
    return;
  }

  // Stop any existing speech
  await stopActiveTtsPlayback();
  resetCurrentSpeakingButton();

  // Update button state
  if (button && button.classList) {
    button.classList.add('speaking');
    setTtsButtonState(button, true);
    currentSpeakingButton = button;
  }

  try {
    await speakWithActiveTtsEngine(text, null, customOptions);
  } catch (e) {
    console.error('[TTS] Speak failed:', e);
    const msg = typeof e === 'string' ? e : (e?.message || JSON.stringify(e));
    showToast(msg, 'error');
    resetCurrentSpeakingButton();
  }
}


// Listen for system TTS completion to reset UI buttons
listen('tts-speech-done', () => {
  console.log('[TTS] System speech done, resetting button');
  resetCurrentSpeakingButton();
  if (!window.isLiveMode) {
    if (window.blockedPhrases) window.blockedPhrases.length = 0;
    blockedPhrases = window.blockedPhrases || [];
  }
});

listen('tts-speech-error', (event) => {
  if (currentSpeakingButton) {
    showToast('TTS Error: ' + event.payload);
    resetCurrentSpeakingButton();
  }
});



// Sync window currentSpeakingButton getter/setter
Object.defineProperty(window, 'currentSpeakingButton', {
  get() { return currentSpeakingButton; },
  set(val) { currentSpeakingButton = val; },
  configurable: true
});

export function initAudioTts(deps = {}) {
  // Expose on window for backward-compatibility
  window.speak = speak;
  window.stopActiveTtsPlayback = stopActiveTtsPlayback;
  window.speakWithActiveTtsEngine = speakWithActiveTtsEngine;
  window.speakWithBrowserTts = speakWithBrowserTts;
  window.bindMessageTtsButton = bindMessageTtsButton;
  window.getSpeakableMessageText = getSpeakableMessageText;
  window.stripHiddenSystemContext = stripHiddenSystemContext;
  window.normalizeTtsText = normalizeTtsText;
  window.inferTtsProsody = inferTtsProsody;
  window.detectLanguage = detectLanguage;
  window.setTtsButtonState = setTtsButtonState;
  window.resetCurrentSpeakingButton = resetCurrentSpeakingButton;
  window.loadVoices = loadVoices;
  window.getCurrentTtsEngine = getCurrentTtsEngine;
}

export {
  speak,
  stopActiveTtsPlayback,
  speakWithActiveTtsEngine,
  speakWithBrowserTts,
  bindMessageTtsButton,
  getSpeakableMessageText,
  stripHiddenSystemContext,
  normalizeTtsText,
  inferTtsProsody,
  detectLanguage,
  setTtsButtonState,
  resetCurrentSpeakingButton,
  loadVoices,
  getCurrentTtsEngine,
  currentSpeakingButton
};
