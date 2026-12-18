 /**
 * Chat Message Feed & Stream Handler Module
 * 
 * Manages message bubble rendering, file attachment cards, inline galleries,
 * user & assistant action toolbars (speak, copy, retry, undo, continue, export),
 * live streaming text segments, thinking process accordions, and smart auto-scrolling.
 */

import {
  escapeHtml,
  renderMarkdown,
  applyThoughtStyling,
  buildThinkingSummaryHtml,
  updateThinkingSummaryText,
  formatThinkingBody,
  parseStreamThoughts,
  renderThinkingAndResponse
} from './markdown_renderer.js';

import {
  renderToolsGroupBlock,
  mapBlocksToIndustrialSections,
  ICONS,
  FILE_ICONS
} from './tools_ui.js';

import {
  bindMessageTtsButton,
  speak,
  getSpeakableMessageText,
  stopActiveTtsPlayback
} from './audio_tts.js';

import { currentSessionId } from './chat_sessions.js';
import { AppState, UI_STATE } from './state.js';
import { renderBlocks } from '../renderer.js';

// State variables
export let currentAssistantMessage = null;
export let rawAssistantResponse = '';
export let lastRenderedLength = 0;
export let autoScrollEnabled = true;
export let userScrollCooldownUntil = 0;
export let isProgrammaticScroll = false;
export let lastProgrammaticScrollTop = 0;
let pendingScrollRaf = null;

export function setCurrentAssistantMessage(val) {
  currentAssistantMessage = val;
  if (typeof window !== 'undefined') window.currentAssistantMessage = val;
}

export function getCurrentAssistantMessage() {
  return currentAssistantMessage || (typeof window !== 'undefined' ? window.currentAssistantMessage : null);
}

export function setRawAssistantResponse(val) {
  rawAssistantResponse = val;
  if (typeof window !== 'undefined') window.rawAssistantResponse = val;
}

export function setLastRenderedLength(val) {
  lastRenderedLength = val;
  if (typeof window !== 'undefined') window.lastRenderedLength = val;
}

export function setAutoScrollEnabled(val) {
  autoScrollEnabled = Boolean(val);
  if (typeof window !== 'undefined') window.autoScrollEnabled = autoScrollEnabled;
}

export function setIsProgrammaticScroll(val) {
  isProgrammaticScroll = Boolean(val);
  if (typeof window !== 'undefined') window.isProgrammaticScroll = isProgrammaticScroll;
}

export function setLastProgrammaticScrollTop(val) {
  lastProgrammaticScrollTop = Number(val);
  if (typeof window !== 'undefined') window.lastProgrammaticScrollTop = lastProgrammaticScrollTop;
}

export function setUserScrollCooldown(durationMs) {
  userScrollCooldownUntil = Date.now() + durationMs;
  if (typeof window !== 'undefined') window.userScrollCooldownUntil = userScrollCooldownUntil;
}

export function clearUserScrollCooldown() {
  userScrollCooldownUntil = 0;
  if (typeof window !== 'undefined') window.userScrollCooldownUntil = 0;
}

// Global synchronization
if (typeof window !== 'undefined') {
  Object.defineProperty(window, 'currentAssistantMessage', {
    get: () => currentAssistantMessage,
    set: (val) => { currentAssistantMessage = val; },
    configurable: true
  });
  Object.defineProperty(window, 'rawAssistantResponse', {
    get: () => rawAssistantResponse,
    set: (val) => { rawAssistantResponse = val; },
    configurable: true
  });
  Object.defineProperty(window, 'lastRenderedLength', {
    get: () => lastRenderedLength,
    set: (val) => { lastRenderedLength = val; },
    configurable: true
  });
  Object.defineProperty(window, 'autoScrollEnabled', {
    get: () => autoScrollEnabled,
    set: (val) => { autoScrollEnabled = val; },
    configurable: true
  });
  Object.defineProperty(window, 'isProgrammaticScroll', {
    get: () => isProgrammaticScroll,
    set: (val) => { isProgrammaticScroll = Boolean(val); },
    configurable: true
  });
  Object.defineProperty(window, 'lastProgrammaticScrollTop', {
    get: () => lastProgrammaticScrollTop,
    set: (val) => { lastProgrammaticScrollTop = Number(val); },
    configurable: true
  });
  Object.defineProperty(window, 'userScrollCooldownUntil', {
    get: () => userScrollCooldownUntil,
    set: (val) => { userScrollCooldownUntil = Number(val); },
    configurable: true
  });
}

