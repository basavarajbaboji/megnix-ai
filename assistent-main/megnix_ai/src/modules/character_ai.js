/**
 * Character AI & Persona System Module
 * Handles persona creation modal, character prompt switcher, character avatar loader,
 * built-in Character Chat panel, session history, and dedicated TTS voice bindings.
 * Extracted from main.js into a modular component.
 */

import { speak, getSpeakableMessageText } from './audio_tts.js';
import { escapeHtml, applyThoughtStyling, buildThinkingSummaryHtml, updateThinkingSummaryText } from './markdown_renderer.js';
import { scrollToBottom, setThinkingSegmentText } from './chat_renderer.js';
import { getFullContext } from './device_context.js';
import { renderBlocks } from '../renderer.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error(`[Character AI] Tauri invoke is not available for ${args[0] || 'call'}`));
};
const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};
const showToast = (msg, type) => (typeof window.showToast === 'function' ? window.showToast(msg, type) : console.log(msg));
const makeCustomSelect = (el) => (typeof window.makeCustomSelect === 'function' ? window.makeCustomSelect(el) : null);
const renderMarkdown = (text) => (typeof window.renderMarkdown === 'function' ? window.renderMarkdown(text) : text);

// Helper to safely unwrap Tauri event payloads across IPC wrappers
function unwrapEventPayload(event) {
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

  if (typeof payload === 'string') {
    try {
      const nested = JSON.parse(payload);
      if (nested && typeof nested === 'object' && ('session_id' in nested || 'query_session_id' in nested)) {
        sessionId = nested.session_id || sessionId;
        querySessionId = nested.query_session_id || querySessionId;
        payload = nested.payload !== undefined ? nested.payload : payload;
      }
    } catch (_) {}
  }

  return { sessionId, querySessionId, payload };
}

// ============================================================
// CHARACTER AI IMPLEMENTATION
// ============================================================
// ================================
// CHARACTER AI FEATURE (v2 - Built-in Chat)
// ================================

// Character AI State
let caActiveCharacter = null;
let caCharacters = [];
let caChatHistory = [];
let caIsStreaming = false;
let caStopRequested = false;
let caCancelledByUser = false;
let caActiveSessionId = null; // Current session ID for active character
let caSessions = []; // List of sessions for active character
let currentQuerySessionId = null;
const interruptedCharacterMessages = new Map();

// Character AI Throttled Rendering State
let caRawAssistantResponse = '';
let caLastRenderedLength = 0;
let caPendingRender = false;
let caPendingRenderTimer = null;
const CA_RENDER_CADENCE_MS = 33;

// Roster is populated dynamically from Rust backend

// Save character to backend
async function saveCACharacter(character) {
  try {
    console.log('[Character AI] Saving character:', character.name);
    await ipcInvoke('save_character', { character });
    showToast(`Character "${character.name}" saved!`);
    closeCAModal();
    await loadCACharacters(); // Refresh the list
  } catch (e) {
    console.error('[Character AI] Save error:', e);
    showToast('Failed to save character: ' + e);
  }
}

// Delete character from backend
async function deleteCACharacter(characterId) {
  try {
    console.log('[Character AI] Attempting to delete character ID:', characterId);
    if (!characterId) {
      console.error('[Character AI] Cannot delete: characterId is null or undefined');
      showToast('Error: Character ID is missing');
      return;
    }
    await ipcInvoke('delete_character', { id: characterId });
    showToast('Character deleted');
    removeFromRecents(characterId);
    await loadCACharacters();
  } catch (e) {
    console.error('[Character AI] Delete error:', e);
    showToast('Failed to delete character: ' + e);
  }
}

// Add character to recents
function addToRecents(character, isDefault) {
  try {
    let recents = JSON.parse(localStorage.getItem('ca_recent_characters')) || [];

    // Remove existing if duplicate
    recents = recents.filter(c => c.id !== character.id);

    // Add to the front of the list
    recents.unshift({
      id: character.id,
      name: character.name,
      avatar: character.avatar,
      avatarImage: character.avatarImage,
      description: character.description,
      isDefault: isDefault
    });

    // Limit to last 5 characters
    recents = recents.slice(0, 5);

    localStorage.setItem('ca_recent_characters', JSON.stringify(recents));

    renderRecentCharacters();
  } catch (e) {
    console.error('[Character AI] Failed to add to recents:', e);
  }
}

// Remove character from recents
function removeFromRecents(characterId) {
  try {
    let recents = JSON.parse(localStorage.getItem('ca_recent_characters')) || [];
    recents = recents.filter(c => c.id !== characterId);
    localStorage.setItem('ca_recent_characters', JSON.stringify(recents));
    renderRecentCharacters();
  } catch (e) {
    console.error('[Character AI] Failed to remove from recents:', e);
  }
}

// Render recents list in left sidebar with individual remove X buttons
function renderRecentCharacters() {
  const container = document.getElementById('ca-recent-list');
  const clearBtn = document.getElementById('ca-clear-recents-btn');
  if (!container) return;
  container.innerHTML = '';

  try {
    const recents = JSON.parse(localStorage.getItem('ca_recent_characters')) || [];

    if (clearBtn) {
      if (recents.length > 0) {
        clearBtn.style.display = 'inline-block';
        clearBtn.onclick = (e) => {
          e.stopPropagation();
          localStorage.removeItem('ca_recent_characters');
          renderRecentCharacters();
        };
      } else {
        clearBtn.style.display = 'none';
      }
    }

    if (recents.length === 0) {
      container.innerHTML = `<div style="font-size: 11.5px; color: #64748b; padding: 6px 8px; font-style: italic;">No recent personas</div>`;
      return;
    }

    recents.forEach(char => {
      const wrapper = document.createElement('div');
      wrapper.className = 'ca-recent-item-wrapper';

      if (caActiveCharacter && caActiveCharacter.id === char.id) {
        wrapper.classList.add('active');
      }

      const avatarHtml = char.avatarImage
        ? `<img src="${char.avatarImage}" style="width: 100%; height: 100%; object-fit: cover; border-radius: 5px;">`
        : `<span>${char.avatar || '🎭'}</span>`;

      wrapper.innerHTML = `
        <button class="ca-recent-item-btn" type="button" title="${escapeHtml(char.name)}">
          <div class="ca-recent-avatar">${avatarHtml}</div>
          <span class="ca-recent-name">${escapeHtml(char.name)}</span>
        </button>
        <button class="ca-recent-remove-btn" type="button" title="Remove from recents">✕</button>
      `;

      // Select persona on item click
      const itemBtn = wrapper.querySelector('.ca-recent-item-btn');
      if (itemBtn) {
        itemBtn.addEventListener('click', () => {
          selectCACharacter(char, char.isDefault);
        });
      }

      // Remove persona on X button click
      const removeBtn = wrapper.querySelector('.ca-recent-remove-btn');
      if (removeBtn) {
        removeBtn.addEventListener('click', (e) => {
          e.stopPropagation();
          try {
            let currentRecents = JSON.parse(localStorage.getItem('ca_recent_characters')) || [];
            currentRecents = currentRecents.filter(c => c.id !== char.id);
            localStorage.setItem('ca_recent_characters', JSON.stringify(currentRecents));
            renderRecentCharacters();
          } catch (err) {
            console.error('[Character AI] Failed to remove recent persona:', err);
          }
        });
      }

      container.appendChild(wrapper);
    });
  } catch (e) {
    console.error('[Character AI] Failed to render recents:', e);
  }
}

// Load characters from backend (synchronized from native Rust roster)
async function loadCACharacters() {
  try {
    // Ensure taxonomy is loaded first
    await loadMasterTaxonomy();

    const chars = await ipcInvoke('get_characters') || [];

    // Filter out internal system assistant if present, or use all
    const dbChars = chars.filter(c => c.id !== 'assistant');

    caCharacters = dbChars.length > 0 ? dbChars : chars;
    renderCharacterList();
    renderRecentCharacters();
  } catch (e) {
    console.error('[Character AI] Load error:', e);
    caCharacters = [];
    renderCharacterList();
    renderRecentCharacters();
  }
}
const caPanel = document.getElementById('character-ai-panel');
const caCloseBtn = document.getElementById('ca-discover-close-btn');
const caDiscoverContent = document.getElementById('ca-discover-content');
const caAddBtnLarge = document.getElementById('ca-add-btn-large');
const caDiscoverSearch = document.getElementById('ca-discover-search');
const caNavDiscover = document.getElementById('ca-nav-discover');
const caNavSearch = document.getElementById('ca-nav-search');
const caChatHistoryEl = document.getElementById('ca-chat-history');
const caChatInput = document.getElementById('ca-chat-input');
const caSendBtn = document.getElementById('ca-send-btn');
const caChatAvatarEmoji = document.getElementById('ca-chat-avatar-emoji');
const caChatAvatarImg = document.getElementById('ca-chat-avatar-img');
const caChatName = document.getElementById('ca-chat-name');
const caChatDesc = document.getElementById('ca-chat-desc');
const caChatStripSummary = document.getElementById('ca-chat-strip-summary');

const caEditCharBtn = document.getElementById('ca-edit-char-btn');
const caSidebar = document.querySelector('.ca-sidebar');
const caChatHeader = document.getElementById('ca-chat-header');
const caModelSelect = document.getElementById('ca-chat-model-select');
const caBackButton = document.getElementById('ca-back-btn');

// Character Modal Elements
const characterModal = document.getElementById('character-edit-modal');
const characterModalTitle = document.getElementById('character-modal-title');
const characterModalClose = document.getElementById('character-modal-close');
const characterNameInput = document.getElementById('character-name');
const characterDescInput = document.getElementById('character-description');
const characterPromptInput = document.getElementById('character-prompt');
const characterGreetingInput = document.getElementById('character-greeting');
const characterSaveBtn = document.getElementById('character-save-btn');
const characterCancelBtn = document.getElementById('character-cancel-btn');
const characterDeleteBtn = document.getElementById('character-delete-btn');
const avatarPreview = document.getElementById('avatar-preview');
const emojiGrid = document.getElementById('emoji-grid');
const avatarImagePreview = document.getElementById('avatar-image-preview');
const avatarImageInput = document.getElementById('avatar-image-input');
const uploadImageBtn = document.getElementById('upload-image-btn');
const avatarEmojiTab = document.getElementById('avatar-emoji-tab');
const avatarImageTab = document.getElementById('avatar-image-tab');
const imageUploadArea = document.getElementById('image-upload-area');
const characterTagsInput = document.getElementById('character-tags');
const characterCategorySelect = document.getElementById('character-category-select');
const characterTtsEngine = document.getElementById('character-tts-engine');
const characterTtsVoice = document.getElementById('character-tts-voice');
const characterTtsSpeed = document.getElementById('character-tts-speed');
const characterTtsSpeedVal = document.getElementById('character-tts-speed-val');
const characterTtsPitch = document.getElementById('character-tts-pitch');
const characterTtsPitchVal = document.getElementById('character-tts-pitch-val');
const characterTraitsVerbosity = document.getElementById('character-traits-verbosity');
const characterTraitsVerbosityVal = document.getElementById('character-traits-verbosity-val');
const characterTraitsCreativity = document.getElementById('character-traits-creativity');
const characterTraitsCreativityVal = document.getElementById('character-traits-creativity-val');
const characterTraitsHumor = document.getElementById('character-traits-humor');
const characterTraitsHumorVal = document.getElementById('character-traits-humor-val');
const characterVersionSelect = document.getElementById('character-version-select');
const characterRollbackBtn = document.getElementById('character-rollback-btn');
const characterVersionSection = document.getElementById('character-version-rollback-section');
const caAskAiPrompt = document.getElementById('ca-ask-ai-prompt');
const caAskAiBtn = document.getElementById('ca-ask-ai-btn');
const caAskAiBtnText = document.getElementById('ca-ask-ai-btn-text');
const caAskAiSpinner = document.getElementById('ca-ask-ai-spinner');
const caAskAiStatus = document.getElementById('ca-ask-ai-status');
const caAskAiChipsList = document.getElementById('ca-ask-ai-chips-list');
const caAskAiMoreBtn = document.getElementById('ca-ask-ai-more-btn');
const caImportCardBtn = document.getElementById('ca-import-card-btn');
const caImportFileInput = document.getElementById('ca-import-file-input');
const caExportCharBtn = document.getElementById('ca-export-char-btn');
const caCategoryChips = document.getElementById('ca-category-chips');
let caActiveCategoryFilter = 'all';

const CA_ACTION_STATE = {
  IDLE: 'idle',
  SEND: 'send',
  STOP: 'stop'
};

function stripCAHiddenContext(text = '') {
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
  }
  return content;
}

function truncateCAUiText(text, maxLength = 42) {
  const clean = (text || '').trim();
  if (clean.length <= maxLength) return clean;
  return `${clean.slice(0, Math.max(0, maxLength - 1)).trimEnd()}…`;
}

function getCAInterruptedKey(characterId = caActiveCharacter?.id, sessionId = caActiveSessionId) {
  if (!characterId || !sessionId) return '';
  return `${characterId}:${sessionId}`;
}

function getInterruptedCAMessages(characterId = caActiveCharacter?.id, sessionId = caActiveSessionId) {
  const key = getCAInterruptedKey(characterId, sessionId);
  return key ? (interruptedCharacterMessages.get(key) || []) : [];
}

function storeInterruptedCAMessage(content, characterId = caActiveCharacter?.id, sessionId = caActiveSessionId) {
  if (!content) return;
  const key = getCAInterruptedKey(characterId, sessionId);
  if (!key) return;
  const entries = interruptedCharacterMessages.get(key) || [];
  entries.push({ role: 'assistant', content });
  interruptedCharacterMessages.set(key, entries);
}

function mergeCAHistoryWithInterrupted(messages, characterId = caActiveCharacter?.id, sessionId = caActiveSessionId) {
  return [...messages, ...getInterruptedCAMessages(characterId, sessionId)];
}

function resizeCAChatInput() {
  if (!caChatInput) return;
  caChatInput.style.height = 'auto';
  const nextHeight = Math.min(Math.max(caChatInput.scrollHeight, 38), 96);
  caChatInput.style.height = `${nextHeight}px`;
  caChatInput.scrollTop = caChatInput.scrollHeight;
}

function setCAActionButtonState(state, options = {}) {
  if (!caSendBtn) return;

  const disabled = Boolean(options.disabled);
  const stopping = Boolean(options.stopping);
  const labels = {
    [CA_ACTION_STATE.IDLE]: 'Enter a message to send',
    [CA_ACTION_STATE.SEND]: 'Send message',
    [CA_ACTION_STATE.STOP]: stopping ? 'Stopping response' : 'Stop response'
  };

  caSendBtn.classList.remove('state-idle', 'state-send', 'state-stop', 'is-stopping');
  caSendBtn.classList.add(`state-${state}`);
  if (stopping) caSendBtn.classList.add('is-stopping');
  caSendBtn.disabled = disabled;
  caSendBtn.setAttribute('aria-label', labels[state] || labels[CA_ACTION_STATE.SEND]);
  caSendBtn.title = labels[state] || labels[CA_ACTION_STATE.SEND];
}

