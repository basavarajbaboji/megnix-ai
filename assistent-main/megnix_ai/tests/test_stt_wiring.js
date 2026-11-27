import assert from 'node:assert/strict';

// Mock Browser Environment
const elements = new Map();
function createMockElement(id) {
  return {
    id,
    dataset: {},
    value: '',
    placeholder: '',
    style: {},
    classList: {
      _classes: new Set(),
      add(c) { this._classes.add(c); },
      remove(c) { this._classes.delete(c); },
      contains(c) { return this._classes.has(c); }
    },
    innerHTML: '',
    textContent: '',
    isConnected: true,
    scrollTop: 0,
    scrollHeight: 100,
    focus() {},
    dispatchEvent() {},
    addEventListener() {},
    options: [{ value: 'whisper-api', textContent: 'Whisper Cloud' }],
    selectedIndex: 0,
    parentElement: null
  };
}

globalThis.document = {
  getElementById(id) {
    if (!elements.has(id)) {
      elements.set(id, createMockElement(id));
    }
    return elements.get(id);
  },
  querySelector(sel) {
    return createMockElement(sel);
  },
  querySelectorAll() { return []; },
  addEventListener() {},
  removeEventListener() {}
};

globalThis.window = {
  __TAURI__: { core: { invoke: async () => ({}) } },
  document: globalThis.document,
  SpeechRecognition: class MockSpeechRecognition {
    start() {}
    stop() {}
    abort() {}
  }
};

globalThis.Event = class MockEvent {
  constructor(name) { this.name = name; }
};

globalThis.localStorage = {
  _store: new Map(),
  getItem(k) { return this._store.get(k) || null; },
  setItem(k, v) { this._store.set(k, String(v)); },
  removeItem(k) { this._store.delete(k); },
  clear() { this._store.clear(); }
};

globalThis.speechSynthesis = {
  getVoices() { return [{ name: 'TestVoice', lang: 'en-US' }]; }
};

async function runTests() {
  console.log('--- Testing STT Modules ---');

  // Test 1: Import live_console.js and verify systemSttManualStop is cleanly declared
  const liveConsole = await import('../src/modules/live_console.js');
  assert.ok(liveConsole.initLiveConsole, 'initLiveConsole should be exported');
  liveConsole.initLiveConsole();
  assert.ok(typeof window.startSystemSpeechRecognition === 'function', 'startSystemSpeechRecognition must be exposed on window');
  assert.ok(typeof window.stopSystemSpeechRecognition === 'function', 'stopSystemSpeechRecognition must be exposed on window');

  // Call start and stop without ReferenceError
  window.startSystemSpeechRecognition();
  window.stopSystemSpeechRecognition();
  console.log('✓ Test 1 Passed: live_console system STT variables declared and safe');

  // Test 2: Import settings_voice.js and verify activeSttEngine defaults to windows-wvs or whisper-api
  const settingsVoice = await import('../src/modules/settings_voice.js');
  assert.ok(settingsVoice.activeSttEngine === 'windows-wvs' || settingsVoice.activeSttEngine === 'whisper-api', `Expected valid default, got: ${settingsVoice.activeSttEngine}`);
  console.log(`✓ Test 2 Passed: settings_voice active STT is ${settingsVoice.activeSttEngine}`);

  // Test 3: Test audio_stt text accumulation
  const audioStt = await import('../src/modules/audio_stt.js');
  assert.ok(audioStt.initAudioStt, 'initAudioStt should be exported');
  audioStt.initAudioStt();

  const chatInput = document.getElementById('chat-input');
  chatInput.value = 'Existing prompt';

  audioStt.startStandardVoiceInput();
  assert.equal(audioStt.isListening, true, 'isListening should be true after start');

  // Stream partial text
  audioStt.handleStandardVoiceText('hello world', false);
  assert.equal(chatInput.value, 'Existing prompt hello world', 'Partial text should append to initial base text');

  // Stream final text
  audioStt.handleStandardVoiceText('hello world.', true);
  assert.equal(chatInput.value, 'Existing prompt hello world.', 'Final text should be set');

  // Stream second sentence
  audioStt.handleStandardVoiceText('How are you?', true);
  assert.equal(chatInput.value, 'Existing prompt hello world. How are you?', 'Subsequent sentences should append cleanly');

  audioStt.stopStandardVoiceInput();
  assert.equal(audioStt.isListening, false, 'isListening should be false after stop');
  console.log('✓ Test 3 Passed: audio_stt text accumulation and lifecycle works cleanly');

  console.log('ALL STT UNIT TESTS PASSED!');
}

runTests().catch(err => {
  console.error('Test Failed:', err);
  process.exit(1);
});
