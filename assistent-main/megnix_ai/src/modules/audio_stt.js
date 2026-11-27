/**
 * Audio STT (Speech-to-Text) & Voice Input Stream Module
 * Handles microphone capture, Browser Web Speech Recognition,
 * native Rust smart live STT event bridging, and real-time transcription feedback.
 * Extracted from main.js into a modular component.
 */

import { activeSttEngine } from './settings_voice.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error(`[STT] Tauri invoke is not available for ${args[0] || 'call'}`));
};
const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};
const showToast = (msg, type) => (typeof window.showToast === 'function' ? window.showToast(msg, type) : console.log(msg));

let isListening = false;
let recognition = null;
let lastInputWasVoice = false;
let voiceBaseText = '';
let isNativeCaptureActive = false;

// DOM Helpers
let chatInputEl = null;
function getChatInput() {
  if (!chatInputEl || !chatInputEl.isConnected) {
    chatInputEl = document.getElementById('chat-input');
  }
  return chatInputEl;
}

let micBtnEl = null;
function getMicBtn() {
  if (!micBtnEl || !micBtnEl.isConnected) {
    micBtnEl = document.getElementById('mic-btn');
  }
  return micBtnEl;
}

const stopAllAIActivity = () => {
  if (typeof window.stopAllAIActivity === 'function') {
    window.stopAllAIActivity();
  }
};