// IPC helper wrappers
async function invokeIPC(cmd, args = {}) {
  if (typeof window !== 'undefined' && typeof window.ipcInvoke === 'function') {
    return await window.ipcInvoke(cmd, args);
  }
  if (typeof window !== 'undefined' && window.__TAURI__?.core?.invoke) {
    return await window.__TAURI__.core.invoke(cmd, args);
  }
  return null;
}

export function updateScrollBottomButtonVisibility(show) {
  if (typeof document === 'undefined') return;
  const btn = document.getElementById("scroll-bottom-btn");
  if (!btn) return;
  const isHidden = btn.classList.contains("hidden");
  if (show && isHidden) {
    btn.classList.remove("hidden");
  } else if (!show && !isHidden) {
    btn.classList.add("hidden");
  }
}

function setProgrammaticScroll(val) {
  isProgrammaticScroll = Boolean(val);
  if (typeof window !== 'undefined') {
    window.isProgrammaticScroll = isProgrammaticScroll;
  }
}

export function scrollToBottom(forceSmooth = false) {
  if (typeof document === 'undefined') return;
  const chatHistory = document.getElementById("chat-history");
  if (!chatHistory || !autoScrollEnabled) return;
  if (Date.now() < userScrollCooldownUntil) return;

  if (forceSmooth) {
    if (pendingScrollRaf) {
      cancelAnimationFrame(pendingScrollRaf);
      pendingScrollRaf = null;
    }
    setProgrammaticScroll(true);
    const maxScrollTop = Math.max(0, chatHistory.scrollHeight - chatHistory.clientHeight);
    lastProgrammaticScrollTop = maxScrollTop;
    chatHistory.scrollTo({ top: maxScrollTop, behavior: 'smooth' });
    requestAnimationFrame(() => {
      setProgrammaticScroll(false);
    });
    updateScrollBottomButtonVisibility(false);
    return;
  }

  if (pendingScrollRaf) return;
  pendingScrollRaf = requestAnimationFrame(() => {
    pendingScrollRaf = null;
    if (!chatHistory || !autoScrollEnabled || Date.now() < userScrollCooldownUntil) return;

    const maxScrollTop = Math.max(0, chatHistory.scrollHeight - chatHistory.clientHeight);
    lastProgrammaticScrollTop = maxScrollTop;
    setProgrammaticScroll(true);
    if (Math.abs(chatHistory.scrollTop - maxScrollTop) > 1) {
      chatHistory.scrollTop = maxScrollTop;
    }
    requestAnimationFrame(() => {
      setProgrammaticScroll(false);
    });
    updateScrollBottomButtonVisibility(false);
  });
}

export function formatFileSize(bytes) {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + ' KB';
  return (bytes / (1024 * 1024)).toFixed(1) + ' MB';
}

export function getFileIcon(ext) {
  return FILE_ICONS[ext] || FILE_ICONS.default;
}

export function createImageGallery(images) {
  const container = document.createElement("div");
  container.className = "gallery-container";

  images.forEach(img => {
    const card = document.createElement("div");
    card.className = "gallery-card";

    const imgEl = document.createElement("img");
    imgEl.src = img.url;
    imgEl.alt = img.alt || "Image";
    imgEl.className = "clickable-asset";
    imgEl.dataset.url = img.url;

    card.appendChild(imgEl);
    container.appendChild(card);
  });

  return container;
}

