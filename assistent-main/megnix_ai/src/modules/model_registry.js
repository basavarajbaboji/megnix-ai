/**
 * Model Registry & Network Monitor Module
 * Handles loading chat models across multiple AI providers (OpenAI, Anthropic, Gemini, Ollama, Groq, DeepSeek),
 * populating the model selection dropdown, provider health pings, and lightweight offline/reconnect monitoring.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const makeCustomSelect = (el) => (typeof window.makeCustomSelect === 'function' ? window.makeCustomSelect(el) : null);

// Shared maps and state
export const modelProviderMap = window.modelProviderMap || new Map();
export const modelIdMap = window.modelIdMap || new Map();
window.modelProviderMap = modelProviderMap;
window.modelIdMap = modelIdMap;

let currentModel = (typeof localStorage !== 'undefined' ? localStorage.getItem('selectedModel') : '') || '';
let currentModelSyncCallback = null;
let modelSelect = null;

export function getModelSelect() {
  if (!modelSelect || !modelSelect.isConnected) {
    modelSelect = document.getElementById('model-select');
  }
  return modelSelect;
}

export function getCurrentModel() {
  const modelSelectEl = getModelSelect();
  if (modelSelectEl && modelSelectEl.value) {
    return modelSelectEl.value;
  }
  return currentModel || window.currentModel || (typeof localStorage !== 'undefined' ? localStorage.getItem('selectedModel') : '') || '';
}

let isSettingModel = false;
export function setCurrentModel(key) {
  if (isSettingModel || !key) return;
  isSettingModel = true;
  try {
    currentModel = key;
    window.currentModel = key;
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem('selectedModel', key);
      const provider = modelProviderMap.get(key) || (key.includes('::') ? key.split('::')[0] : 'ollama');
      localStorage.setItem('selectedProvider', provider);
    }
    const selects = [getModelSelect(), (typeof document !== 'undefined' ? document.getElementById('ca-chat-model-select') : null)].filter(Boolean);
    selects.forEach(el => {
      if (el.value !== key) {
        el.value = key;
      }
      if (typeof makeCustomSelect === 'function') {
        makeCustomSelect(el);
      }
    });
    if (typeof window.refreshCACardModelBadges === 'function') {
      try {
        window.refreshCACardModelBadges();
      } catch (e) {}
    }
  } finally {
    isSettingModel = false;
  }
}

export function getActiveModelSelection() {
  const modelSelectEl = getModelSelect() || (typeof document !== 'undefined' ? document.getElementById('model-select') : null);
  let rawKey = (modelSelectEl && modelSelectEl.value)
    ? modelSelectEl.value
    : (getCurrentModel() || (typeof localStorage !== 'undefined' ? localStorage.getItem('selectedModel') : '') || '');

  let modelId = '';
  let provider = null;

  if (rawKey.includes('::')) {
    const parts = rawKey.split('::');
    provider = parts[0];
    modelId = parts.slice(1).join('::');
  } else {
    modelId = rawKey;
  }

  if (modelIdMap.has(rawKey)) {
    modelId = modelIdMap.get(rawKey);
  }
  if (modelProviderMap.has(rawKey)) {
    provider = modelProviderMap.get(rawKey);
  } else if (!provider && modelIdMap.has(rawKey)) {
    provider = modelProviderMap.get(modelId) || null;
  }

  return { modelId, provider, key: rawKey };
}

export function resolveSelectedModelId(selection) {
  if (selection && typeof selection === 'string' && selection.trim()) {
    if (modelIdMap.has(selection)) {
      return modelIdMap.get(selection);
    }
    if (selection.includes('::')) {
      return selection.split('::').slice(1).join('::');
    }
    return selection.trim();
  }
  return getActiveModelSelection().modelId;
}

export function hasModelCapability(model, capability) {
  return Array.isArray(model?.capabilities) && model.capabilities.includes(capability);
}

export function isChatModel(model) {
  if (!Array.isArray(model?.capabilities) || model.capabilities.length === 0) return false;
  return hasModelCapability(model, 'chat');
}

export function makeModelSelectionKey(model) {
  const provider = model?.provider || 'ollama';
  const id = typeof model === 'object' ? model.id : String(model);
  return `${provider}::${id}`;
}

export function formatChatModelLabel(model) {
  let displayName = typeof model === 'object' ? model.display_name || model.id : String(model);
  const provider = typeof model === 'object' ? model.provider || 'ollama' : 'ollama';

  // Clean up prefix if display name starts with provider name
  const providerPrefix = provider.toLowerCase();
  const lowerName = displayName.toLowerCase();
  if (lowerName.startsWith(providerPrefix + ' ') || lowerName.startsWith(providerPrefix + '-')) {
    displayName = displayName.substring(providerPrefix.length + 1).trim();
  } else if (lowerName.startsWith('google gemini') || lowerName.startsWith('google-gemini')) {
    displayName = displayName.replace(/google\s+gemini/gi, '').replace(/google-gemini/gi, '').trim();
  }

  // Title Case or clean formatting
  displayName = displayName.split('-').map(word => {
    if (word.toLowerCase() === 'gpt') return 'GPT';
    if (word.toLowerCase() === 'llm') return 'LLM';
    return word.charAt(0).toUpperCase() + word.slice(1);
  }).join(' ');

  // Strip trailing slashes or path symbols
  if (displayName.includes('/')) {
    displayName = displayName.split('/').pop();
  }

  return displayName;
}

export function populateModelSelectOptions(models) {
  modelSelect = getModelSelect();
  const caSelect = typeof document !== 'undefined' ? document.getElementById('ca-chat-model-select') : null;
  const selectElements = [modelSelect, caSelect].filter(Boolean);

  if (selectElements.length === 0) {
    console.error('[loadModels] No model select element found!');
    return;
  }

  const prevSelection = (modelSelect && modelSelect.value)
    || (caSelect && caSelect.value)
    || (typeof localStorage !== 'undefined' ? localStorage.getItem('selectedModel') : '');

  modelProviderMap.clear();
  modelIdMap.clear();

  const modelsToShow = models.filter(model => {
    if (typeof model !== 'object') return true;
    return isChatModel(model);
  });

  console.log('[loadModels] Showing', modelsToShow.length, 'models across', selectElements.length, 'dropdowns');

  const allModelKeys = modelsToShow.map(m => typeof m === 'object' ? makeModelSelectionKey(m) : makeModelSelectionKey({ id: m, provider: 'ollama' }));

  let targetSelection = "";
  if (prevSelection && allModelKeys.includes(prevSelection)) {
    targetSelection = prevSelection;
  } else if (modelsToShow.length > 0) {
    targetSelection = typeof modelsToShow[0] === 'object' ? makeModelSelectionKey(modelsToShow[0]) : makeModelSelectionKey({ id: modelsToShow[0], provider: 'ollama' });
  }

  modelsToShow.forEach((model) => {
    if (typeof model === 'object') {
      const key = makeModelSelectionKey(model);
      modelProviderMap.set(key, model.provider);
      modelIdMap.set(key, model.id);
    } else {
      const key = makeModelSelectionKey({ id: model, provider: 'ollama' });
      modelProviderMap.set(key, 'ollama');
      modelIdMap.set(key, model);
    }
  });

  selectElements.forEach((sel) => {
    sel.innerHTML = "";
    modelsToShow.forEach((model) => {
      const option = document.createElement("option");
      if (typeof model === 'object') {
        const key = makeModelSelectionKey(model);
        option.value = key;
        option.textContent = formatChatModelLabel(model);
        option.dataset.provider = model.provider;
        if (key === targetSelection) option.selected = true;
      } else {
        const key = makeModelSelectionKey({ id: model, provider: 'ollama' });
        option.value = key;
        option.textContent = formatChatModelLabel({ id: model, provider: 'ollama' });
        option.dataset.provider = 'ollama';
        if (key === targetSelection) option.selected = true;
      }
      sel.appendChild(option);
    });

    sel.value = targetSelection;

    if (!sel.dataset.listenerAdded) {
      sel.addEventListener("change", (e) => {
        setCurrentModel(e.target.value);
        const provider = modelProviderMap.get(e.target.value) || (e.target.value.includes('::') ? e.target.value.split('::')[0] : 'ollama');
        console.log('[loadModels] Selected model:', e.target.value, 'Provider:', provider);
        pingCurrentProvider();
      });
      sel.addEventListener("pointerdown", () => {
        if (!window.isStreaming) loadModels();
      });
      sel.dataset.listenerAdded = 'true';
    }

    // Convert to custom SVG dropdown
    if (typeof makeCustomSelect === 'function') {
      makeCustomSelect(sel);
    }
  });

  setCurrentModel(targetSelection);
  console.log('[loadModels] Populated dropdowns with', modelsToShow.length, 'models, selected:', targetSelection);
}

export async function loadModels() {
  console.log('[loadModels] Starting...');
  try {
    const models = await ipcInvoke("get_models");
    console.log('[loadModels] Received models:', models.length);

    if (models && models.length > 0) {
      localStorage.setItem('cachedModels', JSON.stringify(models));
      populateModelSelectOptions(models);
    }

    pingCurrentProvider();
    return models || [];
  } catch (error) {
    console.error("[loadModels] Failed to load models:", error);
    return [];
  }
}

// ── Provider Status Ping ────────────────────────────
export function getCurrentProviderFromModel() {
  const current = getCurrentModel();
  if (current.includes('::')) {
    return current.split('::')[0];
  }
  return modelProviderMap.get(current) || 'ollama';
}

export async function pingCurrentProvider() {
  const dot = document.getElementById('provider-status-dot');
  if (!dot) return;

  dot.className = 'status-dot yellow'; // checking
  try {
    await ipcInvoke('ping_provider', { provider: getCurrentProviderFromModel() });
    dot.className = 'status-dot green';
  } catch {
    dot.className = 'status-dot red';
  }
}

// ============================================================
// LIGHTWEIGHT INTERNET CONNECTION & SPEED MONITOR
// ============================================================

export const NetworkMonitor = {
  status: 'online', // 'online' | 'slow' | 'offline'
  latencyMs: 0,
  isSlow: false,
  isChecking: false,
  lastCheckTime: 0,
  checkTimer: null,
  lastCloudModelBeforeOffline: null,
  offlineMessageDismissed: false,

  init() {
    if (this._initialized) return;
    if (typeof window === 'undefined' || typeof window.addEventListener !== 'function') return;
    this._initialized = true;
    // Network status must never compete with typing, scrolling, or model
    // selection. Browser events are sufficient for a passive status badge.
    console.log('[NETWORK] Initializing passive network status monitor...');

    // 1. Instant 0ms event listeners from OS network adapter
    window.addEventListener('offline', () => {
      console.warn('[NETWORK] OS reported network disconnected');
      this.handleOffline();
    });

    window.addEventListener('online', () => {
      console.log('[NETWORK] OS reported network reconnected.');
      this.handleOnline(0);
    });

    // 3. Bind UI banner dismiss and action buttons
    const dismissBtn = document.getElementById('network-offline-dismiss-btn');
    if (dismissBtn) {
      dismissBtn.onclick = () => {
        this.hideOfflineBanner();
        this.offlineMessageDismissed = true;
      };
    }

    const actionBtn = document.getElementById('network-offline-action-btn');
    if (actionBtn) {
      actionBtn.onclick = () => {
        this.restorePreviousCloudModel();
      };
    }

    // Do not probe the network or start a heartbeat. Repeated IPC/fetch work
    // was able to overlap rendering and falsely switch models during a chat.
    if (navigator.onLine === false) this.handleOffline();
    else this.handleOnline(0);
  },

  startHeartbeat() {
    if (this.checkTimer) clearInterval(this.checkTimer);
    this.checkTimer = null;
  },

  async checkNetwork(force = false) {
    this.lastCheckTime = Date.now();
    if (typeof navigator.onLine === 'boolean' && !navigator.onLine) this.handleOffline();
    else this.handleOnline(0);
  },

  handleOnline(latencyMs) {
    const wasOffline = (this.status === 'offline');
    this.status = 'online';
    this.latencyMs = latencyMs || 0;
    this.isSlow = false;

    // "if speed nothing to show" -> hide slow/offline indicators completely
    this.hideIndicator();

    this.hideOfflineBanner();
  },

  handleSlow(latencyMs) {
    const wasOffline = (this.status === 'offline');
    this.status = 'slow';
    this.latencyMs = latencyMs || 0;
    this.isSlow = true;

    // Show subtle slow internet badge in header
    this.showSlowIndicator(latencyMs);

    if (wasOffline) this.hideOfflineBanner();
  },

  handleOffline() {
    if (this.status === 'offline') return; // Already in offline state
    this.status = 'offline';
    this.isSlow = false;

    console.warn('[NETWORK] Device is offline. Keeping the current model selection.');
    this.showOfflineIndicator();
    this.hideOfflineBanner();
  },

  async switchToLocalOllamaModel() {
    modelSelect = getModelSelect();
    const currentProvider = getCurrentProviderFromModel();

    // If currently already using Ollama, no need to switch
    if (currentProvider === 'ollama') {
      const activeName = modelSelect?.options[modelSelect?.selectedIndex]?.textContent || getCurrentModel();
      this.showOfflineBanner(`You're offline. Continuing with local model: ${activeName} (Ollama).`);
      return;
    }

    // Save cloud model before switching so we can restore later
    const activeKey = getCurrentModel();
    if (activeKey && currentProvider !== 'ollama') {
      this.lastCloudModelBeforeOffline = activeKey;
      console.log('[NETWORK] Saved previous cloud model before offline:', this.lastCloudModelBeforeOffline);
    }

    // Look for existing Ollama model in modelSelect dropdown
    let ollamaOption = null;
    if (modelSelect && modelSelect.options) {
      for (const opt of modelSelect.options) {
        if (opt.dataset && opt.dataset.provider === 'ollama') {
          ollamaOption = opt;
          break;
        }
      }
    }

    // If found in dropdown, switch immediately!
    if (ollamaOption) {
      this.applyModelSelection(ollamaOption.value, ollamaOption.textContent);
      return;
    }

    // If not in dropdown, check Ollama status and query registry
    try {
      const isOllamaRunning = await ipcInvoke('check_ollama_status');
      if (!isOllamaRunning) {
        this.showOfflineBanner("You're offline. Ollama local server is not running. Please start Ollama to chat offline.");
        return;
      }

      // Refresh models to pick up local Ollama models
      const models = await loadModels();
      const localModels = (models || []).filter(m => (m.provider === 'ollama' || m.provider === 'local'));

      if (localModels.length > 0) {
        const targetModel = localModels[0];
        const key = makeModelSelectionKey(targetModel);
        const label = formatChatModelLabel(targetModel);
        this.applyModelSelection(key, label);
      } else {
        this.showOfflineBanner("You're offline. No Ollama models found installed. Run 'ollama pull llama3' to chat offline.");
      }
    } catch (e) {
      console.error('[NETWORK] Failed to query Ollama models:', e);
      this.showOfflineBanner("You're offline. Could not connect to local Ollama server.");
    }
  },

  applyModelSelection(key, label) {
    if (!key) return;
    setCurrentModel(key);
    this.showOfflineBanner(`You're offline. Switched to local model: ${label || key} (Ollama).`);
    console.log('[NETWORK] Successfully switched to local model:', key);
  },

  handleReconnection() {
    console.log('[NETWORK] Internet restored.');
    const banner = document.getElementById('network-offline-banner');
    const msgEl = document.getElementById('network-offline-message');
    const actionBtn = document.getElementById('network-offline-action-btn');

    if (this.lastCloudModelBeforeOffline) {
      const prevModelKey = this.lastCloudModelBeforeOffline;
      const prevModelName = formatChatModelLabel({ id: prevModelKey.split('::')[1] || prevModelKey, provider: prevModelKey.split('::')[0] });

      if (banner && msgEl) {
        banner.classList.remove('hidden');
        banner.classList.add('restored');
        msgEl.textContent = `Internet restored. Switched back to ${prevModelName}.`;
        if (actionBtn) {
          actionBtn.classList.add('hidden');
        }

        // Auto-restore previous cloud model
        this.restorePreviousCloudModel(true);

        // Auto-fade banner after 4.5 seconds
        setTimeout(() => {
          banner.classList.add('hidden');
          banner.classList.remove('restored');
        }, 4500);
      }
    } else {
      this.hideOfflineBanner();
    }
  },

  restorePreviousCloudModel(silent = false) {
    if (!this.lastCloudModelBeforeOffline) return;
    const targetKey = this.lastCloudModelBeforeOffline;
    this.lastCloudModelBeforeOffline = null;
    modelSelect = getModelSelect();

    if (modelSelect) {
      const exists = Array.from(modelSelect.options).some(o => o.value === targetKey);
      if (exists) {
        setCurrentModel(targetKey);
        if (typeof pingCurrentProvider === 'function') pingCurrentProvider();
        console.log('[NETWORK] Restored previous cloud model:', targetKey);
      }
    }

    if (!silent) {
      this.hideOfflineBanner();
    }
  },

  showSlowIndicator(latencyMs) {
    const indicator = document.getElementById('network-status-indicator');
    const text = document.getElementById('network-status-text');
    if (!indicator || !text) return;

    indicator.className = 'network-status-indicator slow';
    text.textContent = latencyMs ? `Slow Internet (${(latencyMs / 1000).toFixed(1)}s)` : 'Slow Internet';
    indicator.title = `Network connection is slow (~${latencyMs}ms latency). Responses may take longer.`;
  },

  showOfflineIndicator() {
    const indicator = document.getElementById('network-status-indicator');
    const text = document.getElementById('network-status-text');
    if (!indicator || !text) return;

    indicator.className = 'network-status-indicator offline';
    text.textContent = 'Offline';
    indicator.title = 'No internet connection. Switched to local Ollama model.';
  },

  hideIndicator() {
    const indicator = document.getElementById('network-status-indicator');
    if (indicator) {
      indicator.className = 'network-status-indicator hidden';
    }
  },

  showOfflineBanner(message) {
    const banner = document.getElementById('network-offline-banner');
    const msgEl = document.getElementById('network-offline-message');
    if (!banner || !msgEl) return;

    msgEl.textContent = message;
    banner.classList.remove('hidden', 'restored');
  },

  hideOfflineBanner() {
    const banner = document.getElementById('network-offline-banner');
    if (banner) {
      banner.classList.add('hidden');
      banner.classList.remove('restored');
    }
  }
};

// Automatic startup binding for NetworkMonitor
if (typeof document !== 'undefined' && typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => NetworkMonitor.init(), { once: true });
  } else {
    setTimeout(() => NetworkMonitor.init(), 100);
  }
}

export function initModelRegistry(deps = {}) {
  if (typeof deps.setCurrentModel === 'function') {
    currentModelSyncCallback = deps.setCurrentModel;
  }
  if (deps.getCurrentModel) {
    currentModel = deps.getCurrentModel() || currentModel;
  }

  // Expose on window
  window.loadModels = loadModels;
  window.pingCurrentProvider = pingCurrentProvider;
  window.getCurrentProviderFromModel = getCurrentProviderFromModel;
  window.NetworkMonitor = NetworkMonitor;
  window.formatChatModelLabel = formatChatModelLabel;
  window.getCurrentModel = getCurrentModel;
  window.setCurrentModel = setCurrentModel;
  window.getActiveModelSelection = getActiveModelSelection;
  window.resolveSelectedModelId = resolveSelectedModelId;
  window.makeModelSelectionKey = makeModelSelectionKey;
  window.populateModelSelectOptions = populateModelSelectOptions;
}
