const tauriCore = window.__TAURI__?.core;

if (typeof window !== 'undefined' && !window.ipcInvoke) {
  window.ipcInvoke = (cmd, args = {}) => {
    const fn = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
    if (typeof fn === 'function') return fn(cmd, args);
    return Promise.reject(new Error(`[IPC] Tauri invoke is not available for ${cmd}`));
  };
}

function normalizeTtsEngine(value) {
  const engine = String(value || '').trim().toLowerCase();
  if (engine === 'windows' || engine === 'piper' || engine === 'edge' || engine === 'onnx') {
    return engine;
  }
  return 'windows';
}

async function primeTtsSelection() {
  let engine = normalizeTtsEngine(localStorage.getItem('ttsEngine'));

  try {
    if (tauriCore?.invoke) {
      const settings = await tauriCore.invoke('get_tts_settings');
      engine = normalizeTtsEngine(settings?.engine || engine);

      if (settings?.windows_voice) {
        localStorage.setItem('windowsTtsVoiceName', settings.windows_voice);
      }
      if (settings?.piper_voice) {
        localStorage.setItem('piperVoice', settings.piper_voice);
      }
      if (settings?.edge_voice) {
        localStorage.setItem('edgeTtsVoiceName', settings.edge_voice);
      }
    }
  } catch (error) {
    console.warn('[TTS_SYNC] Startup sync failed:', error);
  }

  localStorage.setItem('ttsEngine', engine);
  window.__APP_TTS_ENGINE__ = engine;
}

await primeTtsSelection();