export function appendMessage(role, content, options = {}) {
  if (typeof document === 'undefined') return null;
  const chatHistory = document.getElementById("chat-history");
  const welcomeScreen = document.getElementById("welcome-screen");

  if (role === "user" && content && (content.includes("### [Audio Transcript]") || content.includes("### [Video Timeline & Analysis Guidance]") || content.includes("### [Video Timeline & Understanding]"))) {
    let displayContent = content;
    let extractedCards = [];

    const audioRegex = /### \[Audio Transcript\]\n\n([\s\S]*?)(?=\n\n###|$)/g;
    let match;
    while ((match = audioRegex.exec(content)) !== null) {
      let transcript = match[1].trim();
      if (transcript === "*No speech detected or transcribed.*") {
        transcript = "No speech detected or transcribed.";
      }
      extractedCards.push({
        name: "Audio Transcript",
        type: "m4a",
        content: transcript,
        size: ""
      });
    }
    displayContent = displayContent.replace(audioRegex, '').trim();

    const videoRegex = /### \[Video Timeline & (Analysis Guidance|Understanding)\]\n\n([\s\S]*?)(?=\n\n###|$)/g;
    while ((match = videoRegex.exec(content)) !== null) {
      const timeline = match[2] ? match[2].trim() : match[1].trim();
      extractedCards.push({
        name: "Video Timeline",
        type: "mp4",
        content: timeline,
        size: ""
      });
    }
    displayContent = displayContent.replace(videoRegex, '').trim();

    return appendMessageWithAttachments(role, displayContent, [], extractedCards);
  }

  if (welcomeScreen) welcomeScreen.style.display = "none";
  if (chatHistory) {
    chatHistory.style.display = "flex";
    chatHistory.classList.add("active");
  }

  const msgWrapper = document.createElement("div");
  msgWrapper.classList.add("message-wrapper", role);

  const msgDiv = document.createElement("div");
  msgDiv.classList.add("message", role);

  let displayContent = content;
  const contextRegex = /^\[System Context:[\s\S]*?\]\n\n/;
  if (contextRegex.test(content)) {
    displayContent = content.replace(contextRegex, '');
  } else if (content.startsWith("[System Context:")) {
    const endPos = content.indexOf("]\n\n");
    if (endPos !== -1) {
      displayContent = content.substring(endPos + 3);
    }
  }

  if (role === "user" && displayContent.trim() === "" && content.includes("[System Context:")) {
    return document.createElement("div");
  }

  if (role === "assistant") {
    setCurrentAssistantMessage(msgDiv);
    msgDiv.classList.add("message-content");

    let isStructuredJSON = false;
    let structuredBlocks = null;

    if (displayContent.trim().startsWith('{"blocks":') && displayContent.trim().endsWith('}')) {
      try {
        const parsed = JSON.parse(displayContent.trim());
        if (parsed && parsed.blocks && Array.isArray(parsed.blocks)) {
          isStructuredJSON = true;
          structuredBlocks = parsed.blocks;
        }
      } catch (e) {}
    }

    const statusArea = document.createElement("div");
    statusArea.classList.add("status-area");

    const shouldCreateTextContainer = isStructuredJSON || displayContent.trim().length > 0;
    const textContainer = shouldCreateTextContainer ? document.createElement("div") : null;
    if (textContainer) {
      textContainer.classList.add("message-text");
      msgDiv.appendChild(textContainer);
    }
    msgDiv.appendChild(statusArea);

    if (isStructuredJSON) {
      try {
        renderBlocks(structuredBlocks, textContainer);
        if (!options.skipScroll) scrollToBottom();
      } catch (err) {
        textContainer.textContent = "[Error rendering structured history blocks: " + err + "]";
      }
    } else if (textContainer) {
      textContainer.innerHTML = renderThinkingAndResponse(displayContent);
    }
  } else {
    msgDiv.textContent = displayContent.trim();
  }
  msgWrapper.appendChild(msgDiv);

  if (role === "user") {
    renderUserMessageActions(options.messageId || null, displayContent, msgDiv);
  }

  const targetContainer = options.targetContainer || chatHistory;
  if (targetContainer) targetContainer.appendChild(msgWrapper);
  if (!options.skipScroll) {
    scrollToBottom();
  }
  return msgDiv;
}

export function appendMessageWithAttachments(role, textContent, imageDataUrls = [], fileCards = [], options = {}) {
  if (typeof document === 'undefined') return null;
  const chatHistory = document.getElementById("chat-history");
  const welcomeScreen = document.getElementById("welcome-screen");

  if (welcomeScreen) welcomeScreen.style.display = "none";
  if (chatHistory) {
    chatHistory.style.display = "flex";
    chatHistory.classList.add("active");
  }

  const msgWrapper = document.createElement("div");
  msgWrapper.classList.add("message-wrapper", role);

  const msgDiv = document.createElement("div");
  msgDiv.classList.add("message", role);

  if (fileCards && fileCards.length > 0) {
    const cardsContainer = document.createElement("div");
    cardsContainer.className = "message-file-cards";

    fileCards.forEach(cardData => {
      const card = document.createElement("div");
      card.className = "file-card";

      const iconDiv = document.createElement("div");
      iconDiv.className = "file-card-icon";
      iconDiv.innerHTML = getFileIcon(cardData.type);

      const infoDiv = document.createElement("div");
      infoDiv.className = "file-card-info";

      const nameDiv = document.createElement("div");
      nameDiv.className = "file-card-name";
      nameDiv.textContent = cardData.name;
      nameDiv.title = cardData.name;

      const metaDiv = document.createElement("div");
      metaDiv.className = "file-card-meta";
      metaDiv.textContent = cardData.size ? formatFileSize(cardData.size) : cardData.type.toUpperCase();

      infoDiv.appendChild(nameDiv);
      infoDiv.appendChild(metaDiv);

      card.appendChild(iconDiv);
      card.appendChild(infoDiv);
      cardsContainer.appendChild(card);
    });

    msgDiv.appendChild(cardsContainer);
  }

  if (imageDataUrls && imageDataUrls.length > 0) {
    const gallery = document.createElement("div");
    gallery.className = "message-image-gallery";

    imageDataUrls.forEach(url => {
      const imgWrap = document.createElement("div");
      imgWrap.className = "gallery-img-wrap";

      const img = document.createElement("img");
      img.src = url;
      img.className = "clickable-asset";
      img.dataset.url = url;

      imgWrap.appendChild(img);
      gallery.appendChild(imgWrap);
    });

    msgDiv.appendChild(gallery);
  }

  if (textContent && textContent.trim()) {
    const textEl = document.createElement("div");
    textEl.className = "message-text";
    textEl.textContent = textContent.trim();
    msgDiv.appendChild(textEl);
  }

  msgWrapper.appendChild(msgDiv);
  if (role === "user") {
    renderUserMessageActions(options.messageId || null, textContent, msgDiv);
  }

  const targetContainer = options.targetContainer || chatHistory;
  if (targetContainer) targetContainer.appendChild(msgWrapper);
  if (!options.skipScroll) {
    scrollToBottom();
  }
  return msgDiv;
}

