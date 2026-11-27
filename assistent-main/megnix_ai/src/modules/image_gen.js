/**
 * Local Image Generation Model Handlers (Ollama-style local model loading)
 * Controls model file selection, loading via broker_dispatch, and status indicators.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const invoke = (...args) => {
  const fn = window.__TAURI__?.core?.invoke || window.ipcInvoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};

export function updateImagegenStatus(state, text) {
  const imagegenStatus = document.getElementById('imagegen-status');
  if (!imagegenStatus) return;

  const indicator = imagegenStatus.querySelector('.status-indicator');
  const textEl = imagegenStatus.querySelector('.status-text');

  if (indicator) {
    indicator.className = 'status-indicator ' + state;
  }
  if (textEl) {
    textEl.textContent = text;
  }
}

export async function checkImagegenStatus() {
  const loadImagegenModelBtn = document.getElementById('load-imagegen-model-btn');
  const unloadImagegenModelBtn = document.getElementById('unload-imagegen-model-btn');

  try {
    const data = await invoke('check_imagegen_health');
    if (data && data.model_loaded) {
      updateImagegenStatus('connected', `Ready: ${data.current_model}`);
      if (loadImagegenModelBtn) loadImagegenModelBtn.style.display = 'none';
      if (unloadImagegenModelBtn) unloadImagegenModelBtn.style.display = 'block';
    } else {
      updateImagegenStatus('', 'No model loaded');
    }
  } catch (e) {
    console.log('[IMAGEGEN] Server not running or unreachable');
    updateImagegenStatus('error', 'Server not running');
  }
}

export function initImageGenHandlers(deps = {}) {
  const imagegenModelPath = document.getElementById('imagegen-model-path');
  const browseImagegenModelBtn = document.getElementById('browse-imagegen-model-btn');
  const loadImagegenModelBtn = document.getElementById('load-imagegen-model-btn');
  const unloadImagegenModelBtn = document.getElementById('unload-imagegen-model-btn');

  const getSessionId = deps.getSessionId || (() => window.currentSessionId || 'default');

  // Browse for image model file
  if (browseImagegenModelBtn) {
    browseImagegenModelBtn.addEventListener('click', async () => {
      try {
        const dialog = window.__TAURI__?.dialog;
        if (!dialog?.open) return;
        const path = await dialog.open({
          filters: [{ name: 'Model Files', extensions: ['safetensors', 'ckpt'] }],
          multiple: false,
          title: 'Select Image Generation Model'
        });

        if (path && imagegenModelPath) {
          imagegenModelPath.value = path;
          console.log('[IMAGEGEN] Selected:', path);
        }
      } catch (e) {
        console.error('[IMAGEGEN] Browse error:', e);
      }
    });
  }

  // Load image model button
  if (loadImagegenModelBtn) {
    loadImagegenModelBtn.addEventListener('click', async () => {
      const model = imagegenModelPath?.value?.trim();
      if (!model) {
        updateImagegenStatus('error', 'Please enter a model path or Hub ID');
        return;
      }

      updateImagegenStatus('loading', 'Loading model...');
      loadImagegenModelBtn.disabled = true;
      loadImagegenModelBtn.textContent = '⏳ Loading...';

      try {
        const handshake = await ipcInvoke('ipc_handshake');
        const nonce = handshake.nonce || handshake;

        const result = await ipcInvoke('broker_dispatch', {
          action: 'image.load',
          args: { model: model },
          sessionId: getSessionId() || 'default',
          nonce: nonce,
          source: 'user_action'
        });
        console.log('[IMAGEGEN] Load result:', result);

        if (result && result.status === 'ready') {
          updateImagegenStatus('connected', `Ready: ${result.model || model}`);
          loadImagegenModelBtn.style.display = 'none';
          if (unloadImagegenModelBtn) unloadImagegenModelBtn.style.display = 'block';
        } else {
          updateImagegenStatus('error', result?.detail || 'Load failed');
        }
      } catch (e) {
        console.error('[IMAGEGEN] Load error:', e);
        updateImagegenStatus('error', String(e));
      } finally {
        loadImagegenModelBtn.disabled = false;
        loadImagegenModelBtn.textContent = '🚀 Load Image Model';
      }
    });
  }

  // Unload image model button
  if (unloadImagegenModelBtn) {
    unloadImagegenModelBtn.addEventListener('click', async () => {
      updateImagegenStatus('', 'No model loaded');
      unloadImagegenModelBtn.style.display = 'none';
      if (loadImagegenModelBtn) loadImagegenModelBtn.style.display = 'block';
      console.log('[IMAGEGEN] Model unload requested (UI reset only)');
    });
  }

  // Check health after app load
  setTimeout(checkImagegenStatus, 3000);
}
