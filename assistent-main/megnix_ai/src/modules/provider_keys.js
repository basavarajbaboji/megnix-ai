/**
 * Provider API Keys & Model Setup Modal Module
 * Handles API key storage/deletion, custom endpoint configuration,
 * capability detection, and connected provider badges.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[PROVIDER_KEYS] Tauri invoke is not available'));
};

const showToast = (msg, type = 'info') => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  } else {
    console.log(`[TOAST ${type}] ${msg}`);
  }
};

export const providerIcons = {
  ollama: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Ollama</title><path d="M16.361 10.26a.894.894 0 0 0-.558.47l-.072.148.001.207c0 .193.004.217.059.353.076.193.152.312.291.448.24.238.51.3.872.205a.86.86 0 0 0 .517-.436.752.752 0 0 0 .08-.498c-.064-.453-.33-.782-.724-.897a1.06 1.06 0 0 0-.466 0zm-9.203.005c-.305.096-.533.32-.65.639a1.187 1.187 0 0 0-.06.52c.057.309.31.59.598.667.362.095.632.033.872-.205.14-.136.215-.255.291-.448.055-.136.059-.16.059-.353l.001-.207-.072-.148a.894.894 0 0 0-.565-.472 1.02 1.02 0 0 0-.474.007Zm4.184 2c-.131.071-.223.25-.195.383.031.143.157.288.353.407.105.063.112.072.117.136.004.038-.01.146-.029.243-.02.094-.036.194-.036.222.002.074.07.195.143.253.064.052.076.054.255.059.164.005.198.001.264-.03.169-.082.212-.234.15-.525-.052-.243-.042-.28.087-.355.137-.08.281-.219.324-.314a.365.365 0 0 0-.175-.48.394.394 0 0 0-.181-.033c-.126 0-.207.03-.355.124l-.085.053-.053-.032c-.219-.13-.259-.145-.391-.143a.396.396 0 0 0-.193.032zm.39-2.195c-.373.036-.475.05-.654.086-.291.06-.68.195-.951.328-.94.46-1.589 1.226-1.787 2.114-.04.176-.045.234-.045.53 0 .294.005.357.043.524.264 1.16 1.332 2.017 2.714 2.173.3.033 1.596.033 1.896 0 1.11-.125 2.064-.727 2.493-1.571.114-.226.169-.372.22-.602.039-.167.044-.23.044-.523 0-.297-.005-.355-.045-.531-.288-1.29-1.539-2.304-3.072-2.497a6.873 6.873 0 0 0-.855-.031zm.645.937a3.283 3.283 0 0 1 1.44.514c.223.148.537.458.671.662.166.251.26.508.303.82.02.143.01.251-.043.482-.08.345-.332.705-.672.957a3.115 3.115 0 0 1-.689.348c-.382.122-.632.144-1.525.138-.582-.006-.686-.01-.853-.042-.57-.107-1.022-.334-1.35-.68-.264-.28-.385-.535-.45-.946-.03-.192.025-.509.137-.776.136-.326.488-.73.836-.963.403-.269.934-.46 1.422-.512.187-.02.586-.02.773-.002zm-5.503-11a1.653 1.653 0 0 0-.683.298C5.617.74 5.173 1.666 4.985 2.819c-.07.436-.119 1.04-.119 1.503 0 .544.064 1.24.155 1.721.02.107.031.202.023.208a8.12 8.12 0 0 1-.187.152 5.324 5.324 0 0 0-.949 1.02 5.49 5.49 0 0 0-.94 2.339 6.625 6.625 0 0 0-.023 1.357c.091.78.325 1.438.727 2.04l.13.195-.037.064c-.269.452-.498 1.105-.605 1.732-.084.496-.095.629-.095 1.294 0 .67.009.803.088 1.266.095.555.288 1.143.503 1.534.071.128.243.393.264.407.007.003-.014.067-.046.141a7.405 7.405 0 0 0-.548 1.873c-.062.417-.071.552-.071.991 0 .56.031.832.148 1.279L3.42 24h1.478l-.05-.091c-.297-.552-.325-1.575-.068-2.597.117-.472.25-.819.498-1.296l.148-.29v-.177c0-.165-.003-.184-.057-.293a.915.915 0 0 0-.194-.25 1.74 1.74 0 0 1-.385-.543c-.424-.92-.506-2.286-.208-3.451.124-.486.329-.918.544-1.154a.787.787 0 0 0 .223-.531c0-.195-.07-.355-.224-.522a3.136 3.136 0 0 1-.817-1.729c-.14-.96.114-2.005.69-2.834.563-.814 1.353-1.336 2.237-1.475.199-.033.57-.028.776.01.226.04.367.028.512-.041.179-.085.268-.19.374-.431.093-.215.165-.333.36-.576.234-.29.46-.489.822-.729.413-.27.884-.467 1.352-.561.17-.035.25-.04.569-.04.319 0 .398.005.569.04a4.07 4.07 0 0 1 1.914.997c.117.109.398.457.488.602.034.057.095.177.132.267.105.241.195.346.374.43.14.068.286.082.503.045.343-.058.607-.053.943.016 1.144.23 2.14 1.173 2.581 2.437.385 1.108.276 2.267-.296 3.153-.097.15-.193.27-.333.419-.301.322-.301.722-.001 1.053.493.539.801 1.866.708 3.036-.062.772-.26 1.463-.533 1.854a2.096 2.096 0 0 1-.224.258.916.916 0 0 0-.194.25c-.054.109-.057.128-.057.293v.178l.148.29c.248.476.38.823.498 1.295.253 1.008.231 2.01-.059 2.581a.845.845 0 0 0-.044.098c0 .006.329.009.732.009h.73l.02-.074.036-.134c.019-.076.057-.3.088-.516.029-.217.029-1.016 0-1.258-.11-.875-.295-1.57-.597-2.226-.032-.074-.053-.138-.046-.141.008-.005.057-.074.108-.152.376-.569.607-1.284.724-2.228.031-.26.031-1.378 0-1.628-.083-.645-.182-1.082-.348-1.525a6.083 6.083 0 0 0-.329-.7l-.038-.064.131-.194c.402-.604.636-1.262.727-2.04a6.625 6.625 0 0 0-.024-1.358 5.512 5.512 0 0 0-.939-2.339 5.325 5.325 0 0 0-.95-1.02 8.097 8.097 0 0 1-.186-.152.692.692 0 0 1 .023-.208c.208-1.087.201-2.443-.017-3.503-.19-.924-.535-1.658-.98-2.082-.354-.338-.716-.482-1.15-.455-.996.059-1.8 1.205-2.116 3.01a6.805 6.805 0 0 0-.097.726c0 .036-.007.066-.015.066a.96.96 0 0 1-.149-.078A4.857 4.857 0 0 0 12 3.03c-.832 0-1.687.243-2.456.698a.958.958 0 0 1-.148.078c-.008 0-.015-.03-.015-.066a6.71 6.71 0 0 0-.097-.725C8.997 1.392 8.337.319 7.46.048a2.096 2.096 0 0 0-.585-.041Zm.293 1.402c.248.197.523.759.682 1.388.03.113.06.244.069.292.007.047.026.152.041.233.067.365.098.76.102 1.24l.002.475-.12.175-.118.178h-.278c-.324 0-.646.041-.954.124l-.238.06c-.033.007-.038-.003-.057-.144a8.438 8.438 0 0 1 .016-2.323c.124-.788.413-1.501.696-1.711.067-.05.079-.049.157.013zm9.825-.012c.17.126.358.46.498.888.28.854.36 2.028.212 3.145-.019.14-.024.151-.057.144l-.238-.06a3.693 3.693 0 0 0-.954-.124h-.278l-.119-.178-.119-.175.002-.474c.004-.669.066-1.19.214-1.772.157-.623.434-1.185.68-1.382.078-.062.09-.063.159-.012z"/></svg>`,
  openai: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>OpenAI</title><path d="M21.35 11.107a9.324 9.324 0 0 0-1.571-3.328 10.274 10.274 0 0 0-3.37-3.37 9.324 9.324 0 0 0-3.328-1.571 8.814 8.814 0 0 0-1.127-.086c-.391 0-.783.029-1.127.086a9.324 9.324 0 0 0-3.328 1.571 10.274 10.274 0 0 0-3.37 3.37 9.324 9.324 0 0 0-1.571 3.328 8.814 8.814 0 0 0-.086 1.127c0 .391.029.783.086 1.127a9.324 9.324 0 0 0 1.571 3.328 10.274 10.274 0 0 0 3.37 3.37 9.324 9.324 0 0 0 3.328 1.571c.344.057.736.086 1.127.086.391 0 .783-.029 1.127-.086a9.324 9.324 0 0 0 3.328-1.571 10.274 10.274 0 0 0 3.37-3.37 9.324 9.324 0 0 0 1.571-3.328c.057-.344.086-.736.086-1.127 0-.391-.029-.783-.086-1.127zM12 18.067a6.067 6.067 0 1 1 0-12.134 6.067 6.067 0 0 1 0 12.134z"/></svg>`,
  anthropic: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Anthropic</title><path d="M17.3041 3.541h-3.6718l6.696 16.918H24Zm-10.6082 0L0 20.459h3.7442l1.3693-3.5527h7.0052l1.3693 3.5527H17.23Z"/></svg>`,
  gemini: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Google Gemini</title><path d="M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93-2.19-.96-3.81-2.58t-2.55-3.81Q12 2.49 12 0q0 2.49-.93 4.68-.96 2.19-2.58 3.81t-3.81 2.55Q2.49 12 0 12q2.49 0 4.68.93 2.19.96 3.81 2.58t2.55 3.81z"/></svg>`,
  mistral: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Mistral AI</title><path d="M17.143 3.429v3.428h-3.429v3.429h-3.428V6.857H6.857V3.43H3.43v13.714h3.428v-3.428h3.429v-3.429h3.428v3.429h3.429v3.428h3.428V3.43z"/></svg>`,
  elevenlabs: `<span aria-label="ElevenLabs">11</span>`,
  custom: `<svg role="img" viewBox="0 0 24 24" xmlns="http://www.w3.org/2000/svg"><title>Custom Endpoint</title><path d="M12 2C6.477 2 2 6.477 2 12s4.477 10 10 10 10-4.477 10-10S17.523 2 12 2zm1 15h-2v-6h2v6zm0-8h-2V7h2v2z"/></svg>`
};

export const providerNames = {
  ollama: 'Ollama (Local)',
  openai: 'OpenAI',
  anthropic: 'Anthropic (Claude)',
  gemini: 'Google Gemini',
  mistral: 'Mistral AI',
  elevenlabs: 'ElevenLabs',
  custom: 'Custom Endpoint'
};

let currentDeps = {};

export function hasModelCapability(model, capability) {
  return Array.isArray(model?.capabilities) && model.capabilities.includes(capability);
}

export function isChatModel(model) {
  if (!Array.isArray(model?.capabilities) || model.capabilities.length === 0) return false;
  return hasModelCapability(model, 'chat');
}

export function isSpeechModel(model) {
  return hasModelCapability(model, 'speech_synthesis') || hasModelCapability(model, 'speech_recognition');
}

// Populate model dropdown for manual selection from live detected registry
export async function populateManualModelDropdown() {
  const manualModelSelect = document.getElementById('manual-model-select');
  const newApiProviderSelect = document.getElementById('new-api-provider');
  if (!manualModelSelect) return;

  const selectedProvider = newApiProviderSelect?.value || '';

  if (!selectedProvider) {
    manualModelSelect.innerHTML = '<option value="">Select a provider first...</option>';
    return;
  }

  manualModelSelect.innerHTML = '';
  const loadingOpt = document.createElement('option');
  loadingOpt.value = '';
  loadingOpt.textContent = 'Detecting models...';
  manualModelSelect.appendChild(loadingOpt);

  let models = [];
  try {
    const detected = await ipcInvoke('get_models');
    models = detected
      .filter((m) => m && m.provider === selectedProvider && isChatModel(m))
      .map((m) => ({
        id: m.id,
        name: selectedProvider === 'ollama' ? m.id : (m.display_name || `${m.id} cloud`)
      }));
  } catch (e) {
    console.error('[API] Model detection failed:', e);
  }

  manualModelSelect.innerHTML = '';

  if (models.length === 0) {
    manualModelSelect.innerHTML = `<option value="">No detected models for ${providerNames[selectedProvider] || selectedProvider}</option>`;
    return;
  }

  const defaultOpt = document.createElement('option');
  defaultOpt.value = '';
  defaultOpt.textContent = 'Select a model...';
  manualModelSelect.appendChild(defaultOpt);

  models.forEach((m) => {
    const opt = document.createElement('option');
    opt.value = m.id;
    opt.textContent = m.name;
    opt.dataset.provider = selectedProvider;
    manualModelSelect.appendChild(opt);
  });

  console.log('[API] Loaded', models.length, 'detected models for', selectedProvider);
}

// Check Ollama status (auto-detection)
export async function checkOllamaStatus() {
  try {
    const isRunning = await ipcInvoke('check_ollama_status');
    console.log('[API] Ollama status:', isRunning ? 'Connected' : 'Not running');
    return isRunning;
  } catch (e) {
    console.log('[API] Ollama check failed:', e);
    return false;
  }
}

// Render connected providers list
export async function renderConnectedProviders() {
  const connectedProvidersList = document.getElementById('connected-providers-list');
  if (!connectedProvidersList) return;

  try {
    const [configuredProviders, ollamaRunning, chatgptStatus] = await Promise.all([
      ipcInvoke('get_configured_providers'),
      checkOllamaStatus(),
      ipcInvoke('get_chatgpt_status').catch(() => ({ connected: false, isOAuth: false }))
    ]);

    console.log('[API] Configured:', configuredProviders, 'Ollama:', ollamaRunning);

    connectedProvidersList.innerHTML = '';

    if (ollamaRunning) {
      const ollamaItem = document.createElement('div');
      ollamaItem.className = 'connected-provider-item ollama';
      ollamaItem.innerHTML = `
        <span class="provider-icon">${providerIcons.ollama}</span>
        <div class="provider-info">
          <span class="provider-name">${providerNames.ollama}</span>
          <div class="provider-status auto-detected">
            <span class="status-dot"></span>
            <span class="status-text">Connected (Auto-detected)</span>
          </div>
        </div>
      `;
      connectedProvidersList.appendChild(ollamaItem);
    }

    for (const provider of configuredProviders) {
      if (provider === 'ollama') continue;

      const isChatGptOAuth = provider === 'openai' && chatgptStatus && chatgptStatus.isOAuth;
      const displayName = isChatGptOAuth ? 'ChatGPT (OpenAI)' : (providerNames[provider] || provider);
      const statusText = isChatGptOAuth
        ? `Connected (${chatgptStatus.email || 'ChatGPT Subscription'})`
        : 'Connected';

      const item = document.createElement('div');
      item.className = 'connected-provider-item';
      item.innerHTML = `
        <span class="provider-icon">${providerIcons[provider] || '🔑'}</span>
        <div class="provider-info">
          <span class="provider-name">${displayName}</span>
          <div class="provider-status">
            <span class="status-dot"></span>
            <span class="status-text">${statusText}</span>
          </div>
        </div>
        <button class="remove-provider-btn" data-provider="${provider}" title="Remove">✕</button>
      `;
      connectedProvidersList.appendChild(item);
    }

    if (!ollamaRunning && configuredProviders.filter((p) => p !== 'ollama').length === 0) {
      connectedProvidersList.innerHTML = '<div class="no-providers-msg">No APIs configured yet</div>';
    }

    connectedProvidersList.querySelectorAll('.remove-provider-btn').forEach((btn) => {
      btn.onclick = async () => {
        const provider = btn.dataset.provider;
        const confirmed = typeof window.showCustomConfirmModal === 'function'
          ? await window.showCustomConfirmModal('Remove API Key', `Remove ${providerNames[provider] || provider} API key?`, 'Remove')
          : await confirm(`Remove ${providerNames[provider] || provider} API key?`);
        if (confirmed) {
          try {
            await ipcInvoke('delete_provider_key', { provider });

            const configuredModels = JSON.parse(localStorage.getItem('configuredModels') || '{}');
            delete configuredModels[provider];
            localStorage.setItem('configuredModels', JSON.stringify(configuredModels));
            localStorage.removeItem('cachedModels');

            showToast(`Removed ${providerNames[provider] || provider}`);
            await renderConnectedProviders();
            if (currentDeps.loadModels) {
              await currentDeps.loadModels();
            } else if (typeof window.loadModels === 'function') {
              await window.loadModels();
            }
          } catch (e) {
            console.error('[API] Failed to remove:', e);
            showToast('Failed to remove API key', 'error');
          }
        }
      };
    });
  } catch (e) {
    console.error('[API] Failed to render providers:', e);
    connectedProvidersList.innerHTML = '<div class="no-providers-msg">Error loading providers</div>';
  }
}

// Initialize Provider Keys modal and events
export function initProviderKeys(deps = {}) {
  currentDeps = deps;

  // Make globals available for legacy handlers
  if (typeof window !== 'undefined') {
    window.providerIcons = providerIcons;
    window.providerNames = providerNames;
    window.hasModelCapability = hasModelCapability;
    window.isChatModel = isChatModel;
    window.isSpeechModel = isSpeechModel;
    window.populateManualModelDropdown = populateManualModelDropdown;
    window.checkOllamaStatus = checkOllamaStatus;
    window.renderConnectedProviders = renderConnectedProviders;
  }

  function bindProviderKeysUI() {
    const newApiProviderSelect = document.getElementById('new-api-provider');
    const customEndpointGroup = document.getElementById('custom-endpoint-group');
    const customEndpointInput = document.getElementById('custom-endpoint');
    const newApiKeyInput = document.getElementById('new-api-key');
    const apiInputFields = document.getElementById('api-input-fields');
    const addApiToggleBtn = document.getElementById('add-api-toggle-btn');
    const apiAddForm = document.getElementById('api-add-form');
    const saveApiBtn = document.getElementById('save-api-btn');
    const apiLoadingOverlay = document.getElementById('api-loading-overlay');
    const apiLoadingText = document.getElementById('api-loading-text');

    // Handle Provider Card selection inside the grid
    document.querySelectorAll('.provider-card').forEach((card) => {
      card.addEventListener('click', () => {
        document.querySelectorAll('.provider-card').forEach((c) => c.classList.remove('selected'));
        card.classList.add('selected');

        const provider = card.dataset.provider;
        if (newApiProviderSelect) {
          newApiProviderSelect.value = provider;
        }

        const showEndpoint = provider === 'custom' || provider === 'ollama';
        if (customEndpointGroup) {
          customEndpointGroup.style.display = showEndpoint ? 'block' : 'none';
          if (customEndpointInput) {
            customEndpointInput.placeholder = provider === 'ollama' ? 'http://127.0.0.1:11434 (default)' : 'https://api.example.com/v1';
          }
        }

        if (provider === 'ollama') {
          if (newApiKeyInput) {
            newApiKeyInput.value = 'ollama';
            newApiKeyInput.placeholder = 'Optional API key / token (leave "ollama" for keyless)';
          }
        } else {
          if (newApiKeyInput) {
            if (newApiKeyInput.value === 'ollama') newApiKeyInput.value = '';
            newApiKeyInput.placeholder = 'Enter API key...';
          }
        }

        const oauthSection = document.getElementById('openai-oauth-section');
        if (oauthSection) {
          oauthSection.style.display = provider === 'openai' ? 'block' : 'none';
        }

        if (apiInputFields) {
          apiInputFields.style.display = 'block';
        }
      });
    });

    // Toggle Add API form visibility
    if (addApiToggleBtn && apiAddForm) {
      addApiToggleBtn.onclick = () => {
        apiAddForm.classList.toggle('active');
        const span = addApiToggleBtn.querySelector('span');
        if (span) {
          span.textContent = apiAddForm.classList.contains('active') ? '−' : '+';
        }

        if (!apiAddForm.classList.contains('active')) {
          document.querySelectorAll('.provider-card').forEach((c) => c.classList.remove('selected'));
          if (newApiProviderSelect) newApiProviderSelect.value = '';
          if (apiInputFields) apiInputFields.style.display = 'none';
          if (newApiKeyInput) newApiKeyInput.value = '';
          if (customEndpointInput) customEndpointInput.value = '';
          if (customEndpointGroup) customEndpointGroup.style.display = 'none';
          const oauthSection = document.getElementById('openai-oauth-section');
          if (oauthSection) oauthSection.style.display = 'none';
        }
      };
    }

    // Handle Sign in with ChatGPT (OAuth / Plan-based)
    const chatgptOAuthBtn = document.getElementById('chatgpt-oauth-login-btn');
    if (chatgptOAuthBtn) {
      chatgptOAuthBtn.onclick = async () => {
        if (apiInputFields) apiInputFields.style.display = 'none';
        if (apiLoadingOverlay) apiLoadingOverlay.style.display = 'flex';
        if (apiLoadingText) apiLoadingText.textContent = 'Waiting for ChatGPT browser authorization...';

        try {
          const res = await ipcInvoke('connect_chatgpt_account');
          showToast(`Signed in to ChatGPT (${res.email || res.displayName || 'Connected'})`);
          if (apiAddForm) apiAddForm.classList.remove('active');
          await renderConnectedProviders();
          if (currentDeps.loadModels) {
            await currentDeps.loadModels();
          } else if (typeof window.loadModels === 'function') {
            await window.loadModels();
          }
        } catch (err) {
          console.error('[OPENAI_OAUTH] Failed:', err);
          const errStr = String(err);
          if (errStr.includes('OPENAI_OAUTH_CLIENT_ID') || errStr.includes('Client ID not configured')) {
            const manualId = prompt('OpenAI OAuth Client ID is not configured in .env.\nEnter your Client ID from auth.openai.com:');
            if (manualId && manualId.trim()) {
              try {
                if (apiLoadingText) apiLoadingText.textContent = 'Retrying with provided Client ID...';
                const retryRes = await ipcInvoke('connect_chatgpt_account', { customClientId: manualId.trim() });
                showToast(`Signed in to ChatGPT (${retryRes.email || retryRes.displayName || 'Connected'})`);
                if (apiAddForm) apiAddForm.classList.remove('active');
                await renderConnectedProviders();
                if (currentDeps.loadModels) {
                  await currentDeps.loadModels();
                } else if (typeof window.loadModels === 'function') {
                  await window.loadModels();
                }
                return;
              } catch (retryErr) {
                showToast(`Connection failed: ${retryErr}`, 'error');
              }
            }
          } else {
            showToast(`Sign-in failed: ${err}`, 'error');
          }
        } finally {
          if (apiLoadingOverlay) apiLoadingOverlay.style.display = 'none';
          if (apiInputFields) apiInputFields.style.display = 'block';
        }
      };
    }

    // Save new API key with selected model
    if (saveApiBtn) {
      let isSaving = false;

      saveApiBtn.onclick = async () => {
        if (isSaving) return;
        isSaving = true;

        const apiKey = newApiKeyInput?.value.trim() || '';
        const provider = newApiProviderSelect?.value || '';
        const customEndpoint = customEndpointInput?.value.trim() || '';

        if (!apiKey) {
          showToast('Please enter an API key', 'error');
          isSaving = false;
          return;
        }

        if (!provider) {
          showToast('Please select a provider', 'error');
          isSaving = false;
          return;
        }

        if (provider === 'custom' && !customEndpoint) {
          showToast('Please enter a custom endpoint URL', 'error');
          isSaving = false;
          return;
        }

        if (apiInputFields) apiInputFields.style.display = 'none';
        if (apiLoadingOverlay) apiLoadingOverlay.style.display = 'flex';
        if (apiLoadingText) apiLoadingText.textContent = 'Validating credentials & discovering models...';

        try {
          await ipcInvoke('save_provider_key', {
            provider,
            apiKey,
            customEndpoint: customEndpoint || null
          });

          const models = await ipcInvoke('get_models');
          const providerModels = models.filter((m) => m.provider === provider);
          const providerChatModels = providerModels.filter(isChatModel);

          if (providerModels.length === 0) {
            showToast('API key saved but no models found. Check if key is valid.', 'warning');
            const configuredModels = JSON.parse(localStorage.getItem('configuredModels') || '{}');
            delete configuredModels[provider];
            localStorage.setItem('configuredModels', JSON.stringify(configuredModels));
          } else if (providerChatModels.length === 0) {
            const voiceModelCount = providerModels.filter(isSpeechModel).length;
            const message = voiceModelCount > 0
              ? `Saved ${providerNames[provider] || provider}; ${voiceModelCount} voice model(s) available in Voice Settings.`
              : `Saved ${providerNames[provider] || provider}, but no chat models were found.`;
            showToast(message);
          } else {
            const modelToStore = providerChatModels[0];
            const configuredModels = JSON.parse(localStorage.getItem('configuredModels') || '{}');
            configuredModels[provider] = {
              modelId: modelToStore.id,
              modelName: modelToStore.display_name || modelToStore.id
            };
            localStorage.setItem('configuredModels', JSON.stringify(configuredModels));
            console.log('[API] Stored configured model:', provider, modelToStore.id);
            showToast(`Saved ${providerNames[provider] || provider} with ${modelToStore.display_name}!`);
          }

          if (newApiKeyInput) newApiKeyInput.value = '';
          if (newApiProviderSelect) newApiProviderSelect.value = '';
          if (customEndpointInput) customEndpointInput.value = '';
          if (customEndpointGroup) customEndpointGroup.style.display = 'none';
          const oauthSection = document.getElementById('openai-oauth-section');
          if (oauthSection) oauthSection.style.display = 'none';
          document.querySelectorAll('.provider-card').forEach((c) => c.classList.remove('selected'));
          if (apiAddForm) apiAddForm.classList.remove('active');
          if (addApiToggleBtn) {
            const span = addApiToggleBtn.querySelector('span');
            if (span) span.textContent = '+';
          }

          await renderConnectedProviders();
          if (currentDeps.loadModels) await currentDeps.loadModels();
          if (currentDeps.loadVoiceSettings) await currentDeps.loadVoiceSettings({ force: true, silent: true });

          if (typeof currentDeps.makeCustomSelect === 'function') {
            const modelSelect = document.getElementById('model-select');
            const ttsEngineSelectEl = document.getElementById('tts-engine-select');
            const sttEngineSelectEl = document.getElementById('stt-engine-select');
            if (modelSelect) currentDeps.makeCustomSelect(modelSelect);
            if (ttsEngineSelectEl) currentDeps.makeCustomSelect(ttsEngineSelectEl);
            if (sttEngineSelectEl) currentDeps.makeCustomSelect(sttEngineSelectEl);
          }
        } catch (e) {
          console.error('[API] Failed to save:', e);
          showToast('Failed to save API key: ' + e, 'error');
        } finally {
          if (apiLoadingOverlay) apiLoadingOverlay.style.display = 'none';
          isSaving = false;
        }
      };
    }

    // Load API settings when panel opens
    const apiSubmenuEl = document.getElementById('api-submenu');
    if (apiSubmenuEl) {
      const observer = new MutationObserver(() => {
        if (apiSubmenuEl.classList.contains('active')) {
          renderConnectedProviders();
        }
      });
      observer.observe(apiSubmenuEl, { attributes: true, attributeFilter: ['class'] });
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bindProviderKeysUI);
  } else {
    bindProviderKeysUI();
  }
}
