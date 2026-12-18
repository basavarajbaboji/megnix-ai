/**
 * Chat Sessions & History Manager Module
 * 
 * Manages active conversation sessions, switching between chat threads,
 * loading sessions from SQLite/backend, deleting sessions with confirmation modal,
 * temporary "New Chat" session state, in-memory per-session stream state cache,
 * and home shell UI state.
 */

import { escapeHtml, renderMarkdown } from './markdown_renderer.js';

// Global Session State
export let currentSessionId = 'default';
export let pendingNewSession = false;
export let isConfirmingDelete = false;

export function getCurrentSessionId() {
  return currentSessionId || (typeof window !== 'undefined' && window.currentSessionId ? window.currentSessionId : 'default');
}

export function setCurrentSessionId(id) {
  currentSessionId = id;
  if (typeof window !== 'undefined') {
    window.currentSessionId = id;
  }
}

export function setPendingNewSession(val) {
  pendingNewSession = Boolean(val);
  if (typeof window !== 'undefined') {
    window.pendingNewSession = pendingNewSession;
  }
}

export function setIsConfirmingDelete(val) {
  isConfirmingDelete = Boolean(val);
}

// In-memory stream buffers and active generation states per session
export const sessionStreamStates = new Map();

// Sync with window for cross-module compatibility
if (typeof window !== 'undefined') {
  Object.defineProperty(window, 'currentSessionId', {
    get: () => currentSessionId,
    set: (val) => { currentSessionId = val; },
    configurable: true
  });

  Object.defineProperty(window, 'pendingNewSession', {
    get: () => pendingNewSession,
    set: (val) => { pendingNewSession = val; },
    configurable: true
  });

  Object.defineProperty(window, 'isConfirmingDelete', {
    get: () => isConfirmingDelete,
    set: (val) => { isConfirmingDelete = val; },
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

export function markSessionItemStreaming(sessionId, isStreaming) {
  if (!sessionId || typeof document === 'undefined') return;
  const item = document.querySelector(`.session-item[data-id="${sessionId}"]`);
  if (item) {
    let dot = item.querySelector('.session-stream-dot');
    if (isStreaming) {
      if (!dot) {
        dot = document.createElement('span');
        dot.className = 'session-stream-dot';
        dot.title = 'AI is generating in this session...';
        item.appendChild(dot);
      }
    } else if (dot) {
      dot.remove();
    }
  }
}

export function showCustomConfirmModal(titleText, messageText, confirmLabel = "Delete") {
  return new Promise((resolve) => {
    if (typeof document === 'undefined') {
      return resolve(true);
    }

    const overlay = document.createElement("div");
    overlay.className = "custom-confirm-overlay";

    const box = document.createElement("div");
    box.className = "custom-confirm-box";

    const title = document.createElement("h3");
    title.className = "custom-confirm-title";
    title.textContent = titleText;

    const msg = document.createElement("p");
    msg.className = "custom-confirm-message";
    msg.textContent = messageText;

    const actions = document.createElement("div");
    actions.className = "custom-confirm-actions";

    const cancelBtn = document.createElement("button");
    cancelBtn.className = "custom-confirm-btn cancel";
    cancelBtn.textContent = "Cancel";

    const deleteBtn = document.createElement("button");
    deleteBtn.className = "custom-confirm-btn delete";
    deleteBtn.textContent = confirmLabel;

    actions.appendChild(cancelBtn);
    actions.appendChild(deleteBtn);
    box.appendChild(title);
    box.appendChild(msg);
    box.appendChild(actions);
    overlay.appendChild(box);
    document.body.appendChild(overlay);

    setTimeout(() => {
      overlay.classList.add("show");
    }, 10);

    const cleanup = (result) => {
      overlay.classList.remove("show");
      setTimeout(() => {
        if (overlay.parentNode) {
          overlay.parentNode.removeChild(overlay);
        }
      }, 200);
      resolve(result);
    };

    cancelBtn.addEventListener("click", () => cleanup(false));
    deleteBtn.addEventListener("click", () => cleanup(true));
    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) {
        cleanup(false);
      }
    });
  });
}