// Proxies to DOM elements so original code syntax works seamlessly
const chatInput = new Proxy({}, {
  get(target, prop) {
    const el = getChatInput();
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(target, prop, value) {
    const el = getChatInput();
    if (el) el[prop] = value;
    return true;
  }
});

const micBtn = new Proxy({}, {
  get(target, prop) {
    const el = getMicBtn();
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(target, prop, value) {
    const el = getMicBtn();
    if (el) el[prop] = value;
    return true;
  }
});

// ============================================================
// STT IMPLEMENTATION & EVENT LISTENERS
// ============================================================
// Update UI based on backend voice state
listen('live-state-change', (event) => {
  const state = event.payload;
  console.log('[LIVE] State Change:', state);
  const mBtn = document.getElementById("mic-btn");
  if (!mBtn) return;

  if (state === 'LISTENING') {
    mBtn.classList.add('listening');
    mBtn.innerHTML = '🔴';
    chatInput.placeholder = "Listening...";
  } else {
    mBtn.classList.remove('listening');
    mBtn.innerHTML = '🎤';
    chatInput.placeholder = "Ask anything...";
  }
});

// Native Offline & Cloud STT Integration (Real-time Whisper/Cloud STT)
function handleNativeSttText(rawPayload, isFinal = false) {
  if (typeof window !== 'undefined' && window.isLiveMode) return;
  const text = (typeof rawPayload === 'string' ? rawPayload : (rawPayload?.text || '')).trim();
  if (!text) return;

  console.log('[STT] Real-time transcript received (isFinal=' + isFinal + '):', text);

  // Update input field for visual feedback in real-time
  if (chatInput) {
    chatInput.value = text;
    chatInput.dispatchEvent(new Event('input', { bubbles: true }));
    chatInput.style.height = "auto";
    chatInput.style.height = Math.min(chatInput.scrollHeight, 200) + "px";
  }

  // Last input was voice
  lastInputWasVoice = true;
  if (typeof window !== 'undefined') window.lastInputWasVoice = true;

  // Interrupt AI if it's currently responding or speaking (Barge-in)
  const isStreamingActive = typeof window !== 'undefined' && Boolean(window.isStreaming || window.caIsStreaming);
  const isSpeaking = typeof window !== 'undefined' && Boolean(window.currentSpeakingButton && window.currentSpeakingButton.classList?.contains('speaking'));
  if (isStreamingActive || isSpeaking) {
    console.log('[STT] Native barge-in detected. Interrupting AI activity...');
    stopAllAIActivity();
  }
}

// Listen to all real-time STT events emitted by Rust backend
listen('stt-partial-result', (event) => handleNativeSttText(event.payload, false));
listen('smart-stt-partial', (event) => handleNativeSttText(event.payload, false));
listen('stt-partial', (event) => handleNativeSttText(event.payload, false));

listen('stt-final-result', (event) => handleNativeSttText(event.payload, true));
listen('smart-stt-result', (event) => handleNativeSttText(event.payload, true));

// ============== Standard Chat Voice Input (Non-Live Mode) ==============
function toggleStandardVoiceInput() {
  if (isListening) {
    stopStandardVoiceInput();
  } else {
    startStandardVoiceInput();
  }
}

function startStandardVoiceInput() {
  if (isListening) return;
  isListening = true;

  const currentSttEngine = activeSttEngine || localStorage.getItem('sttEngine') || 'windows-wvs';
  console.log('[STT] Starting standard voice input using engine:', currentSttEngine);

  if (micBtn) {
    micBtn.classList.add('listening');
    micBtn.innerHTML = '🔴';
  }
  if (chatInput) {
    chatInput.placeholder = "Listening... Speak now.";
    chatInput.focus();
    voiceBaseText = chatInput.value ? chatInput.value.trim() + ' ' : '';
  }

  // In Tauri WebView2, Web Speech API has no cloud recognition service and fails with 'network' error.
  // Direct 'windows-wvs' and native engines to Rust backend smart_live capture immediately.
  const isTauriEnv = typeof window !== 'undefined' && (window.__TAURI__ || window.ipcInvoke);
  if (currentSttEngine === 'web-speech' && !isTauriEnv) {
    // Browser Web Speech API route (for pure browser environments)
    const SpeechRecognition = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!SpeechRecognition) {
      showToast("Speech Recognition not supported in this environment.", "error");
      stopStandardVoiceInput();
      return;
    }

    try {
      recognition = new SpeechRecognition();
      recognition.continuous = false;
      recognition.interimResults = true;
      const langPref = (typeof window !== 'undefined' && window.ttsLanguage) ? window.ttsLanguage : 'en';
      recognition.lang = langPref === 'hi' ? 'hi-IN' : 'en-US';

      let baseText = chatInput.value ? chatInput.value + ' ' : '';

      recognition.onresult = (event) => {
        let interimTranscript = '';
        let newlyFinalized = '';

        for (let i = 0; i < event.results.length; ++i) {
          const res = event.results[i];
          if (res.isFinal) {
            newlyFinalized += res[0].transcript + ' ';
          } else {
            interimTranscript += res[0].transcript;
          }
        }

        if (newlyFinalized) {
          baseText += newlyFinalized;
        }

        const currentText = (baseText + interimTranscript).trim().replace(/\s+/g, ' ');
        if (chatInput.value !== currentText) {
          chatInput.value = currentText;
          chatInput.dispatchEvent(new Event('input', { bubbles: true }));
          chatInput.style.height = "auto";
          chatInput.style.height = Math.min(chatInput.scrollHeight, 200) + "px";
        }
        lastInputWasVoice = true;
        if (typeof window !== 'undefined') window.lastInputWasVoice = true;
      };

      recognition.onerror = (event) => {
        console.warn('[WebSTT] error:', event.error);
        if (event.error !== 'aborted' && event.error !== 'no-speech') {
          showToast("Speech Recognition Error: " + event.error, "error");
          stopStandardVoiceInput();
        }
      };

      recognition.onend = () => {
        if (isListening && (activeSttEngine || 'windows-wvs') === 'web-speech') {
          try {
            recognition.start();
          } catch (e) {
            console.warn('[WebSTT] Failed to restart recognition loop:', e);
          }
        }
      };

      recognition.start();
    } catch (e) {
      console.error('[WebSTT] Initialization failed:', e);
      showToast("Failed to initialize speech recognition.", "error");
      stopStandardVoiceInput();
    }
  } else {
    // Native Backend Speech Recognition Route (windows-wvs, whisper-api, whisper-local, etc.)
    isNativeCaptureActive = true;
    ipcInvoke('start_smart_live', { engine: currentSttEngine }).then(() => {
      console.log('[NativeSTT] Smart live capture started successfully with engine:', currentSttEngine);
    }).catch(err => {
      console.error('[NativeSTT] start_smart_live failed:', err);
      showToast("Failed to start voice capture: " + err, "error");
      stopStandardVoiceInput();
    });
  }
}

function stopStandardVoiceInput() {
  if (!isListening) return;
  isListening = false;

  console.log('[STT] Stopping standard voice input.');

  if (micBtn) {
    micBtn.classList.remove('listening');
    micBtn.innerHTML = '🎤';
  }
  if (chatInput) {
    chatInput.placeholder = "Ask anything...";
  }

  if (recognition) {
    try {
      recognition.onend = null;
      recognition.onerror = null;
      recognition.stop();
    } catch (e) {
      console.warn('[WebSTT] stop failed:', e);
    }
    recognition = null;
  }

  const currentSttEngine = activeSttEngine || 'whisper-api';
  if (isNativeCaptureActive || currentSttEngine !== 'windows-wvs') {
    isNativeCaptureActive = false;
    ipcInvoke('stop_smart_live').then(() => {
      console.log('[NativeSTT] Smart live capture stopped successfully.');
    }).catch(err => {
      console.error('[NativeSTT] stop_smart_live failed:', err);
    });
  }
}

function handleStandardVoiceText(text, isFinal) {
  if (typeof window !== 'undefined' && window.isLiveMode) return;
  if (!isListening) return;
  if (!text || text.trim().length === 0) return;

  const currentText = (voiceBaseText + text).trim();
  chatInput.value = currentText;
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
  chatInput.style.height = "auto";
  chatInput.style.height = Math.min(chatInput.scrollHeight, 200) + "px";
  lastInputWasVoice = true;
  if (typeof window !== 'undefined') window.lastInputWasVoice = true;

  if (isFinal) {
    voiceBaseText = currentText + ' ';
  }
  chatInput.scrollTop = chatInput.scrollHeight;
}

// Event listeners to bridge Backend STT events directly into Standard Voice input
listen('stt-partial-result', (event) => {
  const text = event.payload;
  if (isListening) {
    handleStandardVoiceText(text, false);
  }
});

listen('stt-final-result', (event) => {
  const text = event.payload;
  if (isListening) {
    handleStandardVoiceText(text, true);
  }
});

listen('smart-stt-partial', (event) => {
  const text = event.payload;
  if (isListening) {
    handleStandardVoiceText(text, false);
  }
});

listen('smart-stt-result', (event) => {
  const text = event.payload;
  if (isListening) {
    handleStandardVoiceText(text, true);
  }
});




// Getter and setter for synchronized window state
Object.defineProperty(window, 'isListening', {
  get() { return isListening; },
  set(val) { isListening = val; },
  configurable: true
});

export function getIsListening() {
  return isListening;
}

export function getLastInputWasVoice() {
  return typeof window !== 'undefined' ? Boolean(window.lastInputWasVoice || lastInputWasVoice) : lastInputWasVoice;
}

export function setLastInputWasVoice(val) {
  lastInputWasVoice = Boolean(val);
  if (typeof window !== 'undefined') {
    window.lastInputWasVoice = Boolean(val);
  }
}

export function initAudioStt(deps = {}) {
  // Expose on window
  window.toggleStandardVoiceInput = toggleStandardVoiceInput;
  window.startStandardVoiceInput = startStandardVoiceInput;
  window.stopStandardVoiceInput = stopStandardVoiceInput;
  window.handleNativeSttText = handleNativeSttText;
  window.handleStandardVoiceText = handleStandardVoiceText;
  window.getLastInputWasVoice = getLastInputWasVoice;
  window.setLastInputWasVoice = setLastInputWasVoice;

  // Bind mic button if present
  const mb = getMicBtn();
  if (mb && !mb.dataset.sttBound) {
    mb.onclick = () => {
      if (window.isLiveMode) {
        showToast("Live mode is active. Microphone is always-on.");
        return;
      }
      toggleStandardVoiceInput();
    };
    mb.dataset.sttBound = 'true';
  }
}

export {
  isListening,
  recognition,
  toggleStandardVoiceInput,
  startStandardVoiceInput,
  stopStandardVoiceInput,
  handleNativeSttText,
  handleStandardVoiceText
};
