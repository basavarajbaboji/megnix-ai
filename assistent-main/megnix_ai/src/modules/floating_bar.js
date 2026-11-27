/**
 * Floating Companion Bar Controller
 * Handles IPC events between the main desktop window and the overlay floating bar.
 * Extracted from main.js into a modular component.
 */

const listen = (event, handler) => (window.listen || window.__TAURI__?.event?.listen)(event, handler);

function base64ToFile(base64, filename, mimeType) {
  const byteCharacters = atob(base64);
  const byteNumbers = new Array(byteCharacters.length);
  for (let i = 0; i < byteCharacters.length; i++) {
    byteNumbers[i] = byteCharacters.charCodeAt(i);
  }
  const byteArray = new Uint8Array(byteNumbers);
  const blob = new Blob([byteArray], { type: mimeType });
  return new File([blob], filename, { type: mimeType });
}

export function initFloatingBarIntegration(deps = {}) {
  const tauriWindow = window.__TAURI__?.window;
  if (!tauriWindow?.getCurrentWindow) return;
  const mainWin = tauriWindow.getCurrentWindow();

  const sendMessageFn = deps.sendMessage || (() => (typeof window.sendMessage === 'function' ? window.sendMessage() : null));
  const handleFilesFn = deps.handleFiles || ((files, isImage) => (typeof window.handleFiles === 'function' ? window.handleFiles(files, isImage) : null));
  const startLiveModeFn = deps.startLiveMode || (() => (typeof window.startLiveMode === 'function' ? window.startLiveMode() : null));
  const stopLiveModeFn = deps.stopLiveMode || (() => (typeof window.stopLiveMode === 'function' ? window.stopLiveMode() : null));

  // Listen for restore main window event
  listen('restore-main-window', async () => {
    try {
      await mainWin.show();
      await mainWin.unminimize();
      await mainWin.maximize();
      await mainWin.focus();
    } catch (e) {
      console.error("[FLOATING_INTEGRATION] Failed to restore main window:", e);
    }
  });

  // Listen for trigger voice input event (hotkey or tray/widget command)
  listen('trigger-voice-input', () => {
    try {
      const micBtn = document.getElementById('mic-btn');
      if (micBtn) {
        micBtn.click();
      }
    } catch (e) {
      console.error("[FLOATING_INTEGRATION] Failed to trigger voice input:", e);
    }
  });

  // Listen for floating text command submission
  listen('floating-input-submit', async (event) => {
    try {
      const { text, speakReply } = event.payload || {};
      const chatInput = document.getElementById('chat-input');
      if (chatInput) {
        chatInput.value = text;
        const wasDisabled = chatInput.disabled;
        chatInput.disabled = false;
        if (speakReply) {
          if (deps.setLastInputWasVoice) deps.setLastInputWasVoice(true);
          else window.lastInputWasVoice = true;
        }
        await sendMessageFn();
        chatInput.disabled = wasDisabled;
      }
    } catch (e) {
      console.error("[FLOATING_INTEGRATION] Failed to submit floating input:", e);
    }
  });

  // Listen for floating file drops (screenshots, etc.)
  listen('floating-file-drop', (event) => {
    try {
      const { name, type, size, base64 } = event.payload || {};
      const file = base64ToFile(base64, name, type);
      handleFilesFn([file], type ? type.startsWith('image/') : false);
    } catch (e) {
      console.error("[FLOATING_INTEGRATION] Failed to handle file drop:", e);
    }
  });

  // Listen for live mode toggle requests from the floating bar orb
  listen('floating-toggle-live', (event) => {
    try {
      const { active } = event.payload || {};
      if (active) {
        console.log('[FLOATING_INTEGRATION] Starting live mode from floating event');
        startLiveModeFn();
      } else {
        console.log('[FLOATING_INTEGRATION] Stopping live mode from floating event');
        stopLiveModeFn();
      }
    } catch (e) {
      console.error("[FLOATING_INTEGRATION] Failed to toggle live mode from event:", e);
    }
  });
}