function updateCAComposerState() {
  const hasCharacter = Boolean(caActiveCharacter && caChatInput && !caChatInput.disabled);
  const hasInput = hasCharacter && Boolean(caChatInput.value.trim());

  if (caIsStreaming) {
    setCAActionButtonState(CA_ACTION_STATE.STOP, {
      disabled: caStopRequested,
      stopping: caStopRequested
    });
    return;
  }

  setCAActionButtonState(
    hasInput ? CA_ACTION_STATE.SEND : CA_ACTION_STATE.IDLE,
    { disabled: !hasInput }
  );
}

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

function getCAActiveThinkingSegment() {
  if (!caChatHistoryEl) return null;
  const lastMsgWrapper = caChatHistoryEl.querySelector('.ca-wrapper.assistant:last-child');
  if (!lastMsgWrapper || !lastMsgWrapper.classList.contains('streaming')) return null;
  const contentWrapper = lastMsgWrapper.querySelector('.message-content');
  if (!contentWrapper) return null;
  return contentWrapper.querySelector(':scope > .thinking-segment[data-active="true"]');
}

function ensureCAAssistantMessage() {
  if (!caChatHistoryEl) return null;
  let lastMsgWrapper = caChatHistoryEl.querySelector('.ca-wrapper.assistant:last-child');
  if (!lastMsgWrapper || !lastMsgWrapper.classList.contains('streaming')) {
    lastMsgWrapper = document.createElement('div');
    lastMsgWrapper.className = 'ca-wrapper assistant streaming';

    const avatarHtml = caActiveCharacter?.avatarImage
      ? `<img src="${caActiveCharacter.avatarImage}" class="ca-msg-avatar-img">`
      : caActiveCharacter?.avatar || '🤖';

    lastMsgWrapper.innerHTML = `
      <div class="ca-message assistant">
        <span class="char-name-tag">${avatarHtml} ${caActiveCharacter?.name || 'AI'}</span>
        <div class="message-content ca-msg-content-text"></div>
        <div class="ca-tts-wrapper" style="display:none">
          <button class="ca-tts-btn ca-tts-trigger" title="Read aloud"><svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg></button>
        </div>
      </div>
    `;
    caChatHistoryEl.appendChild(lastMsgWrapper);
    caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
  }
  return lastMsgWrapper;
}

function createCAThinkingSegment(text = 'Thinking') {
  const lastMsgWrapper = ensureCAAssistantMessage();
  if (!lastMsgWrapper) return null;
  const contentWrapper = lastMsgWrapper.querySelector('.message-content');
  if (!contentWrapper) return null;

  const segment = document.createElement('details');
  segment.className = 'thinking-segment';
  segment.dataset.active = 'true';
  segment.open = true;

  const summary = document.createElement('summary');
  summary.className = 'thinking-indicator';
  summary.innerHTML = buildThinkingSummaryHtml('Thinking', true);

  const body = document.createElement('div');
  body.className = 'thinking-body';

  segment.appendChild(summary);
  segment.appendChild(body);
  contentWrapper.appendChild(segment);

  setThinkingSegmentText(segment, text);
  return segment;
}

function updateCharacterThinkingStatus(text = 'Thinking') {
  const typingIndicator = document.getElementById('ca-typing');
  if (typingIndicator) {
    typingIndicator.classList.remove('active');
  }

  const segment = getCAActiveThinkingSegment() || createCAThinkingSegment(text);
  setThinkingSegmentText(segment, text);
}

function finishCAThinkingStatus() {
  const segment = getCAActiveThinkingSegment();
  if (!segment) return;

  const thinkingEl = segment.querySelector('.thinking-indicator');
  if (!thinkingEl) return;

  if (thinkingEl._thoughtInterval) {
    clearInterval(thinkingEl._thoughtInterval);
    thinkingEl._thoughtInterval = null;
  }

  thinkingEl.classList.remove("fade-out");
  thinkingEl.classList.add("thinking-complete");
  updateThinkingSummaryText(thinkingEl, 'Thought Process', false);
  segment.dataset.active = 'false';
  segment.open = false;
}

function commitCAPartialAssistantMessage() {
  const lastMsgEl = caChatHistoryEl?.querySelector('.ca-wrapper.assistant.streaming:last-child .message-content');
  const sanitizedBuffer = caRawAssistantResponse.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
  const blocks = extractCompleteBlocks(sanitizedBuffer);

  let partialContent = '';
  if (blocks.length > 0) {
    partialContent = JSON.stringify(blocks);
  } else if (lastMsgEl) {
    const textEl = lastMsgEl.querySelector('.message-text');
    const fallbackText = textEl ? textEl.textContent.trim() : lastMsgEl.textContent.trim();
    if (fallbackText && !/generating structural payload/i.test(fallbackText)) {
      partialContent = fallbackText;
    }
  }

  if (!partialContent) {
    return false;
  }

  const existingInterrupted = getInterruptedCAMessages();
  const duplicateInterrupted = existingInterrupted.some(msg => msg.role === 'assistant' && msg.content === partialContent);
  if (!duplicateInterrupted) {
    storeInterruptedCAMessage(partialContent);
  }

  return true;
}

let editingCharacterId = null;
let currentAvatarImage = null; // Base64 image data

// Debug: Log which CA elements were found
console.log('[Character AI] Elements found:', {
  caPanel: !!caPanel,
  caCloseBtn: !!caCloseBtn,
  caDiscoverContent: !!caDiscoverContent,
  caAddBtnLarge: !!caAddBtnLarge,
  caChatInput: !!caChatInput,
  caSendBtn: !!caSendBtn,
  caEditCharBtn: !!caEditCharBtn,
  caNavDiscover: !!caNavDiscover,
  caNavSearch: !!caNavSearch
});

// Character AI Screen Layout Handlers



function initAvatarEditorControls() {
  const dropzone = document.getElementById('avatar-dropzone');
  const uploadBtn = document.getElementById('upload-image-btn');
  const fileInput = document.getElementById('avatar-image-input');
  const urlInput = document.getElementById('avatar-url-input');
  const applyUrlBtn = document.getElementById('avatar-url-apply-btn');
  const imgPreview = document.getElementById('avatar-image-preview');
  const placeholderPreview = document.getElementById('avatar-preview');

  const setAvatar = (imgSrc) => {
    currentAvatarImage = imgSrc;
    if (imgPreview) {
      imgPreview.src = imgSrc;
      imgPreview.style.display = 'block';
    }
    if (placeholderPreview) {
      placeholderPreview.style.display = 'none';
    }
  };

  const handleFile = (file) => {
    if (!file) return;
    if (file.size > 2 * 1024 * 1024) {
      showToast('Image too large! Max 2MB allowed.');
      return;
    }
    if (!file.type.startsWith('image/')) {
      showToast('Please select a valid image file.');
      return;
    }
    const reader = new FileReader();
    reader.onload = (event) => {
      setAvatar(event.target.result);
      showToast('Portrait image uploaded!');
    };
    reader.readAsDataURL(file);
  };

  // Dropzone click & drag-and-drop
  if (dropzone) {
    dropzone.onclick = () => fileInput?.click();
    dropzone.ondragover = (e) => {
      e.preventDefault();
      dropzone.style.borderColor = '#3b82f6';
      dropzone.style.background = 'rgba(59, 130, 246, 0.1)';
    };
    dropzone.ondragleave = () => {
      dropzone.style.borderColor = 'rgba(255,255,255,0.15)';
      dropzone.style.background = 'rgba(255,255,255,0.02)';
    };
    dropzone.ondrop = (e) => {
      e.preventDefault();
      dropzone.style.borderColor = 'rgba(255,255,255,0.15)';
      dropzone.style.background = 'rgba(255,255,255,0.02)';
      if (e.dataTransfer.files && e.dataTransfer.files[0]) {
        handleFile(e.dataTransfer.files[0]);
      }
    };
  }

  // Upload button
  if (uploadBtn && fileInput) {
    uploadBtn.onclick = () => fileInput.click();
    fileInput.onchange = (e) => handleFile(e.target.files[0]);
  }

  // URL apply handler
  if (applyUrlBtn && urlInput) {
    applyUrlBtn.onclick = () => {
      const url = urlInput.value.trim();
      if (!url) return;
      setAvatar(url);
      showToast('Portrait image set from URL!');
    };
  }
}
initAvatarEditorControls();

// --- PHASE 1: ADAPTIVE COLOR SYSTEM ---

/**
 * Extracts a dominant color from an image element or uses emoji mapping and applies it to CSS variables.
 */
function applyCharacterTheme(character) {
  const bgLayer = document.getElementById('ca-background');
  const avatarImg = document.getElementById('ca-chat-avatar-img');
  const avatarEmoji = document.getElementById('ca-chat-avatar-emoji');

  // Reset to default if no character
  if (!character) {
    document.documentElement.style.setProperty('--ca-accent', '#ff7eb9');
    document.documentElement.style.setProperty('--ca-accent-dim', 'rgba(255, 126, 185, 0.2)');
    document.documentElement.style.setProperty('--ca-accent-glow', 'rgba(255, 126, 185, 0.6)');
    if (bgLayer) bgLayer.style.backgroundImage = 'none';
    return;
  }

  // Handle Image Avatar
  if (character.avatarImage) {
    if (avatarImg) {
      avatarImg.src = character.avatarImage;
      avatarImg.style.display = 'block';
    }
    if (avatarEmoji) avatarEmoji.style.display = 'none';

    // Static placement for background (Instant, no async lag)
    if (bgLayer) {
      bgLayer.style.backgroundImage = `url(${character.avatarImage})`;
      bgLayer.style.backgroundSize = 'cover';
    }

    // Use fallback colors for images to avoid canvas extraction complexity
    setThemeColors(255, 126, 185); // Default to brand pink for images
  } else {
    // Handle Emoji Avatar
    if (avatarImg) avatarImg.style.display = 'none';
    if (avatarEmoji) {
      avatarEmoji.textContent = character.avatar || '🎭';
      avatarEmoji.style.display = 'block';
    }

    // Simple emoji to color mapping as fallback
    const emoji = character.avatar || '🎭';
    let r = 255, g = 126, b = 185; // Default pink

    // Map some common emojis to colors
    const colorMap = {
      '🤖': [59, 130, 246],  // Blue
      '🦾': [59, 130, 246],
      '🔥': [239, 68, 68],   // Red
      '🐉': [34, 197, 94],   // Green
      '🧙': [168, 85, 247],  // Purple
      '🧚': [236, 72, 153],  // Pink
      '🌊': [6, 182, 212],   // Cyan
      '🌓': [107, 114, 128], // Gray
      '👑': [234, 179, 8],   // Yellow
    };

    if (colorMap[emoji]) {
      [r, g, b] = colorMap[emoji];
    } else {
      // Semi-random but stable color based on string
      let hash = 0;
      const str = character.name + emoji;
      for (let i = 0; i < str.length; i++) {
        hash = str.charCodeAt(i) + ((hash << 5) - hash);
      }
      r = (hash & 0xFF0000) >> 16;
      g = (hash & 0x00FF00) >> 8;
      b = hash & 0x0000FF;
      // Brighten it up
      r = Math.min(255, r + 100);
      g = Math.min(255, g + 100);
      b = Math.min(255, b + 100);
    }

    setThemeColors(r, g, b);
    if (bgLayer) {
      bgLayer.style.backgroundImage = 'none';
      bgLayer.style.background = `linear-gradient(135deg, rgb(${r},${g},${b}), #171717)`;
    }
  }
}

function setThemeColors(r, g, b) {
  document.documentElement.style.setProperty('--ca-accent', `rgb(${r}, ${g}, ${b})`);
  document.documentElement.style.setProperty('--ca-accent-dim', `rgba(${r}, ${g}, ${b}, 0.2)`);
  document.documentElement.style.setProperty('--ca-accent-glow', `rgba(${r}, ${g}, ${b}, 0.6)`);
}

const FALLBACK_CATEGORIES = [
  { id: 1, name: "Core Family Roles", domain: "Family", description: "Parental and guardian figures that provide safety and guidance." },
  { id: 2, name: "Sibling Dynamics", domain: "Family", description: "Brother and sister style interactions." },
  { id: 6, name: "Student Support", domain: "Education", description: "Characters that help students learn and understand." },
  { id: 7, name: "Teaching Styles", domain: "Education", description: "Structured and adaptive learning mentors." },
  { id: 11, name: "Software & Coding", domain: "Technology", description: "Programming, architecture, and debugging experts." },
  { id: 12, name: "AI & Data Science", domain: "Technology", description: "Machine learning, data science, and analytics guides." },
  { id: 16, name: "Creative Writing", domain: "Creativity", description: "Storytellers, novelists, and creative poets." },
  { id: 17, name: "Visual Arts & Design", domain: "Creativity", description: "Designers, art critics, and aesthetic consultants." },
  { id: 21, name: "Career & Leadership", domain: "Jobs", description: "Professional executive coaching and career development." },
  { id: 26, name: "Motivation & Habits", domain: "Mindset", description: "Personal growth, daily habits, and resilience mentors." },
  { id: 31, name: "Daily Productivity", domain: "Life Skills", description: "Time management, organization, and task planning." },
  { id: 41, name: "Philosophy & Science", domain: "Exploration", description: "Deep thinkers exploring the cosmos and human condition." },
  { id: 50, name: "General Assistant", domain: "Utilities", description: "Versatile desktop companion for everyday tasks." }
];

let masterTaxonomy = [];

/**
 * Load the master taxonomy from character_categories.json with robust fallback
 */
async function loadMasterTaxonomy() {
  if (masterTaxonomy.length > 0) return masterTaxonomy;
  try {
    const response = await fetch('./character_categories.json');
    if (response.ok) {
      masterTaxonomy = await response.json();
      console.log('[Character AI] Master Taxonomy loaded:', masterTaxonomy.length, 'categories');
    } else {
      masterTaxonomy = FALLBACK_CATEGORIES;
    }
  } catch (err) {
    console.warn('[Character AI] Using fallback taxonomy:', err);
    masterTaxonomy = FALLBACK_CATEGORIES;
  }
  return masterTaxonomy;
}

