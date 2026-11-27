/**
 * Voice & Audio Settings Module
 * Handles TTS engine selection (Piper, Edge, Cloud providers), STT configuration,
 * voice selection dropdowns, speed sliders, and voice preview tests.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error(`[VOICE] Tauri invoke is not available for ${args[0] || 'call'}`));
};
const getCurrentTtsEngine = () => {
  if (typeof window.getCurrentTtsEngine === 'function') {
    const val = window.getCurrentTtsEngine();
    if (val) return val;
  }
  return ttsEngineSelectEl?.value || currentTTSEngine || localStorage.getItem('ttsEngine') || 'windows';
};
const speakWithActiveTtsEngine = (...args) => (typeof window.speakWithActiveTtsEngine === 'function' ? window.speakWithActiveTtsEngine(...args) : null);
const isSystemSttEngine = (engine) => (typeof window.isSystemSttEngine === 'function' ? window.isSystemSttEngine(engine) : (engine === 'windows-wvs'));
const startSystemSpeechRecognition = () => (typeof window.startSystemSpeechRecognition === 'function' ? window.startSystemSpeechRecognition() : null);
const stopSystemSpeechRecognition = () => (typeof window.stopSystemSpeechRecognition === 'function' ? window.stopSystemSpeechRecognition() : null);
const makeCustomSelect = (el) => (typeof window.makeCustomSelect === 'function' ? window.makeCustomSelect(el) : null);
const loadVoices = () => (typeof window.loadVoices === 'function' ? window.loadVoices() : Promise.resolve([]));

const ttsEngineSelectEl = document.getElementById('tts-engine-select');
const universalVoiceSelect = document.getElementById('universal-voice-select') || document.getElementById('piper-voice-select');
const piperVoiceSelect = universalVoiceSelect;
const windowsVoiceSelect = universalVoiceSelect;
const webVoiceSelect = universalVoiceSelect;
const piperVoiceGroup = document.getElementById('universal-voice-group');
const windowsVoiceGroup = document.getElementById('universal-voice-group');
const webVoiceGroup = document.getElementById('universal-voice-group');
const customTtsGroup = document.getElementById('custom-tts-group');
const customTtsVoiceSelect = document.getElementById('custom-tts-voice-select');
const customTtsBackendHint = document.getElementById('custom-tts-backend-hint');
const ttsSpeedSlider = document.getElementById('tts-speed-slider');
const ttsSpeedValue = document.getElementById('tts-speed-value');
const testVoiceBtn = document.getElementById('test-voice-btn');
const voiceStatusEl = document.getElementById('voice-status');
const sttEngineSelectEl = document.getElementById('stt-engine-select');
const refreshCloudVoicesBtn = document.getElementById('refresh-cloud-voices-btn');
let activeSttEngine = localStorage.getItem('sttEngine') || 'windows-wvs';
let currentTTSEngine = localStorage.getItem('ttsEngine') || 'windows';
let ttsSettingsLoaded = false;
window.currentTTSEngine = currentTTSEngine;
window.ttsSettingsLoaded = ttsSettingsLoaded;

function setCurrentTTSEngine(engine) {
  currentTTSEngine = engine;
  window.currentTTSEngine = engine;
}

function setTTSSettingsLoaded(loaded) {
  ttsSettingsLoaded = Boolean(loaded);
  window.ttsSettingsLoaded = Boolean(loaded);
}

let systemSttRestartTimer = null;
let systemSttManualStop = false;

refreshCloudVoicesBtn?.addEventListener('click', async () => {
  const engine = ttsEngineSelectEl?.value || '';
  if (!engine.includes('/')) return;
  const [provider, modelId] = engine.split('/', 2);
  try {
    refreshCloudVoicesBtn.disabled = true;
    const voices = await ipcInvoke('fetch_tts_voices', { provider, modelId, forceRefresh: true });
    const select = document.getElementById('cloud-voice-select');
    if (select) {
      select.innerHTML = '';
      voices.forEach(voice => select.add(new Option(formatCloudVoiceName(voice), voice)));
      if (typeof makeCustomSelect === 'function') makeCustomSelect(select);
    }
    showVoiceStatus('Cloud voices refreshed', 'success');
  } catch (error) {
    console.warn('[VOICE] Cloud voice refresh failed:', error);
    showVoiceStatus('Could not refresh cloud voices', 'error');
  } finally {
    refreshCloudVoicesBtn.disabled = false;
  }
});

function formatSttEngineLabel(engine) {
  if (!engine) return 'STT Engine';

  const name = engine.name || '';
  const displayName = engine.display_name || name;

  if (name.includes('/')) {
    const parts = name.split('/');
    const provider = parts[0];
    const modelName = parts[1];

    // Clean name
    let cleanName = modelName
      .replace(/-stt/gi, '')
      .replace(/-preview/gi, ' (Preview)')
      .replace(/-latest/gi, ' (Latest)');

    // Title case/Capitalize parts nicely
    cleanName = cleanName.split('-').map(word => {
      if (word.toLowerCase() === 'gpt') return 'GPT';
      if (word.toLowerCase() === 'stt') return 'STT';
      return word.charAt(0).toUpperCase() + word.slice(1);
    }).join(' ');

    return `${cleanName} (Cloud STT)`;
  }

  // Format local/system/cloud engines nicely
  if (name === 'windows-wvs') {
    return 'Windows System STT';
  } else if (name === 'whisper-api') {
    return 'Whisper Cloud';
  } else if (name === 'piper-stt' || name.includes('piper')) {
    return 'Piper Local STT';
  } else if (name === 'whisper-local' || name === 'whisper-tiny' || name === 'whisper-base' || name === 'whisper') {
    return 'Whisper Local (Offline STT)';
  }

  const kind = engine.kind ? ` (${String(engine.kind).replace('CloudAPI', 'Cloud API')})` : '';
  return `${displayName}${kind}`;
}

async function populateSttEngines(selectedEngine, enginesData) {
  if (!sttEngineSelectEl) return;
  try {
    let result = enginesData || voiceStateCache.sttEngines;
    if (!result) {
      result = await ipcInvoke('list_stt_engines');
      voiceStateCache.sttEngines = result;
    }
    const engines = Array.isArray(result?.engines) ? result.engines : [];
    if (engines.length === 0) return;

    // DOM Diff Check: avoid destroying options & custom select if options keys haven't changed
    const currentKeys = Array.from(sttEngineSelectEl.options).map(o => o.value).join(',');
    const newKeys = engines.map(e => e.name).join(',');

    if (currentKeys !== newKeys) {
      sttEngineSelectEl.innerHTML = '';
      engines
        .slice()
        .sort((a, b) => (a.display_name || a.name).localeCompare(b.display_name || b.name))
        .forEach(engine => {
          const opt = document.createElement('option');
          opt.value = engine.name;
          opt.textContent = formatSttEngineLabel(engine);
          if (engine.description) opt.title = engine.description;
          sttEngineSelectEl.appendChild(opt);
        });

      // Convert to custom SVG dropdown only when options DOM structure changes
      makeCustomSelect(sttEngineSelectEl);
    }

    const availableNames = new Set(engines.map(engine => engine.name));
    let nextEngine = selectedEngine || result.active || activeSttEngine || 'windows-wvs';
    if (!availableNames.has(nextEngine)) {
      nextEngine = availableNames.has(result.active) ? result.active : (engines[0]?.name || 'windows-wvs');
    }

    if (sttEngineSelectEl.value !== nextEngine) {
      sttEngineSelectEl.value = nextEngine;
      sttEngineSelectEl.dispatchEvent(new Event('change', { bubbles: true }));
    } else {
      const wrapper = sttEngineSelectEl.closest('.custom-select-wrapper');
      if (wrapper) {
        wrapper.dispatchEvent(new Event('options-updated'));
      }
    }

    activeSttEngine = sttEngineSelectEl.value || 'windows-wvs';
    localStorage.setItem('sttEngine', activeSttEngine);
    updateWhisperSettingsVisibility(activeSttEngine, voiceStateCache.localSttModels);
  } catch (e) {
    console.warn('[VOICE] Failed to list STT engines:', e);
  }
}

function updateActiveSttEngine(engine) {
  activeSttEngine = engine || 'windows-wvs';
  localStorage.setItem('sttEngine', activeSttEngine);

  if (isSystemSttEngine(activeSttEngine)) {
    startSystemSpeechRecognition();
  } else {
    stopSystemSpeechRecognition();
  }
}

function formatTtsEngineLabel(name, id) {
  if (id.includes('/')) {
    const parts = id.split('/');
    const provider = parts[0];
    const modelName = parts[1];

    // Clean name
    let cleanName = modelName
      .replace(/-tts/gi, '')
      .replace(/-preview/gi, ' (Preview)')
      .replace(/-latest/gi, ' (Latest)');

    // Title case/Capitalize parts nicely
    cleanName = cleanName.split('-').map(word => {
      if (word.toLowerCase() === 'gpt') return 'GPT';
      if (word.toLowerCase() === 'tts') return 'TTS';
      return word.charAt(0).toUpperCase() + word.slice(1);
    }).join(' ');

    return `${cleanName} (Cloud TTS)`;
  }
  return name;
}

function formatCloudVoiceName(voice) {
  return String(voice || '').split('::', 2)[1] || voice;
}

function providerStatusSuffix(status) {
  const labels = {
    Connected: '● Connected',
    RateLimited: '● Rate limited',
    QuotaExceeded: '● Quota exceeded',
    Offline: '● Offline',
    Unauthorized: '● Unauthorized'
  };
  return labels[status] ? ` — ${labels[status]}` : '';
}

async function buildTTSEngineList(settings) {
  const engines = [
    { id: 'piper', name: 'Piper (Local Neural)' },
    { id: 'windows', name: 'Windows System TTS' },
    { id: 'edge', name: 'Edge TTS (Cloud Neural)' },
    { id: 'web', name: 'Browser Web Speech' }
  ];
  (settings?.custom_models || []).forEach(model => engines.push({
    id: model.id,
    name: formatTtsEngineLabel(model.name || model.id, model.id),
    providerStatus: model.provider_status
  }));
  return engines;
}

let lastVoiceSettingsLoadTimestamp = 0;
let isVoiceSettingsLoading = false;

// In-memory cache for all voice settings, voices list, engines, and models
const voiceStateCache = {
  settings: null,
  voices: null,
  sttEngines: null,
  localSttModels: null,
  cloudVoices: {},
  isLoaded: false
};

// Batched parallel fetch for all voice configuration and metadata
async function fetchAllVoiceData(force = false) {
  if (voiceStateCache.isLoaded && !force) {
    return voiceStateCache;
  }

  const [settings, voices, sttEnginesResult, localSttModels] = await Promise.all([
    ipcInvoke('get_tts_settings').catch(err => {
      console.warn('[VOICE] Failed to get tts settings:', err);
      return voiceStateCache.settings || {};
    }),
    ipcInvoke('get_available_tts_voices').catch(err => {
      console.warn('[VOICE] Failed to get available voices:', err);
      return voiceStateCache.voices || {};
    }),
    ipcInvoke('list_stt_engines').catch(err => {
      console.warn('[VOICE] Failed to list stt engines:', err);
      return voiceStateCache.sttEngines || { engines: [] };
    }),
    ipcInvoke('get_local_stt_models').catch(err => {
      console.warn('[VOICE] Failed to list local stt models:', err);
      return voiceStateCache.localSttModels || [];
    })
  ]);

  voiceStateCache.settings = settings;
  voiceStateCache.voices = voices;
  voiceStateCache.sttEngines = sttEnginesResult;
  voiceStateCache.localSttModels = localSttModels;
  voiceStateCache.isLoaded = true;

  return voiceStateCache;
}

// Cached Cloud Voice renderer
function renderCloudVoiceSelect(engineVal, settings) {
  const cloudVoiceSelect = document.getElementById('cloud-voice-select');
  if (!cloudVoiceSelect) return;

  if (voiceStateCache.cloudVoices[engineVal]) {
    const voicesList = voiceStateCache.cloudVoices[engineVal];
    cloudVoiceSelect.innerHTML = '';
    if (voicesList && voicesList.length > 0) {
      voicesList.forEach(v => {
        const opt = document.createElement('option');
        opt.value = v;
        opt.textContent = formatCloudVoiceName(v);
        if (v === settings?.piper_voice) opt.selected = true;
        cloudVoiceSelect.appendChild(opt);
      });
    } else {
      cloudVoiceSelect.innerHTML = '<option value="">No voices available</option>';
    }
    if (typeof makeCustomSelect === 'function') {
      makeCustomSelect(cloudVoiceSelect);
    }
    return;
  }

  cloudVoiceSelect.innerHTML = '<option value="">Loading voices...</option>';
  const parts = engineVal.split('/');
  ipcInvoke('fetch_tts_voices', { provider: parts[0], modelId: parts[1] }).then(voicesList => {
    voiceStateCache.cloudVoices[engineVal] = voicesList || [];
    cloudVoiceSelect.innerHTML = '';
    if (voicesList && voicesList.length > 0) {
      voicesList.forEach(v => {
        const opt = document.createElement('option');
        opt.value = v;
        opt.textContent = formatCloudVoiceName(v);
        if (v === settings?.piper_voice) opt.selected = true;
        cloudVoiceSelect.appendChild(opt);
      });
    } else {
      cloudVoiceSelect.innerHTML = '<option value="">No voices available</option>';
    }
    if (typeof makeCustomSelect === 'function') {
      makeCustomSelect(cloudVoiceSelect);
    }
  }).catch(e => console.warn('[VOICE] Cloud voices fetch error:', e));
}

// Synchronous UI renderer from memory cache
async function renderVoiceSettingsFromCache(options = {}) {
  const silent = !!options.silent;
  const { settings, voices, sttEngines, localSttModels } = voiceStateCache;
  if (!settings) return;

  // Sync Voice Mode UI
  if (settings.voice_mode) {
    updateVoiceModeUI(settings.voice_mode);
  } else {
    updateVoiceModeUI(localStorage.getItem('voiceMode') || 'hybrid');
  }

  loadVoices();

  // Set current engine
  if (ttsEngineSelectEl) {
    const engines = await buildTTSEngineList(settings);
    const currentTtsKeys = Array.from(ttsEngineSelectEl.options).map(o => o.value).join(',');
    const newTtsKeys = engines.map(e => e.id).join(',');

    if (currentTtsKeys !== newTtsKeys) {
      ttsEngineSelectEl.innerHTML = '';
      engines.forEach(engine => {
        const opt = document.createElement('option');
        opt.value = engine.id;
        opt.textContent = `${engine.name}${providerStatusSuffix(engine.providerStatus)}`;
        ttsEngineSelectEl.appendChild(opt);
      });
      makeCustomSelect(ttsEngineSelectEl);
    }

    if (settings.engine) {
      const isBuiltin = ['piper', 'windows', 'edge', 'onnx'].includes(settings.engine);
      const hasCustom = settings.custom_models && settings.custom_models.some(m => m.id === settings.engine);
      const engineVal = (isBuiltin || hasCustom) ? settings.engine : (settings.custom_models && settings.custom_models.length > 0 ? settings.custom_models[0].id : 'windows');
      if (ttsEngineSelectEl.value !== engineVal) {
        ttsEngineSelectEl.value = engineVal;
        ttsEngineSelectEl.dispatchEvent(new Event('change', { bubbles: true }));
      }
      ttsEngineSelectEl.dataset.settingsLoaded = 'true';
      currentTTSEngine = engineVal;
      ttsSettingsLoaded = true;
      localStorage.setItem('ttsEngine', engineVal);
      updateVoiceGroupVisibility(engineVal);

      if (engineVal.includes('/')) {
        renderCloudVoiceSelect(engineVal, settings);
      }
    }
  }

  // Set current STT engine using cached sttEngines
  if (sttEngineSelectEl && settings.stt_engine) {
    await populateSttEngines(settings.stt_engine, sttEngines);
    activeSttEngine = sttEngineSelectEl.value || activeSttEngine || 'whisper-api';
    localStorage.setItem('sttEngine', activeSttEngine);
  } else {
    await populateSttEngines(activeSttEngine, sttEngines);
  }

  // Set Whisper API Key
  const whisperApiKeyInput = document.getElementById('whisper-api-key-input');
  if (whisperApiKeyInput) {
    whisperApiKeyInput.value = settings.whisper_api_key || '';
  }
  updateWhisperSettingsVisibility(sttEngineSelectEl ? sttEngineSelectEl.value : activeSttEngine, localSttModels);

  // Set TTS Speed
  if (ttsSpeedSlider && settings.tts_speed !== undefined) {
    ttsSpeedSlider.value = settings.tts_speed;
    localStorage.setItem('ttsSpeed', String(settings.tts_speed));
    if (ttsSpeedValue) ttsSpeedValue.textContent = `${parseFloat(settings.tts_speed).toFixed(1)}x`;
  }

  // Populate Universal Fixed Voice Placeholder using cached voices and settings
  await populateUniversalVoiceDropdown(settings.engine || 'windows', voices, settings);

  if (!silent) showVoiceStatus('Settings loaded', 'success');
}

// Load voice settings and populate dropdowns with debouncing & DOM diffing
async function loadVoiceSettings(options = {}) {
  const silent = !!options.silent;
  const force = !!options.force;
  const now = Date.now();

  // If already loaded in memory and not forcing re-fetch, render instantly from cache
  if (voiceStateCache.isLoaded && !force) {
    await renderVoiceSettingsFromCache({ silent });
    return;
  }

  // If loaded recently (< 2.5 seconds) and not forced, skip heavy IPC re-fetch to eliminate lag
  if (silent && !force && (now - lastVoiceSettingsLoadTimestamp < 2500 || isVoiceSettingsLoading)) {
    return;
  }
  isVoiceSettingsLoading = true;
  lastVoiceSettingsLoadTimestamp = now;

  console.log('[VOICE] Loading voice settings (batched parallel fetch)...');

  try {
    await fetchAllVoiceData(force);
    await renderVoiceSettingsFromCache({ silent });
  } catch (e) {
    console.error('[VOICE] Failed to load settings:', e);
    if (!silent) showVoiceStatus('Failed to load: ' + e, 'error');
  } finally {
    isVoiceSettingsLoading = false;
  }
}



function triggerStartupVoiceSettingsLoad() {
  if (ttsSettingsLoaded) return;
  // Keep module imports side-effect free in non-DOM contexts (tests, tooling,
  // and pre-renderers). The real desktop renderer always supplies this API.
  if (typeof document === 'undefined' || typeof document.createElement !== 'function') return;
  loadVoiceSettings({ silent: true })
    .catch(e => console.warn('[VOICE] Startup settings load failed:', e));
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', triggerStartupVoiceSettingsLoad, { once: true });
} else {
  setTimeout(triggerStartupVoiceSettingsLoad, 0);
}

// Format Piper voice name for display
function formatVoiceName(name) {
  // e.g., "en_US-lessac-medium" -> "English US - Lessac (Medium)"
  const parts = name.split('-');
  if (parts.length >= 2) {
    const lang = parts[0].replace('_', ' ');
    const voice = parts[1].charAt(0).toUpperCase() + parts[1].slice(1);
    const quality = parts[2] ? `(${parts[2]})` : '';
    return `${lang} - ${voice} ${quality}`.trim();
  }
  return name;
}

// Format Edge voice name for clear display
function formatEdgeVoiceName(name) {
  if (!name) return '';
  // Match standard format like "en-US-GuyNeural" or "hi-IN-SwaraNeural"
  const match = name.match(/^([a-z]{2})-([A-Z]{2})-([A-Za-z0-9]+)Neural$/);
  if (match) {
    const lang = match[1].toUpperCase();
    const region = match[2];
    const voiceName = match[3];
    return `${lang}-${region} • ${voiceName} (Neural)`;
  }
  return name.replace('Neural', ' (Neural)');
}

async function populateUniversalVoiceDropdown(engine, voicesData, settingsData) {
  const select = document.getElementById('universal-voice-select');
  if (!select) return;

  let voices = voicesData || voiceStateCache.voices;
  let settings = settingsData || voiceStateCache.settings;

  if (!voices || !settings) {
    try {
      await fetchAllVoiceData();
      voices = voiceStateCache.voices;
      settings = voiceStateCache.settings;
    } catch (e) {
      console.warn('[VOICE] Failed to fetch settings/voices for universal dropdown:', e);
      return;
    }
  }

  select.innerHTML = '';
  let items = [];
  let currentVoice = settings?.windows_voice || settings?.piper_voice || '';

  if (engine === 'piper') {
    items = (voices?.piper || []).map(v => ({ value: v, label: formatVoiceName(v) }));
    currentVoice = settings?.piper_voice || '';
  } else if (engine === 'edge') {
    items = (voices?.edge || []).map(v => ({ value: v, label: formatEdgeVoiceName(v) }));
    currentVoice = settings?.edge_voice || (items.length > 0 ? items[0].value : 'en-US-AriaNeural');
  } else if (engine === 'windows') {
    items = [{ value: '', label: 'System Default' }, ...(voices?.windows || []).map(v => ({ value: v, label: v }))];
    currentVoice = settings?.windows_voice || '';
  } else if (engine === 'onnx') {
    items = (voices?.onnx || []).map(v => ({ value: v, label: v }));
    currentVoice = settings?.windows_voice || '';
  } else if (engine && engine.includes('/')) {
    const matchingModel = settings?.custom_models && settings.custom_models.find(m => m.id === engine);
    let cloudVoices = matchingModel?.voices || voiceStateCache.cloudVoices[engine] || [];
    if (cloudVoices.length === 0) {
      try {
        const parts = engine.split('/');
        cloudVoices = await ipcInvoke('fetch_tts_voices', { provider: parts[0], modelId: parts[1] });
        voiceStateCache.cloudVoices[engine] = cloudVoices || [];
      } catch (err) {
        console.error('[VOICE] Failed to fetch cloud voices:', err);
      }
    }
    items = (cloudVoices || []).map(v => ({ value: v, label: formatCloudVoiceName(v) }));
    currentVoice = settings?.piper_voice || '';
  }

  if (items.length === 0) {
    select.innerHTML = '<option value="">No voices available</option>';
  } else {
    items.forEach(item => {
      const opt = document.createElement('option');
      opt.value = item.value;
      opt.textContent = item.label;
      if (item.value === currentVoice) opt.selected = true;
      select.appendChild(opt);
    });
  }

  if (typeof makeCustomSelect === 'function') {
    makeCustomSelect(select);
  }
}

function updateVoiceGroupVisibility(engine) {
  const onnxPathGroup = document.getElementById('onnx-model-path-group');
  const importPiperFilesBtn = document.getElementById('import-piper-files-btn');
  const importPiperFolderBtn = document.getElementById('import-piper-folder-btn');
  const refreshCloudBtn = document.getElementById('refresh-cloud-voices-btn');
  const hintEl = document.getElementById('universal-voice-hint');

  if (onnxPathGroup) onnxPathGroup.style.display = engine === 'onnx' ? 'block' : 'none';
  if (importPiperFilesBtn) importPiperFilesBtn.style.display = engine === 'piper' ? 'inline-flex' : 'none';
  if (importPiperFolderBtn) importPiperFolderBtn.style.display = engine === 'piper' ? 'inline-flex' : 'none';
  if (refreshCloudBtn) refreshCloudBtn.style.display = (engine && engine.includes('/')) ? 'inline-block' : 'none';

  if (hintEl) {
    if (engine === 'piper') hintEl.textContent = 'Uses local high-fidelity neural voices';
    else if (engine === 'windows') hintEl.textContent = 'Uses Windows speech synthesis (SAPI)';
    else if (engine === 'edge') hintEl.textContent = 'Uses Microsoft Edge Neural Cloud voices';
    else if (engine === 'onnx') hintEl.textContent = 'Select a Kokoro voice style (.pt)';
    else if (engine && engine.includes('/')) hintEl.textContent = 'Select a voice style provided by the cloud service';
    else hintEl.textContent = 'Select a voice for the active TTS engine';
  }
}

// Universal Voice Dropdown change event listener
const universalVoiceSelectEl = document.getElementById('universal-voice-select');
if (universalVoiceSelectEl) {
  universalVoiceSelectEl.onchange = () => {
    const voice = universalVoiceSelectEl.value;
    const engine = getCurrentTtsEngine();

    // Update memory cache immediately
    if (voiceStateCache.settings) {
      if (engine === 'piper') {
        voiceStateCache.settings.piper_voice = voice;
        voiceStateCache.settings.tts_voice = voice;
      } else if (engine === 'edge') {
        voiceStateCache.settings.edge_voice = voice;
      } else if (engine === 'windows') {
        voiceStateCache.settings.windows_voice = voice;
      }
    }

    if (engine === 'piper') {
      localStorage.setItem('piperVoice', voice);
    } else if (engine === 'edge') {
      localStorage.setItem('edgeTtsVoiceName', voice);
    } else if (engine === 'windows') {
      localStorage.setItem('windowsTtsVoiceName', voice);
    } else if (engine === 'web') {
      localStorage.setItem('webTtsVoiceName', voice);
    }

    const displayName = engine === 'edge' ? (formatEdgeVoiceName(voice) || voice)
      : (engine === 'piper' ? (formatVoiceName(voice) || voice) : (voice || 'System Default'));

    // Save in background
    ipcInvoke('set_tts_voice', { engine, voice }).then(() => {
      showVoiceStatus('Voice updated: ' + displayName, 'success');
    }).catch(e => {
      console.error('[VOICE] Failed to save voice selection:', e);
      showVoiceStatus('Failed to update voice: ' + e, 'error');
    });
  };
}

// Show status message
function showVoiceStatus(message, type) {
  if (!voiceStatusEl) return;
  voiceStatusEl.textContent = message;
  voiceStatusEl.className = 'voice-status ' + (type || '');
  setTimeout(() => { voiceStatusEl.textContent = ''; }, 3000);
}

// Engine selection change
if (ttsEngineSelectEl) {
  ttsEngineSelectEl.onchange = () => {
    const engine = ttsEngineSelectEl.value;
    updateVoiceGroupVisibility(engine);
    currentTTSEngine = engine;
    localStorage.setItem('ttsEngine', engine);
    if (voiceStateCache.settings) {
      voiceStateCache.settings.engine = engine;
    }

    populateUniversalVoiceDropdown(engine, voiceStateCache.voices, voiceStateCache.settings).then(() => {
      const selVoice = document.getElementById('universal-voice-select')?.value || '';
      if (voiceStateCache.settings) {
        if (engine === 'piper') voiceStateCache.settings.piper_voice = selVoice;
        else if (engine === 'edge') voiceStateCache.settings.edge_voice = selVoice;
        else if (engine === 'windows') voiceStateCache.settings.windows_voice = selVoice;
      }
      ipcInvoke('set_tts_voice', { engine, voice: selVoice }).then(() => {
        showVoiceStatus('Engine changed to ' + engine, 'success');
      }).catch(e => {
        console.error('[VOICE] Failed to set engine:', e);
        showVoiceStatus('Failed: ' + e, 'error');
      });
    }).catch(e => {
      console.error('[VOICE] Failed to update voice dropdown for engine:', e);
    });
  };
}

// STT Engine selection change
if (sttEngineSelectEl) {
  sttEngineSelectEl.onchange = () => {
    const engine = sttEngineSelectEl.value;
    localStorage.setItem('sttEngine', engine);
    if (voiceStateCache.settings) {
      voiceStateCache.settings.stt_engine = engine;
    }

    // Update Whisper API Key and local settings visibility instantly
    updateWhisperSettingsVisibility(engine, voiceStateCache.localSttModels);

    // Save in background
    ipcInvoke('set_stt_engine', { engine }).then(() => {
      showVoiceStatus('STT Engine changed to ' + engine, 'success');
      if (typeof updateActiveSttEngine === 'function') {
        updateActiveSttEngine(engine);
      }
    }).catch(e => {
      console.error('[VOICE] Failed to set STT engine:', e);
      showVoiceStatus('Failed: ' + e, 'error');
    });
  };
}

function updateWhisperSettingsVisibility(engine, cachedModels) {
  const whisperCloudGroup = document.getElementById('whisper-api-settings-group');
  if (whisperCloudGroup) {
    whisperCloudGroup.style.display = engine === 'whisper-api' ? 'block' : 'none';
  }
  const whisperLocalGroup = document.getElementById('whisper-local-settings-group');
  if (whisperLocalGroup) {
    const isLocal = (engine === 'whisper-local' || engine === 'whisper' || engine === 'whisper-tiny' || engine === 'whisper-base');
    whisperLocalGroup.style.display = isLocal ? 'block' : 'none';
    if (isLocal) {
      populateWhisperLocalModels(cachedModels || voiceStateCache.localSttModels);
    }
  }
}

async function populateWhisperLocalModels(cachedModels) {
  const select = document.getElementById('whisper-local-model-select');
  if (!select) return;

  try {
    let models = cachedModels || voiceStateCache.localSttModels;
    if (!models) {
      models = await ipcInvoke('get_local_stt_models');
      voiceStateCache.localSttModels = models;
    }
    select.innerHTML = '';

    if (!Array.isArray(models) || models.length === 0) {
      select.innerHTML = '<option value="">No local models found in src-tauri/models/</option>';
    } else {
      let activePath = '';
      models.forEach(m => {
        const opt = document.createElement('option');
        opt.value = m.path;
        opt.textContent = m.name;
        if (m.is_active) {
          opt.selected = true;
          activePath = m.path;
        }
        select.appendChild(opt);
      });
      if (activePath && select.value !== activePath) {
        select.value = activePath;
      }
    }

    if (typeof makeCustomSelect === 'function') {
      makeCustomSelect(select);
    }
  } catch (err) {
    console.warn('[VOICE] Failed to list local Whisper models:', err);
  }
}

// Whisper Local Model Selection Listener
const whisperLocalModelSelectEl = document.getElementById('whisper-local-model-select');
if (whisperLocalModelSelectEl) {
  whisperLocalModelSelectEl.onchange = async () => {
    const modelPath = whisperLocalModelSelectEl.value;
    const modelName = whisperLocalModelSelectEl.options[whisperLocalModelSelectEl.selectedIndex]?.textContent || '';
    try {
      await ipcInvoke('set_stt_model_config', { model_path: modelPath, model: modelName });
      showVoiceStatus('Whisper model updated: ' + modelName, 'success');
    } catch (e) {
      console.error('[VOICE] Failed to update Whisper local model:', e);
      showVoiceStatus('Failed to update model: ' + e, 'error');
    }
  };
}

// Add Whisper Model Button Listener (File Picker -> import_stt_model_file)
const addWhisperModelBtn = document.getElementById('add-whisper-model-btn');
if (addWhisperModelBtn) {
  addWhisperModelBtn.onclick = async () => {
    try {
      const openDialog = window.__TAURI__?.dialog?.open || (async () => null);
      const selected = await openDialog({
        multiple: false,
        title: 'Select Whisper Model File',
        filters: [{ name: 'Whisper Model (*.bin, *.onnx)', extensions: ['bin', 'onnx'] }]
      });

      if (!selected) return;

      const filePath = Array.isArray(selected) ? selected[0] : selected;
      const modelInfo = await ipcInvoke('import_stt_model_file', { filePath });
      showVoiceStatus('Whisper model added & loaded: ' + modelInfo.name, 'success');

      voiceStateCache.localSttModels = null;
      await populateWhisperLocalModels();
    } catch (e) {
      console.error('[VOICE] Failed to add Whisper model file:', e);
      showVoiceStatus('Failed to add model: ' + e, 'error');
    }
  };
}

// Whisper API Key Input listener
const whisperApiKeyInput = document.getElementById('whisper-api-key-input');
if (whisperApiKeyInput) {
  whisperApiKeyInput.onchange = async () => {
    const apiKey = whisperApiKeyInput.value;
    try {
      await ipcInvoke('save_whisper_api_key', { apiKey });
      showVoiceStatus('Whisper API key saved', 'success');
    } catch (e) {
      console.error('[VOICE] Failed to save Whisper API key:', e);
      showVoiceStatus('Failed: ' + e, 'error');
    }
  };
}



// Cloud voice selection change
const cloudVoiceSelectEl = document.getElementById('cloud-voice-select');
if (cloudVoiceSelectEl) {
  cloudVoiceSelectEl.onchange = async () => {
    const voice = cloudVoiceSelectEl.value;
    const engine = ttsEngineSelectEl ? ttsEngineSelectEl.value : '';
    if (!engine) return;
    try {
      await ipcInvoke('set_tts_voice', { engine, voice });
      showVoiceStatus('Cloud voice saved', 'success');
    } catch (e) {
      console.error('[VOICE] Failed to set cloud voice:', e);
      showVoiceStatus('Failed: ' + e, 'error');
    }
  };
}

// Import Piper voice files
const importPiperFilesBtn = document.getElementById('import-piper-files-btn');
if (importPiperFilesBtn) {
  importPiperFilesBtn.onclick = async () => {
    try {
      const { open } = window.__TAURI__.dialog;
      const selected = await open({
        filters: [{ name: 'Piper Voice Files', extensions: ['onnx', 'json'] }],
        multiple: true,
        title: 'Select Piper Voice (.onnx) / Config (.json) Files'
      });

      if (!selected || selected.length === 0) return;

      showVoiceStatus('Importing files...', 'info');
      const paths = Array.isArray(selected) ? selected : [selected];
      const result = await ipcInvoke('import_piper_voices', { paths });

      if (result.success) {
        let statusMsg = 'Import complete!';
        if (result.imported_voices.length > 0) {
          statusMsg = `Imported: ${result.imported_voices.join(', ')}`;
        }
        showVoiceStatus(statusMsg, 'success');

        if (result.warnings.length > 0) {
          console.warn('[VOICE] Import warnings:', result.warnings);
          alert(`Import completed with warnings:\n\n${result.warnings.join('\n')}`);
        }

        voiceStateCache.voices = null;
        await loadVoiceSettings({ force: true, silent: true });
      } else {
        const errMsg = result.warnings.join(', ') || 'Failed to import files.';
        showVoiceStatus(errMsg, 'error');
        alert(`Failed to import files:\n\n${errMsg}`);
      }
    } catch (e) {
      console.error('[VOICE] Failed to import Piper files:', e);
      showVoiceStatus('Failed: ' + e, 'error');
      alert(`Error during file import: ${e}`);
    }
  };
}

// Import Piper voices folder
const importPiperFolderBtn = document.getElementById('import-piper-folder-btn');
if (importPiperFolderBtn) {
  importPiperFolderBtn.onclick = async () => {
    try {
      const { open } = window.__TAURI__.dialog;
      const selected = await open({
        directory: true,
        multiple: true,
        title: 'Select Folder(s) containing Piper Voices'
      });

      if (!selected || selected.length === 0) return;

      showVoiceStatus('Scanning and importing folder...', 'info');
      const paths = Array.isArray(selected) ? selected : [selected];
      const result = await ipcInvoke('import_piper_voices', { paths });

      if (result.success) {
        let statusMsg = 'Folder import complete!';
        if (result.imported_voices.length > 0) {
          statusMsg = `Imported: ${result.imported_voices.join(', ')}`;
        }
        showVoiceStatus(statusMsg, 'success');

        if (result.warnings.length > 0) {
          console.warn('[VOICE] Import warnings:', result.warnings);
          alert(`Folder import completed with warnings:\n\n${result.warnings.join('\n')}`);
        }

        voiceStateCache.voices = null;
        await loadVoiceSettings({ force: true, silent: true });
      } else {
        const errMsg = result.warnings.join(', ') || 'Failed to import folder.';
        showVoiceStatus(errMsg, 'error');
        alert(`Failed to import folder:\n\n${errMsg}`);
      }
    } catch (e) {
      console.error('[VOICE] Failed to import Piper folder:', e);
      showVoiceStatus('Failed: ' + e, 'error');
      alert(`Error during folder import: ${e}`);
    }
  };
}



// ONNX voice selection change
const onnxVoiceSelectEl = document.getElementById('onnx-voice-select');
if (onnxVoiceSelectEl) {
  onnxVoiceSelectEl.onchange = async () => {
    const voice = onnxVoiceSelectEl.value;
    try {
      await ipcInvoke('set_tts_voice', { engine: 'onnx', voice });
      showVoiceStatus('ONNX voice style saved', 'success');
    } catch (e) {
      console.error('[VOICE] Failed to set voice:', e);
      showVoiceStatus('Failed: ' + e, 'error');
    }
  };
}

// ONNX model path input change
const onnxModelPathInputEl = document.getElementById('onnx-model-path-input');
if (onnxModelPathInputEl) {
  onnxModelPathInputEl.onchange = async () => {
    const path = onnxModelPathInputEl.value.trim();
    if (!path) return;
    try {
      await ipcInvoke('set_tts_voice', { engine: 'onnx_model_path', voice: path });
      showVoiceStatus('ONNX model path saved', 'success');
      // Re-fetch and re-populate the voice style select dropdown
      const voices = await ipcInvoke('get_available_tts_voices');
      if (onnxVoiceSelectEl && voices.onnx) {
        onnxVoiceSelectEl.innerHTML = '';
        if (voices.onnx.length === 0) {
          onnxVoiceSelectEl.innerHTML = '<option value="">No voices found in voices/ directory</option>';
        } else {
          voices.onnx.forEach(voice => {
            const opt = document.createElement('option');
            opt.value = voice;
            opt.textContent = voice;
            onnxVoiceSelectEl.appendChild(opt);
          });
          if (voices.onnx.length > 0) {
            onnxVoiceSelectEl.value = voices.onnx[0];
            await ipcInvoke('set_tts_voice', { engine: 'onnx', voice: voices.onnx[0] });
          }
        }
      }
    } catch (e) {
      console.error('[VOICE] Failed to set ONNX model path:', e);
      showVoiceStatus('Failed: ' + e, 'error');
    }
  };
}


// TTS Speed slider logic
if (ttsSpeedSlider) {
  let speedDebounceTimer;
  ttsSpeedSlider.oninput = () => {
    const val = parseFloat(ttsSpeedSlider.value).toFixed(1);
    localStorage.setItem('ttsSpeed', val);
    if (ttsSpeedValue) ttsSpeedValue.textContent = `${val}x`;

    // Auto-save with debouncing
    clearTimeout(speedDebounceTimer);
    speedDebounceTimer = setTimeout(async () => {
      try {
        await ipcInvoke('set_tts_speed', { speed: parseFloat(val) });
        showVoiceStatus('Speed saved', 'success');
      } catch (e) {
        console.error('[VOICE] Failed to set speed:', e);
        showVoiceStatus('Failed: ' + e, 'error');
      }
    }, 500);
  };
}

// Test voice button
if (testVoiceBtn) {
  testVoiceBtn.onclick = async () => {
    const speakerSvg = `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle; margin-right: 4px;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg>`;
    testVoiceBtn.disabled = true;
    testVoiceBtn.innerHTML = speakerSvg + 'Testing...';

    try {
      const selectedVoice = document.getElementById('universal-voice-select')?.value || '';
      const engine = getCurrentTtsEngine();
      if (selectedVoice && engine) {
        console.log('[VOICE] Explicitly saving selected voice to backend before testing:', selectedVoice, 'engine:', engine);
        await ipcInvoke('set_tts_voice', { engine, voice: selectedVoice });
      }
      const isHindi = selectedVoice.toLowerCase().startsWith('hi_') || selectedVoice.toLowerCase().includes('hi-');
      const testText = isHindi 
        ? 'नमस्ते! यह Megnix AI आवाज़ का परीक्षण है। Hello, this is a voice test.' 
        : 'Hello! This is a test of the text to speech voice.';
      await speakWithActiveTtsEngine(testText);
      showVoiceStatus('Voice test complete', 'success');
    } catch (e) {
      console.error('[VOICE] Test failed:', e);
      showVoiceStatus('Test failed: ' + e, 'error');
    } finally {
      testVoiceBtn.disabled = false;
      testVoiceBtn.textContent = '🔊 Test Voice';
    }
  };
}




// ==========================================
// Voice System Mode (Hybrid / Pure Offline / Pure Online)
// ==========================================
function updateVoiceModeUI(mode) {
  const normalized = (mode || 'hybrid').toLowerCase();
  localStorage.setItem('voiceMode', normalized);

  document.querySelectorAll('.voice-mode-card').forEach(btn => {
    const isSelected = btn.dataset.mode === normalized;
    btn.classList.toggle('active', isSelected);
  });

  const hintEl = document.getElementById('voice-mode-hint');
  if (hintEl) {
    if (normalized === 'offline') {
      hintEl.innerHTML = 'Currently active: <strong>🛡️ Pure Offline Mode</strong> — 100% on-device speech. Zero cloud dependencies.';
    } else if (normalized === 'online') {
      hintEl.innerHTML = 'Currently active: <strong>🌐 Pure Online Mode</strong> — Cloud Whisper & Cloud TTS for highest fidelity.';
    } else {
      hintEl.innerHTML = 'Currently active: <strong>⚡ Hybrid Mode</strong> — Cloud with instant offline fallback.';
    }
  }
}

document.querySelectorAll('.voice-mode-card').forEach(btn => {
  btn.onclick = async () => {
    const mode = btn.dataset.mode;
    if (!mode) return;
    updateVoiceModeUI(mode);
    try {
      showVoiceStatus(`Switching to ${mode} mode...`, 'info');
      await ipcInvoke('set_voice_mode', { mode });
      showVoiceStatus(`Voice mode switched to ${mode}`, 'success');
      await loadVoiceSettings({ force: true, silent: true });
    } catch (e) {
      console.error('[VOICE] Failed to set voice mode:', e);
      showVoiceStatus(`Failed to switch mode: ${e}`, 'error');
    }
  };
});

export {
  loadVoiceSettings,
  updateActiveSttEngine,
  activeSttEngine,
  currentTTSEngine,
  ttsSettingsLoaded,
  setCurrentTTSEngine,
  setTTSSettingsLoaded,
  formatSttEngineLabel,
  formatTtsEngineLabel,
  formatCloudVoiceName,
  showVoiceStatus,
  updateVoiceGroupVisibility
};