// Load sessions
export async function loadSessions() {
  if (typeof document === 'undefined') return [];
  const sessionList = document.getElementById("session-list");
  if (!sessionList) return [];

  try {
    const sessions = await invokeIPC("get_sessions");
    if (!Array.isArray(sessions)) return [];

    sessionList.innerHTML = "";

    // If current session is uninitialized/default and not a deferred new chat,
    // adopt the active session from backend, or the first existing session.
    if ((!currentSessionId || currentSessionId === 'default') && !pendingNewSession && sessions.length > 0) {
      const activeSession = sessions.find(s => s.active) || sessions[0];
      if (activeSession && activeSession.id) {
        currentSessionId = activeSession.id;
        if (typeof window !== 'undefined') window.currentSessionId = currentSessionId;
      }
    }

    sessions.forEach((session) => {
      const isActive = currentSessionId && currentSessionId !== 'default' && session.id === currentSessionId;
      const item = document.createElement("div");
      item.className = `session-item ${isActive ? 'active' : ''}`;
      item.dataset.id = session.id;

      // Strip System Context prefix for UI display
      let displayTitle = session.title || 'New Session';
      if (displayTitle.startsWith("[System Context:")) {
        const endPos = displayTitle.indexOf("]\n\n");
        if (endPos !== -1) {
          displayTitle = displayTitle.substring(endPos + 3);
        } else {
          const braceEnd = displayTitle.indexOf("]");
          if (braceEnd !== -1) {
            displayTitle = displayTitle.substring(braceEnd + 1);
          }
        }
      }
      if (displayTitle.includes("System Context:")) {
        displayTitle = "New Session";
      }

      item.innerHTML = `
        <span class="session-icon">💬</span>
        <span class="session-title">${escapeHtml(displayTitle)}</span>
        <button class="delete-btn" title="Delete">×</button>
      `;

      item.addEventListener("click", async (e) => {
        if (e.target.classList.contains("delete-btn")) return;
        await switchSession(session.id);
      });

      const delBtn = item.querySelector(".delete-btn");
      if (delBtn) {
        delBtn.addEventListener("click", async (e) => {
          e.stopPropagation();
          e.preventDefault();

          console.log('[SESSION] Triggering secure deletion...');
          isConfirmingDelete = true;
          try {
            await deleteSession(session.id);
          } catch (err) {
            console.error('[SESSION] Delete failed:', err);
          } finally {
            isConfirmingDelete = false;
          }
        });
      }

      sessionList.appendChild(item);
    });
    return sessions;
  } catch (error) {
    console.error("Failed to load sessions:", error);
    return [];
  }
}

export async function switchSession(sessionId) {
  try {
    currentSessionId = sessionId;
    pendingNewSession = false;
    const messages = await invokeIPC("switch_session", { sessionId });
    
    if (typeof window !== 'undefined' && typeof window.displayMessages === 'function') {
      window.displayMessages(messages);
    }

    let activeStream = sessionStreamStates.get(sessionId);
    if (!activeStream) {
      try {
        activeStream = await invokeIPC("get_active_stream_state", { sessionId });
      } catch (_) {}
    }

    const lastMsg = Array.isArray(messages) && messages.length > 0 ? messages[messages.length - 1] : null;
    const lastMsgIsAssistant = lastMsg && (lastMsg.role === 'assistant' || lastMsg.sender === 'assistant');

    if (activeStream && (activeStream.is_active || activeStream.isStreaming) && !lastMsgIsAssistant) {
      if (typeof window !== 'undefined' && typeof window.setStreamingState === 'function') {
        window.setStreamingState(true);
      }
      if (typeof window !== 'undefined' && typeof window.ensureMainChatAssistantMessage === 'function') {
        window.ensureMainChatAssistantMessage();
      }
      const textToRestore = activeStream.response_text || activeStream.text || '';
      if (textToRestore) {
        if (typeof window !== 'undefined') window.currentTextChunk = textToRestore;
        const contentWrapper = typeof window !== 'undefined' && typeof window.getMainContentWrapper === 'function' ? window.getMainContentWrapper() : null;
        if (contentWrapper) {
          const textEl = contentWrapper.querySelector('.message-text') || (typeof window.createMainTextSegment === 'function' ? window.createMainTextSegment() : null);
          if (textEl) {
            textEl.innerHTML = renderMarkdown(textToRestore);
          }
        }
      }
      if (activeStream.status && typeof window !== 'undefined' && typeof window.updateMainThinkingStatus === 'function') {
        window.updateMainThinkingStatus(activeStream.status);
      }
    } else {
      if (typeof window !== 'undefined' && typeof window.setStreamingState === 'function') {
        window.setStreamingState(false);
      }
      if (typeof window !== 'undefined' && typeof window.finishMainThinkingStatus === 'function') {
        window.finishMainThinkingStatus();
      }
      if (typeof window !== 'undefined') {
        window.currentAssistantMessage = null;
        window.currentTextChunk = '';
        window.lastRenderedLength = 0;
      }
      sessionStreamStates.delete(sessionId);
      markSessionItemStreaming(sessionId, false);
    }

    if (typeof window !== 'undefined') {
      window.autoScrollEnabled = true;
      if (typeof window.scrollToBottom === 'function') window.scrollToBottom();
    }
    await loadSessions();

    if (typeof document !== 'undefined') {
      const chatContainer = document.querySelector(".chat-container");
      if (chatContainer) {
        chatContainer.classList.add("session-active");
      }
    }

    if (typeof window !== 'undefined' && typeof window.updateWorkspaceUI === 'function') {
      await window.updateWorkspaceUI();
    }
  } catch (error) {
    console.error("Failed to switch session:", error);
  }
}