export function displayMessages(messages) {
  if (typeof document === 'undefined') return;
  const chatHistory = document.getElementById("chat-history");
  const welcomeScreen = document.getElementById("welcome-screen");
  if (!chatHistory) return;

  chatHistory.innerHTML = "";
  if (messages && messages.length > 0) {
    if (welcomeScreen) welcomeScreen.style.display = "none";
    chatHistory.style.display = "flex";
    chatHistory.classList.add("active");

    // PERF: Batch all message DOM nodes into a single fragment to eliminate layout thrashing
    const fragment = document.createDocumentFragment();

    messages.forEach(msg => {
      if (msg.role === 'user' && typeof msg.content === 'string') {
        if (msg.content.startsWith('[System Execution:') || msg.content.startsWith('[System Override:')) {
          try {
            const jsonStrMatch = msg.content.match(/\{.*\}/);
            if (jsonStrMatch) {
              let rawJson = jsonStrMatch[0];
              if (rawJson.includes('\\"')) rawJson = rawJson.replace(/\\"/g, '"');
              const parsedSys = JSON.parse(rawJson);
              const visualPath = parsedSys.image_path || (parsedSys.status === "captured" ? parsedSys.path : null);
              if (visualPath && window.__TAURI__?.core?.convertFileSrc) {
                const assetUrl = window.__TAURI__.core.convertFileSrc(visualPath);
                const imgHtml = `<div class="system-execution-result success" style="background: transparent; border: none; padding: 0;"><img src="${assetUrl}" class="clickable-asset" data-url="${assetUrl}" style="max-width: 100%; border-radius: 8px; margin-top: 8px; cursor: pointer; box-shadow: 0 4px 15px rgba(0,0,0,0.2);" /></div>`;
                appendMessage("assistant", imgHtml, { skipScroll: true, targetContainer: fragment });
              }
            }
          } catch (e) {}
          return;
        }
      }

      if ((msg.role === 'assistant' || msg.role === 'ai') && typeof msg.content === 'string') {
        msg.content = msg.content
          .replace(/\n*[-•]\s*\[Executed System Action:[^\]]*\]\n*/g, '')
          .replace(/\n*[-•]\s*\[Executed Custom System Command\]\n*/g, '')
          .trim();

        if (!msg.content && (!msg.tools || msg.tools.length === 0)) {
          return;
        }

        let cleaned = msg.content.replace(/^```json\s*/i, '').replace(/```$/i, '').trim();
        if (/"command"\s*:\s*"(?:run_system_command|browser\.open|api\.fetch|system_command|screenshot_page)"/i.test(cleaned) && !cleaned.includes('"blocks"')) {
          return;
        }
      }

      const msgDiv = appendMessage(msg.role || msg.sender, msg.content, {
        skipScroll: true,
        messageId: msg.id,
        targetContainer: fragment
      });

      if (msg.tools && msg.tools.length > 0 && msgDiv) {
        renderToolsGroupBlock(msg.tools, msgDiv);
      }

      if (msg.role === 'assistant' || msg.sender === 'assistant') {
        renderAssistantMessageActions(msg.id, "completed", msgDiv);
      }
    });

    chatHistory.appendChild(fragment);
    chatHistory.scrollTop = chatHistory.scrollHeight;
    scrollToBottom();
  } else {
    chatHistory.style.display = "none";
    chatHistory.classList.remove("active");
    if (welcomeScreen) welcomeScreen.style.display = "flex";
  }
}