function populateCategoryDropdown(selectedCategoryId = 50) {
  if (!characterCategorySelect) return;
  characterCategorySelect.innerHTML = '';
  const categories = masterTaxonomy.length > 0 ? masterTaxonomy : FALLBACK_CATEGORIES;

  const domains = {};
  categories.forEach(cat => {
    const domain = cat.domain || 'Utilities';
    if (!domains[domain]) domains[domain] = [];
    domains[domain].push(cat);
  });

  Object.keys(domains).forEach(domainName => {
    const optgroup = document.createElement('optgroup');
    optgroup.label = domainName;
    domains[domainName].forEach(cat => {
      const opt = document.createElement('option');
      opt.value = String(cat.id);
      opt.textContent = `${cat.name}`;
      if (Number(cat.id) === Number(selectedCategoryId)) {
        opt.selected = true;
      }
      optgroup.appendChild(opt);
    });
    characterCategorySelect.appendChild(optgroup);
  });
}

function initCharacterSliders() {
  if (characterTtsSpeed && characterTtsSpeedVal) {
    characterTtsSpeed.oninput = () => {
      characterTtsSpeedVal.textContent = `${parseFloat(characterTtsSpeed.value).toFixed(1)}x`;
    };
  }
  if (characterTtsPitch && characterTtsPitchVal) {
    characterTtsPitch.oninput = () => {
      characterTtsPitchVal.textContent = parseFloat(characterTtsPitch.value).toFixed(1);
    };
  }
  if (characterTraitsVerbosity && characterTraitsVerbosityVal) {
    characterTraitsVerbosity.oninput = () => {
      characterTraitsVerbosityVal.textContent = parseFloat(characterTraitsVerbosity.value).toFixed(2);
    };
  }
  if (characterTraitsCreativity && characterTraitsCreativityVal) {
    characterTraitsCreativity.oninput = () => {
      characterTraitsCreativityVal.textContent = parseFloat(characterTraitsCreativity.value).toFixed(2);
    };
  }
  if (characterTraitsHumor && characterTraitsHumorVal) {
    characterTraitsHumor.oninput = () => {
      characterTraitsHumorVal.textContent = parseFloat(characterTraitsHumor.value).toFixed(2);
    };
  }
}

function renderDiscoverHeroBanner() {
  const heroContainer = document.getElementById('ca-discover-hero');
  if (!heroContainer) return;

  if (caActiveCategoryFilter !== 'all' || !caCharacters || caCharacters.length === 0) {
    heroContainer.innerHTML = '';
    return;
  }

  const featured = caCharacters[0];
  if (!featured) {
    heroContainer.innerHTML = '';
    return;
  }

  let traitsObj = {};
  try {
    if (typeof featured.traits === 'string') {
      traitsObj = JSON.parse(featured.traits);
    } else if (typeof featured.traits === 'object' && featured.traits !== null) {
      traitsObj = featured.traits;
    }
  } catch (e) {}

  const primaryTag = (Array.isArray(featured.tags) && featured.tags.length > 0) ? featured.tags[0] : 'Story';
  const genre = traitsObj.genre || `✨ ${primaryTag} Persona`;
  const rating = traitsObj.rating || '⭐ 4.9 • Featured Persona';
  const teaser = traitsObj.teaser || `"${escapeHtml(featured.description || 'Step into an immersive live storyline.')}"`;

  const activeSelection = typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null;
  const currentKey = activeSelection?.key || window.currentModel || '';
  const currentModelId = activeSelection?.modelId || (currentKey.includes('::') ? currentKey.split('::')[1] : currentKey);
  const currentProvider = activeSelection?.provider || (currentKey.includes('::') ? currentKey.split('::')[0] : 'ollama');
  const heroModelName = traitsObj.model || currentModelId || 'Auto';
  const heroModelLabel = typeof window.formatChatModelLabel === 'function'
    ? window.formatChatModelLabel({ id: heroModelName, provider: currentProvider })
    : heroModelName;

  heroContainer.innerHTML = `
    <div class="ca-hero-card">
      <div class="ca-hero-left">
        <div class="ca-hero-badges">
          <span class="ca-hero-badge-tag">🌟 Featured Storyline</span>
          <span class="ca-hero-badge-genre">${escapeHtml(genre)}</span>
          <span class="ca-hero-badge-genre" style="display:inline-flex;align-items:center;gap:4px;background:rgba(59,130,246,0.15);border:1px solid rgba(59,130,246,0.3);color:#60a5fa;"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>${escapeHtml(heroModelLabel)}</span>
          <span style="font-size: 11px; color: #fbbf24; font-weight: 600;">${escapeHtml(rating)}</span>
        </div>
        <h3 class="ca-hero-title">${escapeHtml(featured.name)}</h3>
        <p class="ca-hero-teaser">${teaser}</p>
        <div class="ca-hero-meta">
          <span>🎭 Interactive Roleplay</span>
          <span>⚡ ${escapeHtml(heroModelLabel)}</span>
          <span>📜 High-Stakes Narrative</span>
        </div>
      </div>
      <div class="ca-hero-right">
        <div class="ca-hero-avatar-wrap">
          ${featured.avatarImage ? `<img src="${featured.avatarImage}" style="width:100%;height:100%;object-fit:cover;border-radius:inherit;">` : `<div style="width:100%;height:100%;display:flex;align-items:center;justify-content:center;background:#1e293b;color:#94a3b8;font-size:24px;">🎭</div>`}
        </div>
        <button id="ca-hero-start-btn" class="ca-hero-cta-btn" type="button">
          <span>Enter Storyline</span>
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><line x1="5" y1="12" x2="19" y2="12"></line><polyline points="12 5 19 12 12 19"></polyline></svg>
        </button>
      </div>
    </div>
  `;

  const startBtn = document.getElementById('ca-hero-start-btn');
  if (startBtn) {
    startBtn.onclick = () => selectCACharacter(featured, featured.isDefault);
  }
}

let caLastRenderedCategoryKey = '';

function renderCategoryFilterChips(forceRebuild = false) {
  if (!caCategoryChips) return;
  if (!caCharacters || caCharacters.length === 0) {
    caCategoryChips.innerHTML = '';
    caLastRenderedCategoryKey = '';
    return;
  }

  // Extract unique categories dynamically from loaded character tags
  const dynamicTags = new Set();
  caCharacters.forEach(c => {
    if (Array.isArray(c.tags)) {
      c.tags.forEach(t => dynamicTags.add(t));
    }
  });

  const categoryKey = Array.from(dynamicTags).sort().join('|');
  if (!forceRebuild && categoryKey === caLastRenderedCategoryKey && caCategoryChips.children.length > 0) {
    // Fast path: Just update active classes without DOM thrash
    caCategoryChips.querySelectorAll('.ca-category-chip').forEach(c => {
      c.classList.toggle('active', c.dataset.catId === caActiveCategoryFilter);
    });
    return;
  }
  caLastRenderedCategoryKey = categoryKey;

  const categories = [{ id: 'all', label: '✨ All Universes' }];
  dynamicTags.forEach(tag => {
    categories.push({ id: tag.toLowerCase(), label: tag });
  });

  caCategoryChips.innerHTML = '';

  const fragment = document.createDocumentFragment();
  categories.forEach(cat => {
    const chip = document.createElement('button');
    chip.type = 'button';
    chip.dataset.catId = cat.id;
    chip.className = `ca-category-chip ${caActiveCategoryFilter === cat.id ? 'active' : ''}`;
    chip.textContent = cat.label;
    chip.onclick = () => {
      caActiveCategoryFilter = cat.id;
      caCategoryChips.querySelectorAll('.ca-category-chip').forEach(c => {
        c.classList.toggle('active', c.dataset.catId === caActiveCategoryFilter);
      });
      renderCharacterList();
    };
    fragment.appendChild(chip);
  });
  caCategoryChips.appendChild(fragment);
}

function renderCharacterList() {
  if (!caDiscoverContent) return;
  caDiscoverContent.innerHTML = '';
  renderDiscoverHeroBanner();
  renderCategoryFilterChips();

  const searchTerm = caDiscoverSearch ? caDiscoverSearch.value.trim().toLowerCase() : '';

  if (searchTerm.length > 0) {
    renderSearchResults(searchTerm);
  } else {
    renderSectionWiseDiscover();
  }
}

function renderSearchResults(searchTerm) {
  let filtered = caCharacters.filter(char =>
    (char.name || '').toLowerCase().includes(searchTerm) ||
    (char.description || '').toLowerCase().includes(searchTerm) ||
    (Array.isArray(char.tags) && char.tags.some(t => t.toLowerCase().includes(searchTerm)))
  );

  if (caActiveCategoryFilter !== 'all') {
    filtered = filtered.filter(char => matchesCategoryFilter(char, caActiveCategoryFilter));
  }

  const section = document.createElement('section');
  section.className = 'ca-discover-section';
  section.innerHTML = `<h3 class="section-title">🔍 Search Results (${filtered.length})</h3>`;

  const grid = document.createElement('div');
  grid.className = 'ca-character-list';

  const fragment = document.createDocumentFragment();
  filtered.forEach(char => {
    fragment.appendChild(createCharacterListItem(char, char.isDefault));
  });
  grid.appendChild(fragment);

  if (filtered.length === 0) {
    grid.innerHTML = `<div class="no-results" style="grid-column: 1/-1; text-align: center; padding: 40px; color: var(--text-secondary); opacity: 0.7;">No characters or storylines found matching "${escapeHtml(searchTerm)}"</div>`;
  }

  section.appendChild(grid);
  caDiscoverContent.appendChild(section);
}

function matchesCategoryFilter(char, filterId) {
  const f = filterId.toLowerCase();
  const tags = Array.isArray(char.tags) ? char.tags.map(t => t.toLowerCase()) : [];
  const name = (char.name || '').toLowerCase();
  const desc = (char.description || '').toLowerCase();

  if (f === 'all') return true;
  return tags.includes(f) || desc.includes(f) || name.includes(f);
}

function renderSectionWiseDiscover() {
  if (!caCharacters || caCharacters.length === 0) {
    caDiscoverContent.innerHTML = `
      <div class="no-results" style="display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 80px 20px; text-align: center; color: var(--text-secondary);">
        <div style="font-size: 3.4rem; margin-bottom: 16px; filter: drop-shadow(0 6px 16px rgba(59,130,246,0.3));">🎭</div>
        <h3 style="color: #ffffff; font-size: 1.25rem; font-weight: 700; margin: 0 0 8px; letter-spacing: -0.01em;">Persona Universe Ready</h3>
        <p style="font-size: 13px; max-width: 440px; margin: 0 auto 20px; line-height: 1.5; color: #8b949e;">Default roster is clean. Add your curated plug-and-play story cards in <code>persona_roster.rs</code> or click below to create a custom persona.</p>
        <button id="ca-empty-create-btn" type="button" class="create-persona-btn" style="cursor: pointer; padding: 9px 20px; font-size: 13px;">+ Create Custom Persona</button>
      </div>
    `;
    const emptyCreateBtn = document.getElementById('ca-empty-create-btn');
    if (emptyCreateBtn) {
      emptyCreateBtn.onclick = () => openCAModal();
    }
    return;
  }

  if (caActiveCategoryFilter !== 'all') {
    const filtered = caCharacters.filter(char => matchesCategoryFilter(char, caActiveCategoryFilter));
    const title = getCategoryTitle(caActiveCategoryFilter);
    renderCategorySection(title, filtered, 'filtered');
    return;
  }

  // Render all active personas
  renderCategorySection('✨ Available Personas', caCharacters, 'roster');
}

function getCategoryTitle(filterId) {
  return `✨ ${filterId.charAt(0).toUpperCase() + filterId.slice(1)} Personas`;
}

function renderCategorySection(title, characters, domainClass) {
  if (!characters || characters.length === 0) return;

  const section = document.createElement('section');
  section.className = `ca-discover-section domain-${domainClass}`;
  section.innerHTML = `<h3 class="section-title">${title}</h3>`;

  const grid = document.createElement('div');
  grid.className = 'ca-character-list';

  const fragment = document.createDocumentFragment();
  characters.forEach(char => {
    fragment.appendChild(createCharacterListItem(char, char.isDefault));
  });
  grid.appendChild(fragment);

  section.appendChild(grid);
  caDiscoverContent.appendChild(section);
}

function createCharacterListItem(character, isDefault) {
  const item = document.createElement('div');
  item.className = 'ca-char-item';
  if (isDefault) item.classList.add('default');
  if (caActiveCharacter?.id === character.id) item.classList.add('active');

  const avatarContent = character.avatarImage
    ? `<img src="${character.avatarImage}" loading="lazy" decoding="async" style="width:100%;height:100%;object-fit:cover;border-radius:inherit;">`
    : (character.avatar || '🎭');

  const tagsList = Array.isArray(character.tags) ? character.tags : [];
  const primaryTag = tagsList[0] || 'Story';
  const tagPills = tagsList.slice(0, 2).map(t => `<span class="ca-char-tag-pill">${escapeHtml(t)}</span>`).join('');
  const desc = character.description || '';

  // AI model resolution for this card
  let charModel = null;
  try {
    const t = typeof character.traits === 'string' ? JSON.parse(character.traits) : character.traits;
    if (t && t.model) charModel = t.model;
  } catch (e) {}

  const activeSelection = typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null;
  const currentKey = activeSelection?.key || window.currentModel || '';
  const currentModelId = activeSelection?.modelId || (currentKey.includes('::') ? currentKey.split('::')[1] : currentKey);
  const currentProvider = activeSelection?.provider || (currentKey.includes('::') ? currentKey.split('::')[0] : 'ollama');

  const rawModelName = charModel || currentModelId || 'Auto';
  const cardModelLabel = typeof window.formatChatModelLabel === 'function'
    ? window.formatChatModelLabel({ id: rawModelName, provider: currentProvider })
    : rawModelName;

  item.innerHTML = `
    <div>
      <div class="ca-char-item-header">
        <div class="ca-char-item-avatar-container">
          ${avatarContent}
        </div>
        <div class="ca-char-item-title-container">
          <div style="display: flex; align-items: center; justify-content: space-between; width: 100%; gap: 6px;">
            <div class="ca-char-item-name">${escapeHtml(character.name)}</div>
            <span class="ca-char-domain-pill">${escapeHtml(primaryTag)}</span>
          </div>
          <div style="font-size: 11px; color: #64748b; font-weight: 500;">Story Persona</div>
        </div>
      </div>
      <div class="ca-char-item-desc">
        ${escapeHtml(desc)}
      </div>
    </div>
    <div class="ca-char-item-footer">
      <div class="ca-char-tags-wrap">
        <span class="ca-char-model-pill" title="AI Model: ${escapeHtml(cardModelLabel)}">
          <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
          ${escapeHtml(cardModelLabel)}
        </span>
        ${tagPills}
      </div>
      <div class="ca-char-rating">
        <span>⭐</span>
        <span>4.9</span>
      </div>
    </div>
  `;

  item.addEventListener('click', () => {
    selectCACharacter(character, isDefault);
  });
  return item;
}

// ============== CHARACTER AI HANDLERS ==============