export function showHomeShell() {
  if (typeof document === 'undefined') return;
  const modesSec = document.querySelector(".modes-section");
  const sessionsSec = document.querySelector(".sessions-section");
  const chatContainer = document.querySelector(".chat-container");

  if (modesSec && sessionsSec) {
    modesSec.classList.remove("hidden");
    sessionsSec.classList.remove("hidden");
  }

  if (chatContainer) {
    chatContainer.classList.remove("session-active");
  }

  currentSessionId = 'default';
  const chatHistory = document.getElementById("chat-history");
  const welcomeScreen = document.getElementById("welcome-screen");
  if (chatHistory && welcomeScreen) {
    chatHistory.style.display = "none";
    chatHistory.classList.remove("active");
    welcomeScreen.style.display = "flex";
  }
  document.querySelectorAll('.session-item').forEach(el => el.classList.remove('active'));
}

export async function deleteSession(sessionId) {
  try {
    const confirmed = await showCustomConfirmModal(
      "Delete Conversation",
      "Are you sure you want to delete this conversation? This will permanently remove all messages and cannot be undone."
    );
    if (!confirmed) {
      console.log("[SESSION] Delete cancelled by user");
      return;
    }

    await invokeIPC("delete_session", { id: sessionId });
    if (typeof window !== 'undefined' && window.interruptedMainMessages) {
      window.interruptedMainMessages.delete(sessionId);
    }
    await loadSessions();
    const history = await invokeIPC("get_history");
    if (typeof window !== 'undefined' && typeof window.displayMessages === 'function') {
      window.displayMessages(history);
    }
  } catch (error) {
    console.error("Failed to delete session:", error);
  }
}

export async function createNewChat() {
  try {
    pendingNewSession = true;
    currentSessionId = 'default';

    try {
      await invokeIPC('clear_local_chat_history');
    } catch (ce) {
      console.warn('[LOCAL_LLM] Clear cache warning:', ce);
    }

    if (typeof window !== 'undefined' && typeof window.setStreamingState === 'function') {
      window.setStreamingState(false);
    }
    if (typeof window !== 'undefined' && typeof window.finishMainThinkingStatus === 'function') {
      window.finishMainThinkingStatus();
    }
    if (typeof window !== 'undefined') {
      window.currentAssistantMessage = null;
      window.rawAssistantResponse = '';
      window.currentTextChunk = '';
      window.lastRenderedLength = 0;
    }

    if (typeof document !== 'undefined') {
      const chatHistory = document.getElementById("chat-history");
      const welcomeScreen = document.getElementById("welcome-screen");
      if (chatHistory) {
        chatHistory.innerHTML = "";
        chatHistory.style.display = "none";
        chatHistory.classList.remove("active");
      }
      if (welcomeScreen) {
        welcomeScreen.style.display = "flex";
      }
      document.querySelectorAll('.session-item').forEach(el => el.classList.remove('active'));
    }

    if (typeof window !== 'undefined') {
      window.autoScrollEnabled = true;
      if (typeof window.updateScrollBottomButtonVisibility === 'function') {
        window.updateScrollBottomButtonVisibility(false);
      }
    }

    showHomeShell();
  } catch (error) {
    console.error("Failed to create new chat:", error);
  }
}

// Global exposure
if (typeof window !== 'undefined') {
  window.getCurrentSessionId = getCurrentSessionId;
  window.loadSessions = loadSessions;
  window.switchSession = switchSession;
  window.deleteSession = deleteSession;
  window.createNewChat = createNewChat;
  window.showHomeShell = showHomeShell;
  window.showCustomConfirmModal = showCustomConfirmModal;
  window.markSessionItemStreaming = markSessionItemStreaming;
  window.sessionStreamStates = sessionStreamStates;
}