export function renderUserMessageActions(messageId, userContent, msgDiv) {
  if (!msgDiv) return;
  const msgWrapper = msgDiv.parentElement || msgDiv;
  if (!msgWrapper) return;

  let existingPanel = msgWrapper.querySelector(".message-actions-panel");
  if (existingPanel) existingPanel.remove();

  const panel = document.createElement("div");
  panel.className = "message-actions-panel user-actions-panel";

  const copyBtn = document.createElement("button");
  copyBtn.className = "action-icon-btn";
  copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copy</span>';
  copyBtn.title = "Copy prompt";
  copyBtn.onclick = () => {
    navigator.clipboard.writeText(userContent || msgDiv.textContent)
      .then(() => {
        copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copied!</span>';
        setTimeout(() => copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copy</span>', 2000);
      });
  };
  panel.appendChild(copyBtn);

  const editBtn = document.createElement("button");
  editBtn.className = "action-icon-btn";
  editBtn.innerHTML = ICONS.edit + '<span class="btn-text">Edit</span>';
  editBtn.title = "Edit message";
  editBtn.onclick = () => {
    const chatInput = document.getElementById("chat-input");
    if (chatInput) {
      chatInput.value = userContent || msgDiv.textContent;
      chatInput.focus();
    }
  };
  panel.appendChild(editBtn);

  const undoBtn = document.createElement("button");
  undoBtn.className = "action-icon-btn";
  undoBtn.innerHTML = ICONS.delete + '<span class="btn-text">Undo</span>';
  undoBtn.title = "Undo message";
  undoBtn.onclick = async () => {
    try {
      if (messageId) {
        await invokeIPC("delete_message_by_id", { messageId });
      }
    } catch (e) {}
    msgWrapper.remove();
  };
  panel.appendChild(undoBtn);

  msgWrapper.appendChild(panel);
}

export function renderAssistantMessageActions(messageId, status, msgDiv) {
  if (!msgDiv) return;
  const msgWrapper = msgDiv.parentElement || msgDiv;
  if (!msgWrapper) return;

  let existingPanel = msgWrapper.querySelector(".message-actions-panel");
  if (existingPanel) existingPanel.remove();

  const panel = document.createElement("div");
  panel.className = "message-actions-panel assistant-actions-panel";

  const speakBtn = document.createElement("button");
  speakBtn.className = "action-icon-btn tts-btn";
  speakBtn.innerHTML = ICONS.speak + '<span class="btn-text">Read</span>';
  speakBtn.title = "Read aloud";
  bindMessageTtsButton(speakBtn, msgDiv);
  panel.appendChild(speakBtn);

  const copyBtn = document.createElement("button");
  copyBtn.className = "action-icon-btn";
  copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copy</span>';
  copyBtn.title = "Copy response";
  copyBtn.onclick = () => {
    const textToCopy = getSpeakableMessageText(msgDiv);
    navigator.clipboard.writeText(textToCopy)
      .then(() => {
        copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copied!</span>';
        setTimeout(() => copyBtn.innerHTML = ICONS.copy + '<span class="btn-text">Copy</span>', 2000);
      });
  };
  panel.appendChild(copyBtn);

  const retryBtn = document.createElement("button");
  retryBtn.className = "action-icon-btn";
  retryBtn.innerHTML = ICONS.retry + '<span class="btn-text">Retry</span>';
  retryBtn.title = "Retry generation";
  retryBtn.onclick = async () => {
    try {
      const history = await invokeIPC("get_history");
      if (Array.isArray(history)) {
        const idx = history.findIndex(m => m.id === messageId);
        if (idx > 0) {
          const parentUserMsg = history[idx - 1];
          if (parentUserMsg && parentUserMsg.role === "user") {
            const inputEl = document.getElementById("chat-input");
            if (inputEl) inputEl.value = parentUserMsg.content;
            if (typeof window !== 'undefined' && typeof window.sendMessage === 'function') {
              window.sendMessage();
            }
          }
        }
      }
    } catch (e) {}
  };
  panel.appendChild(retryBtn);

  const undoBtn = document.createElement("button");
  undoBtn.className = "action-icon-btn";
  undoBtn.innerHTML = ICONS.delete + '<span class="btn-text">Undo</span>';
  undoBtn.title = "Undo response & remove from DB permanently";
  undoBtn.onclick = async () => {
    try {
      if (messageId) {
        await invokeIPC("delete_message_by_id", { messageId });
      }
    } catch (e) {}
    msgWrapper.remove();
  };
  panel.appendChild(undoBtn);

  // Phase 4B: Per-Message Checkpoint Rollback Chip
  const txId = msgWrapper?.dataset?.txId || msgDiv?.dataset?.txId || (window._lastTurnTransactionId && status === 'completed' ? window._lastTurnTransactionId : null);
  if (txId) {
    const undoChangesBtn = document.createElement("button");
    undoChangesBtn.className = "action-icon-btn rollback-btn";
    undoChangesBtn.innerHTML = `<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="vertical-align:middle;margin-right:4px;"><path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/></svg><span class="btn-text">↺ Undo Changes</span>`;
    undoChangesBtn.title = `Rollback workspace snapshot for this turn (TX: ${txId.substring(0, 8)}...)`;
    undoChangesBtn.onclick = async () => {
      undoChangesBtn.disabled = true;
      undoChangesBtn.innerHTML = `<span class="btn-text">Rolling back...</span>`;
      try {
        const res = await invokeIPC("rollback_transaction_by_id", { txId });
        if (res && res.success) {
          undoChangesBtn.className = "action-icon-btn rollback-btn success";
          undoChangesBtn.innerHTML = `<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="#10b981" stroke-width="2" style="vertical-align:middle;margin-right:4px;"><path d="M20 6L9 17l-5-5"/></svg><span class="btn-text" style="color:#10b981;">✓ Rolled back</span>`;
        } else {
          undoChangesBtn.disabled = false;
          undoChangesBtn.innerHTML = `<span class="btn-text" style="color:#ef4444;">Rollback Failed</span>`;
        }
      } catch (e) {
        undoChangesBtn.disabled = false;
        undoChangesBtn.innerHTML = `<span class="btn-text" style="color:#ef4444;">Error: ${e}</span>`;
      }
    };
    panel.appendChild(undoChangesBtn);
  }

  msgWrapper.appendChild(panel);
}

export function exportToCSV(data, filename = 'export.csv') {
  if (!Array.isArray(data) || data.length === 0) return;
  const headers = Object.keys(data[0]);
  const rows = data.map(obj => headers.map(h => JSON.stringify(obj[h] || '')).join(','));
  const csvContent = "data:text/csv;charset=utf-8," + [headers.join(','), ...rows].join('\n');
  const encodedUri = encodeURI(csvContent);
  const link = document.createElement("a");
  link.setAttribute("href", encodedUri);
  link.setAttribute("download", filename);
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
}

export function getMainContentWrapper() {
  let target = currentAssistantMessage || (typeof window !== 'undefined' ? window.currentAssistantMessage : null);
  if (!target || !target.isConnected) {
    const chatHistory = typeof document !== 'undefined' ? document.getElementById("chat-history") : null;
    if (chatHistory) {
      const wrappers = chatHistory.querySelectorAll('.message-wrapper.assistant, .message.assistant');
      if (wrappers.length > 0) {
        const last = wrappers[wrappers.length - 1];
        target = last.querySelector('.message-content') || last;
        setCurrentAssistantMessage(target);
      }
    }
  }
  if (!target) return null;
  return target.querySelector?.('.message-content') || target;
}

export function insertBeforeStatusArea(parent, element) {
  if (!parent || !element) return;
  const statusArea = parent.querySelector(':scope > .status-area');
  if (statusArea) {
    parent.insertBefore(element, statusArea);
  } else {
    parent.appendChild(element);
  }
}

export function createMainTextSegment() {
  const contentWrapper = getMainContentWrapper();
  if (!contentWrapper) return null;

  const textEl = document.createElement('div');
  textEl.className = 'message-text';

  const chunk = typeof window !== 'undefined' ? window.currentTextChunk : "";
  const latestParsed = typeof parseStreamThoughts === 'function'
    ? parseStreamThoughts(chunk || "")
    : { responseText: chunk || "" };
  const isFirstSegment = !contentWrapper.querySelector(':scope > .message-text');
  const currentLength = (!isFirstSegment && latestParsed.responseText) ? latestParsed.responseText.length : 0;
  textEl.dataset.startIndex = currentLength.toString();

  insertBeforeStatusArea(contentWrapper, textEl);
  return textEl;
}

export function flushCurrentMainTextSegment() {
  const chunk = typeof window !== 'undefined' ? window.currentTextChunk : "";
  if (!currentAssistantMessage || !chunk || chunk.length <= lastRenderedLength) {
    return;
  }
  const contentWrapper = getMainContentWrapper();
  if (!contentWrapper) return;

  const latestParsed = typeof parseStreamThoughts === 'function'
    ? parseStreamThoughts(chunk)
    : { responseText: chunk };

  if (!latestParsed.responseText || latestParsed.responseText.trim().length === 0) {
    return;
  }

  const textBlocks = contentWrapper.querySelectorAll('.message-text');
  const activeTextEl = textBlocks.length > 0 ? textBlocks[textBlocks.length - 1] : createMainTextSegment();
  if (!activeTextEl) return;

  activeTextEl.innerHTML = renderMarkdown(latestParsed.responseText);
  applyThoughtStyling(activeTextEl);
  lastRenderedLength = chunk.length;
}

export function getActiveThinkingSegment() {
  const contentWrapper = getMainContentWrapper();
  if (!contentWrapper) return null;
  return contentWrapper.querySelector(':scope > .thinking-segment[data-active="true"]');
}

export function getOrCreateThinkingSegment(text = 'Thinking') {
  const contentWrapper = getMainContentWrapper();
  const existing = contentWrapper?.querySelector(':scope > .thinking-segment');
  if (existing) {
    if (existing.dataset.active !== 'true') {
      existing.dataset.active = 'true';
      existing.open = true;
      const summary = existing.querySelector('.thinking-indicator');
      if (summary) {
        summary.classList.remove('thinking-complete', 'fade-out');
      }
      startThinkingSegmentTimer(existing);
    }
    return existing;
  }
  return createThinkingSegment(text);
}

function startThinkingSegmentTimer(segment) {
  if (!segment || segment._timerInterval) return;
  const summary = segment.querySelector('.thinking-indicator');
  if (!summary) return;
  segment._timerInterval = setInterval(() => {
    if (segment.dataset.active !== 'true') {
      clearInterval(segment._timerInterval);
      segment._timerInterval = null;
      return;
    }
    const elapsedSec = Math.max(1, Math.floor((Date.now() - (segment._startTime || Date.now())) / 1000));
    updateThinkingSummaryText(summary, `Thinking for ${elapsedSec}s`, true);
  }, 1000);
}

export function createThinkingSegment(text = 'Thinking') {
  const contentWrapper = getMainContentWrapper();
  if (!contentWrapper) return null;

  const existing = contentWrapper.querySelector(':scope > .thinking-segment');
  if (existing) {
    if (existing.dataset.active !== 'true') {
      existing.dataset.active = 'true';
      existing.open = true;
      startThinkingSegmentTimer(existing);
    }
    setThinkingSegmentText(existing, text);
    return existing;
  }

  const segment = document.createElement('details');
  segment.className = 'thinking-segment';
  segment.dataset.active = 'true';
  segment.open = true;
  segment._startTime = Date.now();

  const summary = document.createElement('summary');
  summary.className = 'thinking-indicator';
  summary.id = 'thinking-indicator';
  summary.innerHTML = buildThinkingSummaryHtml('Thinking for 1s', true);

  const body = document.createElement('div');
  body.className = 'thinking-body';

  segment.appendChild(summary);
  segment.appendChild(body);
  insertBeforeStatusArea(contentWrapper, segment);

  startThinkingSegmentTimer(segment);
  setThinkingSegmentText(segment, text);
  return segment;
}

export function setThinkingSegmentText(segment, text = 'Thinking') {
  if (!segment) return;
  const summary = segment.querySelector('.thinking-indicator');
  const body = segment.querySelector('.thinking-body');

  let safeText = text;
  if (typeof safeText !== 'string') {
    if (safeText && typeof safeText === 'object') {
      safeText = typeof safeText.payload === 'string' ? safeText.payload : (safeText.Text || 'Thinking');
    } else {
      safeText = 'Thinking';
    }
  }

  const isExecution = /^executing|^finished|^failed/i.test(safeText);
  let detail = safeText;
  if (!isExecution) {
    detail = safeText.replace(/^thinking:\s*/i, '').trim();
  }

  detail = detail.replace(/<\/?(think|thinking|thought|reasoning|thought_process)(>)?\s*$/i, '').trim();

  if (summary) {
    summary.classList.remove('fade-out');
    if (isExecution) {
      updateThinkingSummaryText(summary, detail, false);
    } else {
      if (!segment._startTime) {
        segment._startTime = Date.now();
      }
      const elapsedSec = Math.max(1, Math.floor((Date.now() - segment._startTime) / 1000));
      updateThinkingSummaryText(summary, `Thinking for ${elapsedSec}s`, true);
    }
  }
  if (body && detail && detail.toLowerCase() !== 'thinking' && !isExecution) {
    body.innerHTML = formatThinkingBody(detail);
    body.style.display = 'block';
  }
}

export function getMainThinkingIndicator() {
  const contentWrapper = getMainContentWrapper();
  if (contentWrapper) {
    const active = getActiveThinkingSegment();
    if (active) return active.querySelector('.thinking-indicator');
    const segments = contentWrapper.querySelectorAll(':scope > .thinking-segment');
    if (segments.length > 0) return segments[segments.length - 1].querySelector('.thinking-indicator');
  }
  return typeof document !== 'undefined' ? document.getElementById("thinking-indicator") : null;
}

export function finishMainThinkingStatus(options = {}) {
  const { prepareNextText = false } = options;
  const contentWrapper = getMainContentWrapper();
  
  const segments = contentWrapper 
    ? contentWrapper.querySelectorAll('.thinking-segment') 
    : (typeof document !== 'undefined' ? document.querySelectorAll('.thinking-segment[data-active="true"]') : []);

  segments.forEach(segment => {
    if (segment._timerInterval) {
      clearInterval(segment._timerInterval);
      segment._timerInterval = null;
    }

    const wasActive = segment.dataset.active === 'true';
    const bodyEl = segment.querySelector('.thinking-body');
    const hasThoughtContent = Boolean(bodyEl && bodyEl.textContent && bodyEl.textContent.trim().length > 0);

    // Remove empty placeholder thinking segments on final completion
    if (!prepareNextText && !hasThoughtContent) {
      segment.remove();
      return;
    }

    if (wasActive) {
      const thinkingEl = segment.querySelector('.thinking-indicator');
      if (thinkingEl) {
        thinkingEl.classList.remove("fade-out", "thinking-dots");
        thinkingEl.classList.add("thinking-complete");

        const elapsedSec = Math.max(1, Math.round((Date.now() - (segment._startTime || Date.now())) / 1000));
        updateThinkingSummaryText(thinkingEl, `Thought for ${elapsedSec}s`, false);

        if (thinkingEl.id === "thinking-indicator") {
          thinkingEl.removeAttribute("id");
        }
      }
    }
    segment.dataset.active = 'false';
    segment.open = false;
  });

  if (prepareNextText && contentWrapper) {
    createMainTextSegment();
  }
}

export function updateMainThinkingStatus(text = 'Thinking') {
  if (!contentWrapperHasThinkingSegment()) {
    flushCurrentMainTextSegment();
  }
  const segment = getOrCreateThinkingSegment(text);
  setThinkingSegmentText(segment, text);
}

export function contentWrapperHasThinkingSegment() {
  const contentWrapper = getMainContentWrapper();
  if (!contentWrapper) return false;
  return getActiveThinkingSegment() !== null;
}

export function ensureMainChatAssistantMessage() {
  const isLive = typeof window !== 'undefined' && window.isLiveMode;
  if ((currentAssistantMessage && currentAssistantMessage.isConnected) || isLive) return currentAssistantMessage;
  const target = appendMessage("assistant", "", { hideTts: true });
  setCurrentAssistantMessage(target);
  return target;
}

// Global exposure
if (typeof window !== 'undefined') {
  window.scrollToBottom = scrollToBottom;
  window.updateScrollBottomButtonVisibility = updateScrollBottomButtonVisibility;
  window.displayMessages = displayMessages;
  window.appendMessage = appendMessage;
  window.appendMessageWithAttachments = appendMessageWithAttachments;
  window.createImageGallery = createImageGallery;
  window.formatFileSize = formatFileSize;
  window.getFileIcon = getFileIcon;
  window.renderUserMessageActions = renderUserMessageActions;
  window.renderAssistantMessageActions = renderAssistantMessageActions;
  window.exportToCSV = exportToCSV;
  window.getCurrentAssistantMessage = getCurrentAssistantMessage;
  window.setCurrentAssistantMessage = setCurrentAssistantMessage;
  window.getMainContentWrapper = getMainContentWrapper;
  window.createMainTextSegment = createMainTextSegment;
  window.flushCurrentMainTextSegment = flushCurrentMainTextSegment;
  window.getActiveThinkingSegment = getActiveThinkingSegment;
  window.getOrCreateThinkingSegment = getOrCreateThinkingSegment;
  window.createThinkingSegment = createThinkingSegment;
  window.setThinkingSegmentText = setThinkingSegmentText;
  window.getMainThinkingIndicator = getMainThinkingIndicator;
  window.finishMainThinkingStatus = finishMainThinkingStatus;
  window.updateMainThinkingStatus = updateMainThinkingStatus;
  window.contentWrapperHasThinkingSegment = contentWrapperHasThinkingSegment;
  window.ensureMainChatAssistantMessage = ensureMainChatAssistantMessage;
}