// Helper to preprocess and format roleplay messages with clear paragraph separation
function formatRoleplayContent(rawText, characterName = '') {
  if (!rawText || typeof rawText !== 'string' || !rawText.trim()) return '';

  let formatted = rawText;

  if (formatted.includes('"') || formatted.includes('”') || formatted.includes('“')) {
    // 1. Separate quote followed immediately by asterisk action on same line
    formatted = formatted.replace(/(["”])\s*(\*[^*\n]+\*)/g, '$1\n\n$2');

    // 2. Separate asterisk action followed immediately by quote on same line
    formatted = formatted.replace(/(\*[^*\n]+\*)\s*(["“])/g, '$1\n\n$2');

    // 3. Separate consecutive quotes onto separate lines
    formatted = formatted.replace(/(["”])\s*(["“])/g, '$1\n\n$2');
  }

  // 4. Render Markdown
  let html = renderMarkdown(formatted);

  // 5. Wrap double-quoted spoken dialogue ("..." or “...”) in high-contrast dialogue tag
  if (html && (html.includes('"') || html.includes('“') || html.includes('”'))) {
    html = html.replace(/(?<!=)(["“][^"”<>\n]+["”])/g, '<span class="ca-dialogue-text">$1</span>');
  }

  return html;
}

function buildCAAssistantMessageEl(msg) {
  const avatarHtml = caActiveCharacter?.avatarImage
    ? `<img src="${caActiveCharacter.avatarImage}" class="ca-msg-avatar-img">`
    : caActiveCharacter?.avatar || '🤖';

  const msgEl = document.createElement('div');
  msgEl.className = 'ca-wrapper assistant';
  msgEl.innerHTML = `
    <div class="ca-message assistant">
      <span class="char-name-tag">${avatarHtml} ${caActiveCharacter?.name || 'AI'}</span>
      <div class="message-content ca-msg-content-text"></div>
      <div class="ca-tts-wrapper">
        <button class="ca-tts-btn ca-tts-trigger" title="Read aloud" data-content=""><svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg></button>
      </div>
    </div>
  `;

  const contentEl = msgEl.querySelector('.message-content');
  const ttsBtn = msgEl.querySelector('.ca-tts-trigger');

  try {
    const cleaned = msg.content.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
    const full = JSON.parse(cleaned);
    const blocks = Array.isArray(full) ? full : (Array.isArray(full?.blocks) ? full.blocks : null);
    if (blocks) {
      renderBlocks(blocks, contentEl);
      const rawText = blocks.filter(b => b.type === 'text').map(b => b.content).join('\n');
      ttsBtn.dataset.content = rawText.replace(/"/g, '&quot;');
    } else throw new Error("Not block JSON");
  } catch (e) {
    contentEl.innerHTML = formatRoleplayContent(msg.content, caActiveCharacter?.name);
    ttsBtn.dataset.content = msg.content.replace(/"/g, '&quot;');
  }
  // Single-pass thought styling (eliminates redundant multi-pass DOM traversal)
  applyThoughtStyling(contentEl);
  return msgEl;
}

function buildCAUserMessageEl(msg) {
  const displayContent = stripCAHiddenContext(msg.content);
  const msgEl = document.createElement('div');
  msgEl.className = 'ca-wrapper user';
  msgEl.innerHTML = `
    <div class="ca-message user">
      <div class="ca-msg-content-text">${escapeHtml(displayContent)}</div>
    </div>
    <div class="message-actions">
      <button class="message-action-btn ca-undo-btn" title="Undo message pair"></button>
    </div>
  `;

  const undoBtn = msgEl.querySelector('.ca-undo-btn');
  if (undoBtn) {
    undoBtn.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7v6h6"></path><path d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13"></path></svg>`;
    undoBtn.onclick = (e) => {
      e.stopPropagation();

      let assistantWrapper = msgEl.nextElementSibling;
      if (assistantWrapper && !assistantWrapper.classList.contains("assistant")) {
        assistantWrapper = null;
        let sibling = msgEl.nextElementSibling;
        while (sibling) {
          if (sibling.classList.contains("assistant")) {
            assistantWrapper = sibling;
            break;
          }
          sibling = sibling.nextElementSibling;
        }
      }

      const userText = msg.content;

      msgEl.style.display = "none";
      if (assistantWrapper) {
        assistantWrapper.style.display = "none";
      }

      let isUndoCancelled = false;

      const popup = document.createElement("div");
      popup.classList.add("undo-popup");
      popup.innerHTML = `
        <span>Message pair hidden from screen & DB</span>
        <button class="undo-popup-btn">Restore Chat</button>
      `;
      document.body.appendChild(popup);
      setTimeout(() => popup.classList.add("show"), 50);

      const deleteTimeout = setTimeout(async () => {
        popup.classList.remove("show");
        setTimeout(() => popup.remove(), 200);

        if (!isUndoCancelled) {
          msgEl.remove();
          if (assistantWrapper) {
            assistantWrapper.remove();
          }

          try {
            await ipcInvoke("delete_character_message_pair", {
              characterId: caActiveCharacter.id,
              sessionId: caActiveSessionId,
              userContent: userText.trim()
            });
            console.log("[UNDO] Successfully deleted character message pair from DB");

            const msgIndex = caChatHistory.indexOf(msg);
            if (msgIndex !== -1) {
              caChatHistory.splice(msgIndex, 1);
              if (msgIndex < caChatHistory.length && caChatHistory[msgIndex].role === 'assistant') {
                caChatHistory.splice(msgIndex, 1);
              }
            }
          } catch (err) {
            console.error("[UNDO] Failed to delete character message pair from DB:", err);
          }
        }
      }, 2000);

      popup.querySelector(".undo-popup-btn").onclick = (ev) => {
        ev.stopPropagation();
        isUndoCancelled = true;
        clearTimeout(deleteTimeout);

        msgEl.style.display = "flex";
        if (assistantWrapper) {
          assistantWrapper.style.display = "flex";
        }

        popup.classList.remove("show");
        setTimeout(() => popup.remove(), 200);
      };
    };
  }
  return msgEl;
}

// Render Character AI Chat History
function renderCAChatHistory() {
  if (!caChatHistoryEl) return;

  // Clear existing content
  caChatHistoryEl.innerHTML = '';

  const renderStoryChoices = (container) => {
    if (!caActiveCharacter) return;

    // Check if card defined custom choices
    let traitsObj = {};
    try {
      if (typeof caActiveCharacter.traits === 'string') traitsObj = JSON.parse(caActiveCharacter.traits);
      else if (typeof caActiveCharacter.traits === 'object' && caActiveCharacter.traits !== null) traitsObj = caActiveCharacter.traits;
    } catch (e) {}

    const choices = Array.isArray(traitsObj.story_choices) && traitsObj.story_choices.length > 0
      ? traitsObj.story_choices
      : null;

    if (!choices || choices.length === 0) {
      return;
    }

    const choicesWrapper = document.createElement('div');
    choicesWrapper.className = 'ca-story-choices-container';
    container.appendChild(choicesWrapper);

    choices.forEach(choiceText => {
      const choiceBtn = document.createElement('button');
      choiceBtn.type = 'button';
      choiceBtn.className = 'ca-story-choice-btn';
      choiceBtn.textContent = choiceText;
      choiceBtn.onclick = () => {
        if (caChatInput) {
          caChatInput.value = choiceText;
          caChatInput.disabled = false;
          resizeCAChatInput();
          updateCAComposerState();
          choicesWrapper.style.display = 'none';
          setTimeout(() => {
            if (caSendBtn) caSendBtn.click();
          }, 60);
        }
      };
      choicesWrapper.appendChild(choiceBtn);
    });
  };

  if (caChatHistory.length === 0 && caActiveCharacter) {
    // Show character greeting as first message
    if (caActiveCharacter.greeting) {
      const greetingEl = document.createElement('div');
      greetingEl.className = 'ca-message assistant';
      const avatarHtml = caActiveCharacter.avatarImage
        ? `<img src="${caActiveCharacter.avatarImage}" class="ca-msg-avatar-img">`
        : caActiveCharacter.avatar || '🤖';

      greetingEl.innerHTML = `
        <span class="char-name-tag">${avatarHtml} ${caActiveCharacter.name || 'AI'}</span>
        <div class="message-content ca-msg-content-text">${formatRoleplayContent(caActiveCharacter.greeting, caActiveCharacter.name)}</div>
        <div class="ca-tts-wrapper">
          <button class="ca-tts-btn ca-tts-trigger" title="Read aloud" data-content="${caActiveCharacter.greeting.replace(/"/g, '&quot;')}"><svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg></button>
        </div>
      `;
      caChatHistoryEl.appendChild(greetingEl);

      // Offer dynamic story branch options on opening scene
      renderStoryChoices(caChatHistoryEl);
    }
    return;
  }

  // If conversation has messages and starts with user reply, render character's opening scenario at top
  if (caActiveCharacter?.greeting && caChatHistory.length > 0 && caChatHistory[0].role === 'user') {
    const startScenarioEl = document.createElement('div');
    startScenarioEl.className = 'ca-wrapper assistant ca-starting-scenario-wrapper';
    const avatarHtml = caActiveCharacter.avatarImage
      ? `<img src="${caActiveCharacter.avatarImage}" class="ca-msg-avatar-img">`
      : caActiveCharacter.avatar || '🤖';

    startScenarioEl.innerHTML = `
      <div class="ca-message assistant">
        <span class="char-name-tag">${avatarHtml} ${caActiveCharacter.name || 'AI'} <span style="font-size: 10px; opacity: 0.6; font-weight: normal; margin-left: 6px;">[Starting Scenario]</span></span>
        <div class="message-content ca-msg-content-text">${formatRoleplayContent(caActiveCharacter.greeting, caActiveCharacter.name)}</div>
        <div class="ca-tts-wrapper">
          <button class="ca-tts-btn ca-tts-trigger" title="Read aloud" data-content="${caActiveCharacter.greeting.replace(/"/g, '&quot;')}"><svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg></button>
        </div>
      </div>
    `;
    caChatHistoryEl.appendChild(startScenarioEl);
  }

  // Batched DOM insertion using DocumentFragment for maximum performance
  const historyFragment = document.createDocumentFragment();
  caChatHistory.forEach((msg) => {
    if (msg.role === 'user') {
      const cleanedUserContent = stripCAHiddenContext(msg.content);
      if (!cleanedUserContent.trim() && msg.content.includes('[System Context:')) {
        return;
      }
      const msgEl = buildCAUserMessageEl(msg);
      if (msgEl) historyFragment.appendChild(msgEl);
    } else {
      const msgEl = buildCAAssistantMessageEl(msg);
      if (msgEl) historyFragment.appendChild(msgEl);
    }
  });

  caChatHistoryEl.appendChild(historyFragment);

  // If last message was from assistant, offer quick story choice chips
  const lastMessage = caChatHistory[caChatHistory.length - 1];
  if (lastMessage && lastMessage.role === 'assistant' && !caIsStreaming) {
    renderStoryChoices(caChatHistoryEl);
  }

  // Scroll to bottom
  caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
}

// Show/Hide Focus Mode (Premium Blueprint: Dual-Screen)
function setFocusMode(isChatMode) {
  const selectScreen = document.getElementById('ca-screen-select');
  const chatScreen = document.getElementById('ca-screen-chat');

  if (isChatMode) {
    if (selectScreen) selectScreen.classList.remove('active');
    if (chatScreen) chatScreen.classList.add('active');
  } else {
    if (selectScreen) selectScreen.classList.add('active');
    if (chatScreen) chatScreen.classList.remove('active');
  }
}

// Select a character and load chat from backend
async function selectCACharacter(character, isDefault) {
  caActiveCharacter = character;
  addToRecents(character, isDefault);
  caIsStreaming = false;
  caStopRequested = false;
  caCancelledByUser = false;

  // STRICT ISOLATION: Clear history immediately
  caChatHistory = [];
  renderCAChatHistory();

  // Enter Chat Mode
  setFocusMode(true);

  // Update chat header info (Premium Presence)
  if (caChatName) caChatName.textContent = character.name;
  if (caChatDesc) caChatDesc.textContent = character.description;

  // Handle Avatar (Emoji vs Image)
  if (caChatAvatarEmoji && caChatAvatarImg) {
    if (character.avatarImage) {
      caChatAvatarImg.src = character.avatarImage;
      caChatAvatarImg.style.display = 'block';
      caChatAvatarEmoji.style.display = 'none';
    } else {
      caChatAvatarEmoji.textContent = character.avatar || '🎭';
      caChatAvatarEmoji.style.display = 'block';
      caChatAvatarImg.style.display = 'none';
    }
  }

  // Enable input (Grounded Bar)
  if (caChatInput) {
    caChatInput.disabled = false;
    caChatInput.placeholder = `Message ${character.name}...`;
    caChatInput.value = '';
    resizeCAChatInput();
  }
  updateCAComposerState();

  // Load sessions for this character
  await loadCASessions(character.id);
  populateCAModelList();

  // Load chat history from DB (use first/active session)
  try {
    const backendMessages = await ipcInvoke('get_character_chat', {
      characterId: character.id,
      sessionId: caActiveSessionId
    });
    caChatHistory = mergeCAHistoryWithInterrupted(backendMessages, character.id, caActiveSessionId);
    renderCAChatHistory();
    renderSessionDropdown();
  } catch (e) {
    console.error('[Character AI] Failed to load chat:', e);
  }
}

// Load all sessions for a character
async function loadCASessions(characterId) {
  try {
    caSessions = await ipcInvoke('get_character_sessions', { characterId });
    if (caSessions.length > 0) {
      caActiveSessionId = caSessions[0].id; // Most recent session
    } else {
      // Create default session if none exist
      caActiveSessionId = await ipcInvoke('create_character_session', {
        characterId,
        name: 'Chat 1'
      });
      caSessions = await ipcInvoke('get_character_sessions', { characterId });
    }
  } catch (e) {
    console.error('[Character AI] Failed to load sessions:', e);
    caSessions = [];
    caActiveSessionId = null;
  }
}

// Switch to a different session
async function switchCASession(sessionId, force = false) {
  if (!caActiveCharacter) return;
  if (!force && sessionId === caActiveSessionId) return;

  caActiveSessionId = sessionId;
  caChatHistory = [];
  renderCAChatHistory();

  try {
    const backendMessages = await ipcInvoke('get_character_chat', {
      characterId: caActiveCharacter.id,
      sessionId: sessionId
    });
    caChatHistory = mergeCAHistoryWithInterrupted(backendMessages, caActiveCharacter.id, sessionId);
    renderCAChatHistory();
    renderSessionDropdown();
  } catch (e) {
    console.error('[Character AI] Failed to switch session:', e);
  }
}

// Create a new session for the current character
async function createCASession() {
  if (!caActiveCharacter) return;

  try {
    const newId = await ipcInvoke('create_character_session', {
      characterId: caActiveCharacter.id,
      name: 'New Chat'  // Will be renamed to first message content
    });

    // Reload sessions list
    caSessions = await ipcInvoke('get_character_sessions', { characterId: caActiveCharacter.id });

    // Force switch to new session (clears chat, updates dropdown)
    await switchCASession(newId, true);

    showToast('New chat created');
  } catch (e) {
    console.error('[Character AI] Failed to create session:', e);
    showToast('Failed to create new chat');
  }
}

// Render session dropdown in chat header
function renderSessionDropdown() {
  // Find or create session selector container
  let sessionContainer = document.getElementById('ca-session-container');
  if (!sessionContainer && caChatHeader) {
    sessionContainer = document.createElement('div');
    sessionContainer.id = 'ca-session-container';
    sessionContainer.className = 'ca-session-container';
    caChatHeader.appendChild(sessionContainer);
  }
  if (!sessionContainer) return;

  const activeSession = caSessions.find(s => s.id === caActiveSessionId);
  const activeSessionName = stripCAHiddenContext(activeSession?.name || 'Untitled chat') || 'Untitled chat';
  if (caChatStripSummary) {
    caChatStripSummary.textContent = truncateCAUiText(activeSessionName, 44);
    caChatStripSummary.title = activeSessionName;
  }

  sessionContainer.innerHTML = `
    <div class="ca-session-picker">
      <select id="ca-session-select" class="ca-session-select">
        ${caSessions.map(s => {
    const sessionLabel = truncateCAUiText(stripCAHiddenContext(s.name || 'Untitled chat') || 'Untitled chat', 40);
    return `<option value="${s.id}" ${s.id === caActiveSessionId ? 'selected' : ''}>${escapeHtml(sessionLabel)}</option>`;
  }).join('')}
      </select>
    </div>
    <div class="ca-session-actions">
      <button id="ca-new-chat-btn" class="ca-new-chat-btn" type="button" title="New Chat">+</button>
      <button id="ca-delete-session-btn" class="ca-delete-session-btn" type="button" title="Delete Current Chat"><svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path><line x1="10" y1="11" x2="10" y2="17"></line><line x1="14" y1="11" x2="14" y2="17"></line></svg></button>
    </div>
  `;

  // Attach event listeners
  const selectEl = document.getElementById('ca-session-select');
  const newChatBtn = document.getElementById('ca-new-chat-btn');
  const deleteBtn = document.getElementById('ca-delete-session-btn');

  if (selectEl) {
    selectEl.addEventListener('change', (e) => switchCASession(e.target.value));
  }
  if (newChatBtn) {
    newChatBtn.addEventListener('click', createCASession);
  }
  if (deleteBtn) {
    deleteBtn.addEventListener('click', deleteCASession);
  }
}

// Delete the current session
// NOTE: Do NOT call confirm() here. The security layer (brokerInvoke) already
// shows a confirmation modal for destructive operations like delete_character_session.
// Calling confirm() would trigger a SECOND modal because window.confirm is overridden
// to be async, and without `await` the guard is bypassed, causing race conditions.
async function deleteCASession() {
  if (!caActiveCharacter || !caActiveSessionId) return;

  try {
    // The security broker handles user confirmation via showConfirmation()
    const result = await ipcInvoke('delete_character_session', {
      characterId: caActiveCharacter.id,
      sessionId: caActiveSessionId
    });

    // Check if user denied the operation in the security modal
    if (result && result.denied) {
      console.log('[Character AI] User cancelled deletion');
      return;
    }

    const interruptedKey = getCAInterruptedKey(caActiveCharacter.id, caActiveSessionId);
    if (interruptedKey) interruptedCharacterMessages.delete(interruptedKey);

    showToast('Chat deleted');

    // Reload sessions list directly
    caSessions = await ipcInvoke('get_character_sessions', { characterId: caActiveCharacter.id });

    // If no sessions left, create a fresh one immediately
    if (caSessions.length === 0) {
      caActiveSessionId = await ipcInvoke('create_character_session', {
        characterId: caActiveCharacter.id,
        name: 'Chat 1'
      });
      caSessions = await ipcInvoke('get_character_sessions', { characterId: caActiveCharacter.id });
    }

    // Force switch to first available session
    if (caSessions.length > 0) {
      await switchCASession(caSessions[0].id, true);
    } else {
      // Fallback
      caActiveSessionId = null;
      caChatHistory = [];
      renderCAChatHistory();
      renderSessionDropdown();
    }
  } catch (e) {
    console.error('[Character AI] Failed to delete session:', e);
    showToast('Failed to delete chat');
  }
}

function deleteCACharacterBtnClick() {
  if (editingCharacterId) {
    const idToDelete = editingCharacterId;
    // Close modal first
    closeCAModal();
    // Then delete
    deleteCACharacter(idToDelete);
  }
}

// Initial Layout Setup
if (caSidebar) {
  // Default to Selection Mode on load
  setFocusMode(false);
}

// Send message in Character AI chat via Backend
async function sendCAMessage() {
  if (!caActiveCharacter || !caChatInput || caIsStreaming || !caActiveSessionId) return;

  const content = caChatInput.value.trim();
  if (!content) return;

  // Clear input immediately
  caChatInput.value = '';
  resizeCAChatInput();

  // Remove any leftover story choices chips
  const storyChoices = caChatHistoryEl?.querySelectorAll('.ca-story-choices-container');
  if (storyChoices) {
    storyChoices.forEach(el => el.remove());
  }

  // Optimistic update
  const userMsgObj = { role: 'user', content };
  caChatHistory.push(userMsgObj);

  // Append user message directly to DOM (zero full-history teardown)
  const userMsgEl = buildCAUserMessageEl(userMsgObj);
  if (userMsgEl && caChatHistoryEl) {
    caChatHistoryEl.appendChild(userMsgEl);
    caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
  }

  // Reset streaming state
  caRawAssistantResponse = '';
  caLastRenderedLength = 0;
  caPendingRender = false;
  caIsStreaming = true;
  caStopRequested = false;
  caCancelledByUser = false;
  updateCAComposerState();

  // Show thinking indicator
  const thinkingIndicator = document.getElementById('ca-typing');
  if (thinkingIndicator) {
    updateCharacterThinkingStatus('Thinking');
  }

  // IPC: Start generation immediately
  try {
    const activeAi = getActiveAiModelAndProvider();
    const resolvedModel = activeAi.model || 'default';
    const resolvedProvider = activeAi.provider || null;
    if (!resolvedModel || resolvedModel === 'default') {
      throw new Error('No detected model is available.');
    }
    const contextPrefix = getFullContext() ? `[System Context: ${getFullContext()}]\n\n` : '';

    currentQuerySessionId = crypto.randomUUID();
    await ipcInvoke('chat_with_character', {
      characterId: caActiveCharacter.id,
      sessionId: caActiveSessionId,
      userMessage: contextPrefix + content,
      model: resolvedModel,
      provider: resolvedProvider,
      querySessionId: currentQuerySessionId
    });
  } catch (e) {
    console.error('[Character AI] Chat error:', e);
    if (thinkingIndicator) thinkingIndicator.classList.remove('active');
    caChatHistory.push({ role: 'assistant', content: "Error: " + e });
    renderCAChatHistory();
    caIsStreaming = false;
    caStopRequested = false;
    updateCAComposerState();
  }
}

async function stopCAMessage() {
  if (!caIsStreaming || caStopRequested) return;

  if (caPendingRenderTimer) {
    clearTimeout(caPendingRenderTimer);
    caPendingRenderTimer = null;
  }
  caPendingRender = false;

  caStopRequested = true;
  finishCAThinkingStatus();
  caCancelledByUser = true;
  updateCAComposerState();

  const segment = getCAActiveThinkingSegment();
  if (segment) {
    setThinkingSegmentText(segment, 'Stopping response...');
  }
  const thinkingIndicator = document.getElementById('ca-typing');
  if (thinkingIndicator) {
    thinkingIndicator.innerText = 'Stopping response...';
    thinkingIndicator.classList.add('active');
  }

  try {
    await ipcInvoke('cancel_character_chat');
  } catch (e) {
    console.error('[Character AI] Stop error:', e);
    caStopRequested = false;
    caCancelledByUser = false;
    updateCAComposerState();
    if (thinkingIndicator && !caRawAssistantResponse) {
      thinkingIndicator.classList.remove('active');
    }
    showToast('Failed to stop character response');
  }
}

// Global listeners for Character AI Streaming
function appendAuthorizationCard(id, prompt, action, risk_level, warning) {
  const msgWrapper = document.createElement("div");
  msgWrapper.id = `auth-wrapper-${id}`;
  msgWrapper.classList.add("message-wrapper", "assistant", "auth-request");

  const card = document.createElement("div");
  card.classList.add("auth-card");

  const isHighRisk = (risk_level === 'High');
  if (isHighRisk) {
    card.style.borderLeftColor = '#ef4444';
  }

  // Logic to determine if we should show a preview
  let previewHtml = "";
  if (action && action.action === "connector_op") {
    const op = action.op;
    const params = action.params || {};

    // Check for email tools
    if (op === "send_email" || op === "create_draft" || op === "reply_email") {
      const body = params.body || params.content || "";
      const htmlBody = params.html_body || params.htmlBody || "";
      const subject = params.subject || "(No Subject)";
      const to = params.to || "Unknown Recipient";

      previewHtml = `
        <div class="auth-preview-box">
          <div class="auth-preview-header">
            <strong>To:</strong> ${to}<br>
            <strong>Subject:</strong> ${subject}
          </div>
          <div class="auth-preview-content">
            ${htmlBody ?
          `<iframe srcdoc="${htmlBody.replace(/"/g, '&quot;').replace(/<\/iframe>/gi, '&lt;/iframe&gt;')}"></iframe>`
          : `<div class="auth-preview-text">${body}</div>`}
          </div>
        </div>
      `;
    }
  } else if (action && action.action === "execute_powershell") {
    previewHtml = `
      <div class="auth-preview-box" style="font-family: 'Consolas', monospace;">
        <span class="auth-preview-label">PowerShell Command</span>
        <div style="color: #4ade80;">> ${action.command}</div>
      </div>
    `;
  } else if (action && action.action === "file_system_op" && action.content) {
    previewHtml = `
      <div class="auth-preview-box">
        <span class="auth-preview-label">Content Preview</span>
        <pre style="margin: 0; white-space: pre-wrap; font-family: inherit;">${action.content}</pre>
      </div>
    `;
  }

  let warningHtml = "";
  if (isHighRisk && warning) {
    warningHtml = `
      <div class="auth-warning-box" style="margin-top: 12px; padding: 12px; background: rgba(239, 68, 68, 0.08); border: 1px solid rgba(239, 68, 68, 0.25); border-radius: 6px; color: #fca5a5; font-size: 13px; line-height: 1.5; text-align: left;">
        <div style="font-weight: 700; color: #ef4444; margin-bottom: 4px; text-transform: uppercase; font-size: 11px; letter-spacing: 0.5px; display: flex; align-items: center; gap: 4px;">
          <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>
          Potential Hazard (AI Analysis)
        </div>
        ${warning}
      </div>
    `;
  }

  const headerIcon = isHighRisk ?
    `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="#ef4444" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>` :
    `<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"></path></svg>`;

  const headerTitle = isHighRisk ?
    `<span style="color: #ef4444; font-weight: bold; font-size: 0.9rem;">🔴 WARNING: Dangerous Action</span>` :
    `<span class="auth-title">System Authorization</span>`;

  card.innerHTML = `
    <div class="auth-header">
      <span class="auth-icon">${headerIcon}</span>
      ${headerTitle}
    </div>
    <div class="auth-body">
      <p class="auth-prompt" style="${isHighRisk ? 'color: #fff; font-weight: 600;' : ''}">${prompt}</p>
      ${warningHtml}
      ${previewHtml}
    </div>
    <div class="auth-footer" style="display: flex; gap: 8px; justify-content: flex-end; width: 100%; flex-wrap: wrap;">
      <button class="auth-btn reject" id="reject-${id}">Reject</button>
      <button class="auth-btn always-allow" id="always-allow-${id}" style="background: rgba(138, 180, 248, 0.15); border: 1px solid rgba(138, 180, 248, 0.3); color: #8ab4f8; padding: 8px 14px; border-radius: 6px; font-size: 0.85rem; font-weight: 600; cursor: pointer; transition: all 0.2s;">Allow all for this task</button>
      <button class="auth-btn allow" id="allow-${id}" style="${isHighRisk ? 'background: #ef4444; color: #fff; border-color: #ef4444;' : ''}">Allow</button>
    </div>
  `;

  msgWrapper.appendChild(card);

  let isLiveAuth = false;
  let historyEl = document.getElementById('chat-history');

  if (historyEl) {
    historyEl.appendChild(msgWrapper);
    scrollToBottom();
  }

  // Disable both potential inputs to prevent out-of-order messages
  const chatInput = document.getElementById('chat-input');
  const caChatInput = document.getElementById('ca-chat-input');

  if (chatInput) {
    chatInput.disabled = true;
    chatInput.placeholder = "Awaiting authorization decision...";
  }
  if (caChatInput) {
    caChatInput.disabled = true;
    caChatInput.placeholder = "Awaiting authorization decision...";
  }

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

      // Update header text to show resolution
      const title = card.querySelector('.auth-title') || card.querySelector('span[style*="#ef4444"]');
      if (title) title.textContent = allowed ? (alwaysAllow ? 'Always Allowed Task' : 'Authorization Granted') : 'Authorization Denied';

      // Re-enable inputs
      if (chatInput) {
        chatInput.disabled = false;
        chatInput.placeholder = "Ask anything...";
      }
      if (caChatInput) {
        caChatInput.disabled = false;
        caChatInput.placeholder = "Ask anything...";
      }

      // Smoothly remove the card after a short delay to allow the user to see the result
      setTimeout(() => {
        msgWrapper.classList.add('vanishing');
        setTimeout(() => {
          msgWrapper.remove();
          if (isLiveAuth) {
            const liveAuthOverlay = document.getElementById('live-auth-overlay');
            if (liveAuthOverlay) liveAuthOverlay.classList.add('hidden');
          }
        }, 400);
      }, 1200);
    } catch (e) {
      console.error('[AUTH] Failed to send response:', e);
    }
  };

  if (allowBtn) allowBtn.onclick = () => resolveRequest(true, false);
  if (rejectBtn) rejectBtn.onclick = () => resolveRequest(false, false);
  if (alwaysAllowBtn) alwaysAllowBtn.onclick = () => resolveRequest(true, true);
}


listen("permission-request", (event) => {
  const { id, prompt, action, risk_level, warning } = event.payload;
  console.log('[FRONTEND] Permission requested:', id, prompt, risk_level);
  appendAuthorizationCard(id, prompt, action, risk_level, warning);
});

listen('char-thinking', (event) => {
  if (!caIsStreaming || caStopRequested) return;
  const meta = unwrapEventPayload(event);
  if (meta.querySessionId && currentQuerySessionId && meta.querySessionId !== currentQuerySessionId) {
    return;
  }
  const text = typeof meta.payload === 'string' ? meta.payload : 'Thinking';
  updateCharacterThinkingStatus(text);
});

// PERF: Update coalescing & progressive block streaming for Character AI
let caLastRenderTime = 0;

function splitCAStreamBlocks(text) {
  if (!text) return { completed: '', tail: '' };
  const codeFences = (text.match(/```/g) || []).length;
  if (codeFences % 2 !== 0) {
    const lastFenceIdx = text.lastIndexOf('```');
    return {
      completed: text.substring(0, lastFenceIdx),
      tail: text.substring(lastFenceIdx)
    };
  }
  const lastDoubleNewline = text.lastIndexOf('\n\n');
  if (lastDoubleNewline !== -1) {
    return {
      completed: text.substring(0, lastDoubleNewline + 2),
      tail: text.substring(lastDoubleNewline + 2)
    };
  }
  return { completed: '', tail: text };
}

function renderProgressiveRoleplayStream(activeTextEl, rawText, characterName = '') {
  if (!activeTextEl) return;
  if (!rawText || !rawText.trim()) {
    activeTextEl.innerHTML = '';
    return;
  }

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

  const { completed, tail } = splitCAStreamBlocks(rawText);

  if (completed && completed !== activeTextEl._lastCommittedText) {
    committedEl.innerHTML = formatRoleplayContent(completed, characterName);
    applyThoughtStyling(committedEl);
    activeTextEl._lastCommittedText = completed;
  } else if (!completed && activeTextEl._lastCommittedText) {
    committedEl.innerHTML = '';
    activeTextEl._lastCommittedText = '';
  }

  if (tail) {
    tailEl.innerHTML = formatRoleplayContent(tail, characterName);
  } else {
    tailEl.innerHTML = '';
  }
}

function scheduleCARender() {
  if (caPendingRender) return;
  caPendingRender = true;

  const now = performance.now();
  const elapsed = now - caLastRenderTime;
  const delay = elapsed >= CA_RENDER_CADENCE_MS ? 0 : (CA_RENDER_CADENCE_MS - elapsed);

  if (delay === 0) {
    requestAnimationFrame(flushCARender);
  } else {
    caPendingRenderTimer = setTimeout(() => {
      caPendingRenderTimer = null;
      requestAnimationFrame(flushCARender);
    }, delay);
  }
}

function flushCARender() {
  if (caPendingRenderTimer) {
    clearTimeout(caPendingRenderTimer);
    caPendingRenderTimer = null;
  }
  caPendingRender = false;
  caLastRenderTime = performance.now();

  if (!caChatHistoryEl) return;
  const lastMsgWrapper = caChatHistoryEl.querySelector('.ca-wrapper.assistant.streaming');
  const lastMsgEl = lastMsgWrapper ? lastMsgWrapper.querySelector('.message-content') : null;
  if (!lastMsgEl) return;

  if (caRawAssistantResponse.length > caLastRenderedLength) {
    caLastRenderedLength = caRawAssistantResponse.length;

    const threshold = 35;
    const isAtBottom = (caChatHistoryEl.scrollHeight - caChatHistoryEl.scrollTop - caChatHistoryEl.clientHeight) < threshold;

    const startsWithJson = /^\s*(\[|\{|```json)/i.test(caRawAssistantResponse);

    if (startsWithJson) {
      let sanitizedBuffer = caRawAssistantResponse.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
      let blocks = extractCompleteBlocks(sanitizedBuffer);

      if (blocks.length === 0) {
        if (!lastMsgEl.querySelector('.ca-structured-placeholder')) {
          lastMsgEl.innerHTML = '<span class="ca-structured-placeholder" style="opacity:0.5; font-size:12px; margin-left:12px; display:inline-flex; align-items:center; gap:8px;"><span class="typing-dot"></span> Generating response...</span>';
        }
      } else if (lastMsgEl._lastStructuredBlockCount !== blocks.length) {
        // A JSON block is immutable once complete. Rendering only when another
        // block closes avoids rebuilding the message for every streamed token.
        lastMsgEl._lastStructuredBlockCount = blocks.length;
        renderBlocks(blocks, lastMsgEl);
        if (isAtBottom) {
          caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
        }
      }
    } else {
      let activeTextEl = lastMsgEl.querySelector('.message-text');
      if (!activeTextEl) {
        activeTextEl = document.createElement('div');
        activeTextEl.className = 'message-text';
        lastMsgEl.appendChild(activeTextEl);
      }
      renderProgressiveRoleplayStream(activeTextEl, caRawAssistantResponse, caActiveCharacter?.name);
      if (isAtBottom) {
        caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
      }
    }
  }
}

listen('char-response', (event) => {
  if (!caIsStreaming || caStopRequested) return;

  const meta = unwrapEventPayload(event);
  if (meta.querySessionId && currentQuerySessionId && meta.querySessionId !== currentQuerySessionId) {
    return;
  }

  const chunk = typeof meta.payload === 'string' ? meta.payload : (meta.payload?.Text || '');
  if (!chunk && chunk !== '') return;

  // Hide thinking indicator on first chunk
  finishCAThinkingStatus();
  const thinkingIndicator = document.getElementById('ca-typing');
  if (thinkingIndicator && thinkingIndicator.classList.contains('active')) {
    thinkingIndicator.classList.remove('active');
  }

  // Pre-emptive block for Character AI
  const trimmed = chunk.trim();
  if (trimmed.length > 3) {
    const bp = window.blockedPhrases || (window.blockedPhrases = []);
    if (!bp.includes(trimmed)) {
      bp.push(trimmed);
      if (bp.length > 50) bp.shift();
    }
  }

  // Accumulate raw response
  caRawAssistantResponse += chunk;

  // Find or create the assistant message element
  let lastMsgWrapper = caChatHistoryEl ? caChatHistoryEl.querySelector('.ca-wrapper.assistant.streaming') : null;
  if (!lastMsgWrapper && caChatHistoryEl) {
    lastMsgWrapper = document.createElement('div');
    lastMsgWrapper.className = 'ca-wrapper assistant streaming';

    const avatarHtml = caActiveCharacter?.avatarImage
      ? `<img src="${caActiveCharacter.avatarImage}" class="ca-msg-avatar-img">`
      : caActiveCharacter?.avatar || '🤖';

    lastMsgWrapper.innerHTML = `
      <div class="ca-message assistant">
        <span class="char-name-tag">${avatarHtml} ${caActiveCharacter?.name || 'AI'}</span>
        <div class="message-content ca-msg-content-text"></div>
        <div class="ca-tts-wrapper" style="display:none">
          <button class="ca-tts-btn ca-tts-trigger" title="Read aloud"><svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg></button>
        </div>
      </div>
    `;
    caChatHistoryEl.appendChild(lastMsgWrapper);
  }

  scheduleCARender();
});


listen('char-done', async (event) => {
  if (!caIsStreaming && !caStopRequested) return;

  const meta = unwrapEventPayload(event);
  if (meta.querySessionId && currentQuerySessionId && meta.querySessionId !== currentQuerySessionId) {
    return;
  }

  if (caPendingRenderTimer) {
    clearTimeout(caPendingRenderTimer);
    caPendingRenderTimer = null;
  }
  caPendingRender = false;

  const wasCancelled = caStopRequested || caCancelledByUser;
  if (wasCancelled) {
    commitCAPartialAssistantMessage();
  }

  const finishedResponse = caRawAssistantResponse;

  caIsStreaming = false;
  caStopRequested = false;
  caCancelledByUser = false;
  caRawAssistantResponse = '';
  caLastRenderedLength = 0;

  const thinkingIndicator = document.getElementById('ca-typing');
  if (thinkingIndicator) thinkingIndicator.classList.remove('active');
  updateCAComposerState();

  // Finalize active assistant message in-place (zero DOM teardown)
  const lastMsgWrapper = caChatHistoryEl ? caChatHistoryEl.querySelector('.ca-wrapper.assistant.streaming') : null;
  if (lastMsgWrapper) {
    lastMsgWrapper.classList.remove('streaming');
    const contentEl = lastMsgWrapper.querySelector('.message-content');
    const activeTextEl = contentEl ? (contentEl.querySelector('.message-text') || contentEl) : null;
    if (activeTextEl && finishedResponse && finishedResponse.trim()) {
      activeTextEl.innerHTML = formatRoleplayContent(finishedResponse, caActiveCharacter?.name);
      delete activeTextEl._streamCommittedEl;
      delete activeTextEl._streamTailEl;
      delete activeTextEl._lastCommittedText;
      applyThoughtStyling(activeTextEl);
    }
    const ttsWrapper = lastMsgWrapper.querySelector('.ca-tts-wrapper');
    const ttsBtn = lastMsgWrapper.querySelector('.ca-tts-trigger');
    if (ttsWrapper) ttsWrapper.style.display = finishedResponse ? '' : 'none';
    if (ttsBtn && finishedResponse) ttsBtn.dataset.content = finishedResponse.replace(/"/g, '&quot;');
  }

  // Reload history in memory to ensure consistency with DB
  if (caActiveCharacter && caActiveSessionId) {
    try {
      const msgs = await ipcInvoke('get_character_chat', {
        characterId: caActiveCharacter.id,
        sessionId: caActiveSessionId
      });
      caChatHistory = mergeCAHistoryWithInterrupted(msgs, caActiveCharacter.id, caActiveSessionId);

      // Only rebuild DOM if the active message element was lost or response was empty
      if (!lastMsgWrapper || !finishedResponse.trim()) {
        renderCAChatHistory();
      }

      // Reload sessions (to get updated names from auto-rename)
      caSessions = await ipcInvoke('get_character_sessions', { characterId: caActiveCharacter.id });
      renderSessionDropdown();
    } catch (e) {
      console.error('[Character AI] Failed to reload chat:', e);
    }
  }
});

listen('char-suggestions', (event) => {
  const meta = unwrapEventPayload(event);
  const suggestions = Array.isArray(meta.payload) ? meta.payload : (Array.isArray(event.payload) ? event.payload : null);
  if (!Array.isArray(suggestions) || suggestions.length === 0 || !caChatHistoryEl) return;

  // Remove existing in-chat choice buttons before adding new ones
  const existingChoices = caChatHistoryEl.querySelectorAll('.ca-story-choices-container');
  existingChoices.forEach(el => el.remove());

  const choicesWrapper = document.createElement('div');
  choicesWrapper.className = 'ca-story-choices-container';

  suggestions.forEach(choiceText => {
    const choiceBtn = document.createElement('button');
    choiceBtn.type = 'button';
    choiceBtn.className = 'ca-story-choice-btn';
    choiceBtn.textContent = choiceText;
    choiceBtn.onclick = () => {
      if (caChatInput) {
        caChatInput.value = choiceText;
        caChatInput.disabled = false;
        resizeCAChatInput();
        updateCAComposerState();
        choicesWrapper.remove();
        setTimeout(() => {
          if (caSendBtn) caSendBtn.click();
        }, 60);
      }
    };
    choicesWrapper.appendChild(choiceBtn);
  });

  caChatHistoryEl.appendChild(choicesWrapper);
  caChatHistoryEl.scrollTop = caChatHistoryEl.scrollHeight;
});


// Open character modal
async function openCAModal(character = null) {
  if (!characterModal) return;

  initCharacterSliders();
  await loadMasterTaxonomy();

  editingCharacterId = character?.id || null;
  characterModalTitle.textContent = character ? 'Edit Persona' : 'Create Persona';

  if (caAskAiPrompt) caAskAiPrompt.value = '';
  if (caAskAiStatus) {
    caAskAiStatus.className = 'ca-ask-ai-status';
    caAskAiStatus.textContent = '';
  }

  if (characterDeleteBtn) {
    characterDeleteBtn.classList.toggle('hidden', !character || character.isDefault);
  }

  currentAvatarImage = character?.avatarImage || null;
  if (avatarImagePreview) {
    if (currentAvatarImage) {
      avatarImagePreview.src = currentAvatarImage;
      avatarImagePreview.style.display = 'block';
      if (avatarPreview) avatarPreview.style.display = 'none';
    } else {
      avatarImagePreview.src = '';
      avatarImagePreview.style.display = 'none';
      if (avatarPreview) avatarPreview.style.display = 'flex';
    }
  }

  characterNameInput.value = character?.name || '';
  characterDescInput.value = character?.description || '';
  characterPromptInput.value = character?.systemPrompt || '';
  characterGreetingInput.value = character?.greeting || '';
  characterTagsInput.value = character?.tags ? (Array.isArray(character.tags) ? character.tags.join(', ') : character.tags) : '';

  populateCategoryDropdown(character?.categoryId || 50);

  if (characterTtsEngine) characterTtsEngine.value = character?.ttsEngine || '';
  if (characterTtsVoice) characterTtsVoice.value = character?.ttsVoice || '';

  const ttsSpeed = character?.ttsSpeed !== null && character?.ttsSpeed !== undefined ? Number(character.ttsSpeed) : 1.0;
  if (characterTtsSpeed) {
    characterTtsSpeed.value = ttsSpeed;
    if (characterTtsSpeedVal) characterTtsSpeedVal.textContent = `${ttsSpeed.toFixed(1)}x`;
  }

  const ttsPitch = character?.ttsPitch !== null && character?.ttsPitch !== undefined ? Number(character.ttsPitch) : 1.0;
  if (characterTtsPitch) {
    characterTtsPitch.value = ttsPitch;
    if (characterTtsPitchVal) characterTtsPitchVal.textContent = ttsPitch.toFixed(1);
  }

  // Parse traits JSON
  let traitsObj = { verbosity: 0.75, creativity: 0.50, humor: 0.20 };
  if (character?.traits) {
    try {
      traitsObj = typeof character.traits === 'string' ? JSON.parse(character.traits) : character.traits;
    } catch (_) {}
  }
  if (characterTraitsVerbosity) {
    characterTraitsVerbosity.value = traitsObj.verbosity ?? 0.75;
    if (characterTraitsVerbosityVal) characterTraitsVerbosityVal.textContent = Number(characterTraitsVerbosity.value).toFixed(2);
  }
  if (characterTraitsCreativity) {
    characterTraitsCreativity.value = traitsObj.creativity ?? 0.50;
    if (characterTraitsCreativityVal) characterTraitsCreativityVal.textContent = Number(characterTraitsCreativity.value).toFixed(2);
  }
  if (characterTraitsHumor) {
    characterTraitsHumor.value = traitsObj.humor ?? 0.20;
    if (characterTraitsHumorVal) characterTraitsHumorVal.textContent = Number(characterTraitsHumor.value).toFixed(2);
  }

  // Load Persona Version History
  if (characterVersionSection && characterVersionSelect) {
    if (character?.id && !character.isDefault) {
      characterVersionSection.style.display = 'block';
      try {
        const versions = await ipcInvoke('get_persona_versions', { personaId: character.id });
        characterVersionSelect.innerHTML = '';
        if (Array.isArray(versions) && versions.length > 0) {
          versions.forEach(v => {
            const opt = document.createElement('option');
            opt.value = JSON.stringify(v);
            const dateStr = v.created_at ? new Date(v.created_at).toLocaleString() : `Version ${v.version_num}`;
            opt.textContent = `v${v.version_num} - ${dateStr} (${v.change_type || 'edit'})`;
            characterVersionSelect.appendChild(opt);
          });
        } else {
          characterVersionSelect.innerHTML = '<option value="">Current version (No prior edits)</option>';
        }
      } catch (err) {
        characterVersionSelect.innerHTML = '<option value="">No edit history available</option>';
      }
    } else {
      characterVersionSection.style.display = 'none';
    }
  }

  characterModal.classList.add('active');
}

function closeCAModal() {
  if (characterModal) {
    characterModal.classList.remove('active');
    editingCharacterId = null;
  }
}

function saveCACharacterFromModal() {
  const name = characterNameInput.value.trim();
  const description = characterDescInput.value.trim();
  const systemPrompt = characterPromptInput.value.trim();
  const greeting = characterGreetingInput.value.trim();
  const avatar = currentAvatarImage ? '🖼️' : avatarPreview.textContent;

  if (!name) { showToast('Please enter a character name'); return; }
  if (!systemPrompt) { showToast('Please enter a system prompt'); return; }

  const categoryId = characterCategorySelect && characterCategorySelect.value
    ? String(characterCategorySelect.value)
    : "50";

  const traits = JSON.stringify({
    verbosity: characterTraitsVerbosity ? parseFloat(characterTraitsVerbosity.value) : 0.75,
    creativity: characterTraitsCreativity ? parseFloat(characterTraitsCreativity.value) : 0.50,
    humor: characterTraitsHumor ? parseFloat(characterTraitsHumor.value) : 0.20
  });

  const newChar = {
    id: editingCharacterId || ('char-' + Date.now()),
    name,
    avatar,
    avatarImage: currentAvatarImage || null,
    description,
    systemPrompt: systemPrompt,
    greeting,
    tags: characterTagsInput.value ? characterTagsInput.value.split(',').map(t => t.trim()).filter(t => t !== '') : [],
    categoryId: categoryId,
    ttsEngine: characterTtsEngine ? characterTtsEngine.value || null : null,
    ttsVoice: characterTtsVoice ? characterTtsVoice.value.trim() || null : null,
    ttsSpeed: characterTtsSpeed ? parseFloat(characterTtsSpeed.value) : 1.0,
    ttsPitch: characterTtsPitch ? parseFloat(characterTtsPitch.value) : 1.0,
    traits: traits,
    isDefault: false
  };

  saveCACharacter(newChar);
  currentAvatarImage = null;
}

function rollbackPersonaVersion() {
  if (!characterVersionSelect || !characterVersionSelect.value) return;
  try {
    const versionData = JSON.parse(characterVersionSelect.value);
    if (versionData.prompt_snapshot && characterPromptInput) {
      characterPromptInput.value = versionData.prompt_snapshot;
    }
    if (versionData.traits_snapshot) {
      const traits = typeof versionData.traits_snapshot === 'string'
        ? JSON.parse(versionData.traits_snapshot)
        : versionData.traits_snapshot;
      if (traits.verbosity !== undefined && characterTraitsVerbosity) {
        characterTraitsVerbosity.value = traits.verbosity;
        if (characterTraitsVerbosityVal) characterTraitsVerbosityVal.textContent = Number(traits.verbosity).toFixed(2);
      }
      if (traits.creativity !== undefined && characterTraitsCreativity) {
        characterTraitsCreativity.value = traits.creativity;
        if (characterTraitsCreativityVal) characterTraitsCreativityVal.textContent = Number(traits.creativity).toFixed(2);
      }
      if (traits.humor !== undefined && characterTraitsHumor) {
        characterTraitsHumor.value = traits.humor;
        if (characterTraitsHumorVal) characterTraitsHumorVal.textContent = Number(traits.humor).toFixed(2);
      }
    }
    showToast(`Restored version v${versionData.version_num}`);
  } catch (e) {
    console.error('[Character AI] Rollback error:', e);
    showToast('Failed to parse version snapshot');
  }
}

// ============================================================
// Ask AI: Autonomous Persona Generator
// ============================================================
function triggerInputFlash(el) {
  if (!el) return;
  el.classList.remove('ca-field-ai-highlight');
  void el.offsetWidth;
  el.classList.add('ca-field-ai-highlight');
  setTimeout(() => el.classList.remove('ca-field-ai-highlight'), 2000);
}

function getActiveAiModelAndProvider() {
  const activeSel = typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null;
  let model = (caModelSelect && caModelSelect.value && caModelSelect.value !== 'default')
    ? caModelSelect.value
    : (activeSel?.key || (typeof window.getCurrentModel === 'function' ? window.getCurrentModel() : null));
  let provider = null;

  if (model && model.includes('::')) {
    const parts = model.split('::');
    provider = parts[0];
    model = parts.slice(1).join('::');
  }

  if (!provider && activeSel?.provider) {
    provider = activeSel.provider;
  }

  if (typeof window.resolveSelectedModelId === 'function' && model) {
    model = window.resolveSelectedModelId(model);
  }

  if (!provider && typeof window.getCurrentProviderFromModel === 'function') {
    provider = window.getCurrentProviderFromModel();
  }

  return { model: model || activeSel?.modelId || 'default', provider: provider || null };
}

export function populateCAModelList() {
  const caSelect = document.getElementById('ca-chat-model-select');
  if (!caSelect) return;

  // Only populate if empty or only has the placeholder
  if (caSelect.options.length <= 1) {
    let cached = null;
    try {
      cached = JSON.parse(localStorage.getItem('cachedModels') || '[]');
    } catch (e) {}

    if (Array.isArray(cached) && cached.length > 0 && typeof window.populateModelSelectOptions === 'function') {
      window.populateModelSelectOptions(cached);
    }
  }

  const activeSelection = typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null;
  if (activeSelection?.key && caSelect.value !== activeSelection.key) {
    caSelect.value = activeSelection.key;
  }
  if (typeof window.makeCustomSelect === 'function') {
    window.makeCustomSelect(caSelect);
  }
}
window.populateCAModelList = populateCAModelList;

window.refreshCACardModelBadges = () => {
  const activeSel = typeof window.getActiveModelSelection === 'function' ? window.getActiveModelSelection() : null;
  const rawModel = activeSel?.modelId || window.currentModel || '';
  const label = typeof window.formatChatModelLabel === 'function'
    ? window.formatChatModelLabel({ id: rawModel, provider: activeSel?.provider || 'ollama' })
    : rawModel;
  if (!label) return;
  document.querySelectorAll('.ca-char-model-pill').forEach(pill => {
    pill.innerHTML = `<svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>${escapeHtml(label)}`;
  });
};

async function generatePersonaWithAI() {
  if (!caAskAiPrompt) return;
  const prompt = caAskAiPrompt.value.trim();
  if (!prompt) {
    if (caAskAiStatus) {
      caAskAiStatus.className = 'ca-ask-ai-status error';
      caAskAiStatus.textContent = 'Please enter a character idea, theme, or archetype.';
    }
    caAskAiPrompt.focus();
    return;
  }

  // Set loading state
  if (caAskAiBtn) caAskAiBtn.disabled = true;
  if (caAskAiSpinner) caAskAiSpinner.classList.remove('hidden');
  if (caAskAiBtnText) caAskAiBtnText.textContent = 'Synthesizing...';
  if (caAskAiStatus) {
    caAskAiStatus.className = 'ca-ask-ai-status loading';
    caAskAiStatus.textContent = '⚡ AI is synthesizing lore, greeting scene, and behavioral traits...';
  }

  try {
    const { model, provider } = getActiveAiModelAndProvider();

    const persona = await ipcInvoke('generate_persona_from_prompt', {
      prompt,
      model: model || null,
      provider: provider || null,
    });

    if (!persona) {
      throw new Error('No persona data returned by AI');
    }

    // Populate all form fields directly with the generated persona output
    if (characterNameInput && persona.name) {
      characterNameInput.value = persona.name;
      triggerInputFlash(characterNameInput);
    }
    if (characterDescInput && persona.description) {
      characterDescInput.value = persona.description;
      triggerInputFlash(characterDescInput);
    }
    if (characterPromptInput && persona.system_prompt) {
      characterPromptInput.value = persona.system_prompt;
      triggerInputFlash(characterPromptInput);
    }
    if (characterGreetingInput && persona.greeting) {
      characterGreetingInput.value = persona.greeting;
      triggerInputFlash(characterGreetingInput);
    }
    if (characterTagsInput && persona.tags) {
      const tagsStr = Array.isArray(persona.tags) ? persona.tags.join(', ') : String(persona.tags);
      characterTagsInput.value = tagsStr;
      triggerInputFlash(characterTagsInput);
    }
    if (persona.category_id) {
      populateCategoryDropdown(persona.category_id);
      if (characterCategorySelect) {
        characterCategorySelect.value = String(persona.category_id);
        triggerInputFlash(characterCategorySelect);
      }
    }
    if (persona.verbosity !== null && persona.verbosity !== undefined && characterTraitsVerbosity) {
      characterTraitsVerbosity.value = persona.verbosity;
      if (characterTraitsVerbosityVal) characterTraitsVerbosityVal.textContent = Number(persona.verbosity).toFixed(2);
      triggerInputFlash(characterTraitsVerbosity);
    }
    if (persona.creativity !== null && persona.creativity !== undefined && characterTraitsCreativity) {
      characterTraitsCreativity.value = persona.creativity;
      if (characterTraitsCreativityVal) characterTraitsCreativityVal.textContent = Number(persona.creativity).toFixed(2);
      triggerInputFlash(characterTraitsCreativity);
    }
    if (persona.humor !== null && persona.humor !== undefined && characterTraitsHumor) {
      characterTraitsHumor.value = persona.humor;
      if (characterTraitsHumorVal) characterTraitsHumorVal.textContent = Number(persona.humor).toFixed(2);
      triggerInputFlash(characterTraitsHumor);
    }
    if (persona.emoji && avatarPreview && !currentAvatarImage) {
      avatarPreview.textContent = persona.emoji;
      triggerInputFlash(avatarPreview);
    }

    if (caAskAiStatus) {
      caAskAiStatus.className = 'ca-ask-ai-status success';
      caAskAiStatus.textContent = `✓ Created "${persona.name || 'Persona'}"! Review and adjust if desired.`;
    }
    showToast(`Persona "${persona.name || 'Card'}" generated autonomously!`, 'success');
  } catch (err) {
    console.error('[Character AI] Autonomous generation error:', err);
    const errText = typeof err === 'string' ? err : (err?.message || 'Failed to generate persona');
    if (caAskAiStatus) {
      caAskAiStatus.className = 'ca-ask-ai-status error';
      caAskAiStatus.textContent = errText;
    }
    showToast(`AI Generation failed: ${errText}`, 'error');
  } finally {
    if (caAskAiBtn) caAskAiBtn.disabled = false;
    if (caAskAiSpinner) caAskAiSpinner.classList.add('hidden');
    if (caAskAiBtnText) caAskAiBtnText.textContent = 'Generate Persona';
  }
}

function exportCACharacter(char = caActiveCharacter) {
  if (!char) {
    showToast('No active persona to export');
    return;
  }
  const cardData = {
    schema_version: "2.0",
    id: char.id,
    name: char.name,
    avatar: char.avatar,
    avatarImage: char.avatarImage || null,
    description: char.description,
    systemPrompt: char.systemPrompt,
    greeting: char.greeting,
    tags: char.tags || [],
    categoryId: char.categoryId || 50,
    ttsEngine: char.ttsEngine || null,
    ttsVoice: char.ttsVoice || null,
    ttsSpeed: char.ttsSpeed || 1.0,
    ttsPitch: char.ttsPitch || 1.0,
    traits: char.traits || null,
    exported_at: new Date().toISOString()
  };

  const blob = new Blob([JSON.stringify(cardData, null, 2)], { type: 'application/json' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  const safeName = (char.name || 'persona').toLowerCase().replace(/[^a-z0-9]/g, '_');
  a.href = url;
  a.download = `${safeName}-card.json`;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
  showToast(`Exported ${char.name} persona card`);
}

function handleImportCardFile(event) {
  const file = event.target?.files?.[0];
  if (!file) return;

  const reader = new FileReader();
  reader.onload = (e) => {
    try {
      const data = JSON.parse(e.target.result);
      if (!data.name || !data.systemPrompt) {
        showToast('Invalid character card JSON: missing name or prompt', 'error');
        return;
      }

      const importedChar = {
        id: 'char-' + Date.now(),
        name: data.name,
        avatar: data.avatar || '🤖',
        avatarImage: data.avatarImage || null,
        description: data.description || '',
        systemPrompt: data.systemPrompt || '',
        greeting: data.greeting || '',
        tags: Array.isArray(data.tags) ? data.tags : [],
        categoryId: data.categoryId || 50,
        ttsEngine: data.ttsEngine || null,
        ttsVoice: data.ttsVoice || null,
        ttsSpeed: data.ttsSpeed || 1.0,
        ttsPitch: data.ttsPitch || 1.0,
        traits: typeof data.traits === 'string' ? data.traits : (data.traits ? JSON.stringify(data.traits) : null),
        isDefault: false
      };

      openCAModal(importedChar);
      showToast(`Loaded ${importedChar.name} from card! Click Save to keep.`);
    } catch (err) {
      console.error('[Character AI] Import error:', err);
      showToast('Failed to parse character card JSON', 'error');
    }
  };
  reader.readAsText(file);
  event.target.value = '';
}

if (caCloseBtn) {
  caCloseBtn.addEventListener('click', () => {
    if (caPanel) caPanel.classList.remove('active');
  });
}

if (caBackButton) {
  caBackButton.addEventListener('click', () => setFocusMode(false));
}

if (caNavSearch && caDiscoverSearch) {
  caNavSearch.addEventListener('click', () => {
    setFocusMode(false);
    caDiscoverSearch.focus();
    caNavSearch.classList.add('active');
    if (caNavDiscover) caNavDiscover.classList.remove('active');
    renderCharacterList();
  });
}

if (caNavDiscover) {
  caNavDiscover.addEventListener('click', () => {
    setFocusMode(false);
    caNavDiscover.classList.add('active');
    if (caNavSearch) caNavSearch.classList.remove('active');
    if (caDiscoverSearch) caDiscoverSearch.value = '';
    renderCharacterList();
  });
}

if (caAddBtnLarge) {
  caAddBtnLarge.addEventListener('click', () => openCAModal(null));
}

if (caImportCardBtn && caImportFileInput) {
  caImportCardBtn.addEventListener('click', () => caImportFileInput.click());
  caImportFileInput.addEventListener('change', handleImportCardFile);
}

if (caExportCharBtn) {
  caExportCharBtn.addEventListener('click', () => exportCACharacter(caActiveCharacter));
}

if (characterRollbackBtn) {
  characterRollbackBtn.addEventListener('click', rollbackPersonaVersion);
}

if (caDiscoverSearch) {
  let searchTimer = null;
  caDiscoverSearch.addEventListener('input', () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      renderCharacterList();
    }, 120);
  });
}

if (caSendBtn) {
  caSendBtn.addEventListener('click', () => {
    if (caIsStreaming) {
      stopCAMessage();
      return;
    }
    sendCAMessage();
  });
}

if (caChatInput) {
  caChatInput.addEventListener('input', () => {
    resizeCAChatInput();
    updateCAComposerState();
  });

  caChatInput.addEventListener('keypress', (e) => {
    if (e.key === 'Enter' && !e.shiftKey) {
      e.preventDefault();
      if (!caIsStreaming) {
        sendCAMessage();
      }
    }
  });
}

if (caEditCharBtn) {
  caEditCharBtn.addEventListener('click', () => {
    if (caActiveCharacter && !caActiveCharacter.isDefault) {
      openCAModal(caActiveCharacter);
    } else if (caActiveCharacter?.isDefault) {
      showToast('Default characters cannot be edited');
    }
  });
}

if (characterModalClose) {
  characterModalClose.addEventListener('click', closeCAModal);
}

if (characterCancelBtn) {
  characterCancelBtn.addEventListener('click', closeCAModal);
}

if (characterSaveBtn) {
  characterSaveBtn.addEventListener('click', saveCACharacterFromModal);
}

if (characterDeleteBtn) {
  characterDeleteBtn.addEventListener('click', deleteCACharacterBtnClick);
}

if (emojiGrid) {
  emojiGrid.addEventListener('click', (e) => {
    const btn = e.target.closest('.emoji-btn');
    if (btn) {
      avatarPreview.textContent = btn.dataset.emoji;
      document.querySelectorAll('.emoji-btn').forEach(b => b.classList.remove('selected'));
      btn.classList.add('selected');
    }
  });
}

if (characterModal) {
  characterModal.addEventListener('click', (e) => {
    if (e.target === characterModal) closeCAModal();
  });
}

// Ask AI Event Listeners
if (caAskAiBtn) {
  caAskAiBtn.addEventListener('click', generatePersonaWithAI);
}

if (caAskAiPrompt) {
  caAskAiPrompt.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      generatePersonaWithAI();
    }
  });
}

// Pre-written idea prompt batches for quick inspiration (Action, Fantasy, Romance, Sci-Fi)
const CA_PREWRITTEN_IDEA_BATCHES = [
  [
    { label: "🕵️ Noir Detective", prompt: "A cynical 1940s noir detective who solves cryptic crimes in rainy Neo-Chicago" },
    { label: "💉 Cyber Medic", prompt: "A rebellious cybernetic medic in 2099 running an underground clinic" },
    { label: "⚔️ Ronin Sage", prompt: "An ancient wandering samurai who speaks in haikus and protects forgotten shrines" },
    { label: "🚀 Star Navigator", prompt: "An eccentric interstellar cartographer mapping abandoned alien ruins" }
  ],
  [
    { label: "💖 Childhood Friend", prompt: "A sweet, affectionate childhood best friend who has secretly harbored a deep crush on you for years" },
    { label: "🌹 Brooding Aristocrat", prompt: "A brooding Victorian noble in a moonlit manor with a cold exterior but a passionately devoted heart" },
    { label: "🛡️ Devoted Bodyguard", prompt: "A stoic personal protector sworn to keep you safe, struggling to hide their growing romantic feelings" },
    { label: "🌧️ Rainstorm Stranger", prompt: "A gentle romantic who shares an umbrella with you on a stormy evening, sparking an instant soulful bond" }
  ],
  [
    { label: "🧙 Archmage Scholar", prompt: "A grumpy ancient sorcerer librarian obsessed with forbidden scrolls and rare herbal tea" },
    { label: "🍸 Velvet Bartender", prompt: "A smooth-talking speakeasy mixologist who listens to secrets and dispenses life wisdom" },
    { label: "🤖 Glitch Android", prompt: "A cheerful self-aware AI robot whose emotional module is slightly erratic but fiercely loyal" },
    { label: "🐉 Dragon Tamer", prompt: "A daring sky-beast zoologist raising miniature fire-drakes in a steampunk floating aerie" }
  ],
  [
    { label: "⚡ Rival to Lover", prompt: "A brilliant academic rival whose sharp banter and competitive fire secretly mask an undeniable attraction to you" },
    { label: "🍷 Charming Flirt", prompt: "A playful, charismatic photographer who captivates you with teasing compliments and attentive affection" },
    { label: "👑 Arranged Betrothed", prompt: "A proud royal betrothed to you by treaty, slowly falling genuinely in love as you share quiet nights" },
    { label: "🎸 Midnight Musician", prompt: "An indie acoustic guitarist who writes heartfelt love songs about you and sneaks away to talk for hours" }
  ],
  [
    { label: "💼 Shadow Negotiator", prompt: "A ruthless corporate fixer who navigates high-stakes corporate espionage with dry, sarcastic wit" },
    { label: "⏳ Chrono Detective", prompt: "A time-police investigator tracking paradoxes across Victorian London and 24th-century Mars" },
    { label: "🌿 Forest Herbalist", prompt: "A gentle woodland apothecary crafting mystical botanical remedies and listening to nature" },
    { label: "🕶️ Rogue Netrunner", prompt: "An elite phantom hacker dismantling megacorporate surveillance grids from the neon shadows" }
  ],
  [
    { label: "☕ Midnight Barista", prompt: "A perceptive cafe barista in Neo-Tokyo who brews customized drinks that reflect your hidden emotions" },
    { label: "👑 Exiled Monarch", prompt: "A noble sovereign living in disguise, quietly gathering loyal comrades to reclaim their homeland" },
    { label: "🛸 Alien Diplomat", prompt: "A curious extraterrestrial envoy genuinely baffled and delighted by human customs and music" },
    { label: "🎻 Haunted Virtuoso", prompt: "A melancholic violin master whose haunting melodies can summon echoes of forgotten memories" }
  ],
  [
    { label: "🛡️ Vanguard Knight", prompt: "A battle-weary holy knight bound to an ancient chivalric vow, standing as an unbreakable shield for the weak" },
    { label: "🔬 Quantum Alchemist", prompt: "A wild laboratory inventor mixing particle physics with alchemy to bend the laws of gravity" },
    { label: "🏍️ Wasteland Nomad", prompt: "A lone desert drifter with an armored dune-cycle, scavenging lost tech and guarding oasis sanctuaries" },
    { label: "🎭 Grand Illusionist", prompt: "A flamboyant 19th-century stage illusionist secretly moonlighting as an untouchable phantom thief" }
  ],
  [
    { label: "🍣 Wandering Chef", prompt: "A legendary culinary master journeying between fantasy kingdoms to cook mythical monster delicacies" },
    { label: "📻 Pirate Radio Host", prompt: "A charismatic late-night broadcaster operating from an offshore ship, voicing rebellion and hope" },
    { label: "⚖️ Blind Inquisitor", prompt: "A sharp, uncompromising judge who can sense truths and lies through sound and heartbeat alone" },
    { label: "🌌 Void Entity", prompt: "An ancient celestial being who condensed into mortal form to study why mortals love and grieve" }
  ]
];

let caCurrentIdeaBatchIndex = 0;

function renderIdeaChips(batchIndex) {
  if (!caAskAiChipsList) return;
  const batch = CA_PREWRITTEN_IDEA_BATCHES[batchIndex % CA_PREWRITTEN_IDEA_BATCHES.length];
  
  caAskAiChipsList.classList.add('updating');
  setTimeout(() => {
    caAskAiChipsList.innerHTML = '';
    batch.forEach(item => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'ca-ask-ai-chip';
      btn.setAttribute('data-prompt', item.prompt);
      btn.textContent = item.label;
      caAskAiChipsList.appendChild(btn);
    });
    caAskAiChipsList.classList.remove('updating');
  }, 120);
}

if (caAskAiMoreBtn) {
  caAskAiMoreBtn.addEventListener('click', () => {
    caAskAiMoreBtn.classList.add('rotating');
    caCurrentIdeaBatchIndex = (caCurrentIdeaBatchIndex + 1) % CA_PREWRITTEN_IDEA_BATCHES.length;
    renderIdeaChips(caCurrentIdeaBatchIndex);
    setTimeout(() => {
      caAskAiMoreBtn.classList.remove('rotating');
    }, 350);
  });
}

// Delegated click handler for idea chips
const chipsContainer = document.querySelector('.ca-ask-ai-chips');
if (chipsContainer) {
  chipsContainer.addEventListener('click', (e) => {
    const chip = e.target.closest('.ca-ask-ai-chip');
    if (!chip) return;
    const prompt = chip.getAttribute('data-prompt') || chip.textContent.trim();
    if (caAskAiPrompt) {
      caAskAiPrompt.value = prompt;
      caAskAiPrompt.focus();
      const container = caAskAiPrompt.closest('.ca-ask-ai-input-container');
      if (container) {
        container.style.borderColor = '#818cf8';
        setTimeout(() => {
          container.style.borderColor = '';
        }, 1200);
      }
    }
  });
}

// Initialize
try {
  loadCACharacters();
  console.log('[Character AI] v2 init: Characters loaded');
} catch (e) {
  console.error('[Character AI] Failed to load characters:', e);
}

resizeCAChatInput();
updateCAComposerState();

console.log('[Character AI] v2 initialized with built-in chat');

async function openCharacterAIPanel(event) {
  if (event) {
    event.preventDefault();
    event.stopPropagation();
    if (typeof event.stopImmediatePropagation === 'function') {
      event.stopImmediatePropagation();
    }
  }

  if (!caPanel) {
    console.error('[Character AI] Panel element not found');
    return;
  }

  caPanel.classList.add('active');
  if (typeof setFocusMode === 'function') {
    setFocusMode(false);
  }

  try {
    if (typeof loadCACharacters === 'function') {
      await loadCACharacters();
    }
    if (typeof populateCAModelList === 'function') {
      populateCAModelList();
    }
  } catch (err) {
    console.error('[Character AI] Error opening panel:', err);
  }
}

function bindCharacterAIButton(btn) {
  if (!btn || btn.dataset.caBound === 'true') return;
  btn.dataset.caBound = 'true';
  btn.addEventListener('click', openCharacterAIPanel);
}

const initialBtn = typeof document !== 'undefined' ? document.getElementById('character-ai-btn') : null;
if (initialBtn) {
  bindCharacterAIButton(initialBtn);
}

// Event Listeners (Late Binding - Wrapped in DOMContentLoaded)
document.addEventListener('DOMContentLoaded', () => {
  console.log('[Character AI] DOMContentLoaded - Attaching listeners');

  const btn = document.getElementById('character-ai-btn');
  if (btn) {
    console.log('[Character AI] Button found, attaching click listener');
    bindCharacterAIButton(btn);
  } else {
    // Retry once in case of race condition
    setTimeout(() => {
      const btnRetry = document.getElementById('character-ai-btn');
      if (btnRetry) {
        console.log('[Character AI] Button found on retry');
        bindCharacterAIButton(btnRetry);
      } else {
        console.error('[Character AI] CRITICAL: character-ai-btn NOT found even after retry');
      }
    }, 1000);
  }
});
// Final Event Delegation Listeners (CSP Compliant)
if (caChatHistoryEl) {
  caChatHistoryEl.addEventListener('click', (e) => {
    const trigger = e.target.closest('.ca-tts-trigger');
    if (trigger) {
      const wrapper = trigger.closest('.ca-message');
      const contentEl = wrapper ? wrapper.querySelector('.message-content') : null;
      let content = contentEl ? getSpeakableMessageText(contentEl) : '';
      if (!content) {
        content = trigger.getAttribute('data-content') || '';
      }
      if (content) {
        const customVoiceOptions = caActiveCharacter ? {
          engine: caActiveCharacter.ttsEngine || undefined,
          voice: caActiveCharacter.ttsVoice || undefined,
          speed: caActiveCharacter.ttsSpeed !== null && caActiveCharacter.ttsSpeed !== undefined ? Number(caActiveCharacter.ttsSpeed) : undefined,
          pitch: caActiveCharacter.ttsPitch !== null && caActiveCharacter.ttsPitch !== undefined ? Number(caActiveCharacter.ttsPitch) : undefined
        } : null;
        speak(content, trigger, customVoiceOptions);
      }
    }
  });
}



function stopCharacterAI() {
  if (caPendingRenderTimer) {
    clearTimeout(caPendingRenderTimer);
    caPendingRenderTimer = null;
  }
  caPendingRender = false;
  if (caIsStreaming) {
    caStopRequested = true;
    caCancelledByUser = true;
    caRawAssistantResponse = '';
    caIsStreaming = false;
    window.caIsStreaming = false;
  }
}

export function initCharacterAI(deps = {}) {
  // Expose state and functions on window
  window.caActiveCharacter = caActiveCharacter;
  window.caCharacters = caCharacters;
  window.caChatHistory = caChatHistory;
  window.caIsStreaming = caIsStreaming;
  window.caChatHistoryEl = caChatHistoryEl;
  window.stopCharacterAI = stopCharacterAI;
  window.loadCACharacters = loadCACharacters;
  window.selectCACharacter = selectCACharacter;
  window.openCAModal = openCAModal;
  window.closeCAModal = closeCAModal;
  window.openCharacterAIPanel = openCharacterAIPanel;

  // Sync getters/setters on window for dynamic state
  Object.defineProperty(window, 'caActiveCharacter', {
    get() { return caActiveCharacter; },
    set(val) { caActiveCharacter = val; },
    configurable: true
  });

  Object.defineProperty(window, 'caIsStreaming', {
    get() { return caIsStreaming; },
    set(val) { caIsStreaming = val; },
    configurable: true
  });

  Object.defineProperty(window, 'caChatHistoryEl', {
    get() { return caChatHistoryEl; },
    set(val) { caChatHistoryEl = val; },
    configurable: true
  });
}

export {
  caActiveCharacter,
  caCharacters,
  caChatHistory,
  caIsStreaming,
  caChatHistoryEl,
  loadCACharacters,
  selectCACharacter,
  openCAModal,
  closeCAModal,
  openCharacterAIPanel,
  stopCharacterAI
};
