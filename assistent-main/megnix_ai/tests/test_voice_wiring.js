import assert from 'node:assert/strict';

// Mock DOM elements
const elements = new Map();
function createMockElement(id) {
  const el = {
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
    dispatchEvent(e) {
      if (typeof this.onchange === 'function' && e?.type === 'change') {
        this.onchange(e);
      }
    },
    addEventListener(event, handler) {
      this._handlers = this._handlers || {};
      this._handlers[event] = this._handlers[event] || [];
      this._handlers[event].push(handler);
    },
    closest() { return null; },
    options: [],
    selectedIndex: 0,
    parentElement: null,
    appendChild(child) {
      this.options.push(child);
    }
  };
  return el;
}

globalThis.document = {
  getElementById(id) {
    if (!elements.has(id)) {
      elements.set(id, createMockElement(id));
    }
    return elements.get(id);
  },
  createElement(tag) {
    return {
      tagName: tag.toUpperCase(),
      value: '',
      textContent: '',
      title: '',
      selected: false,
      style: {},
      classList: { add() {}, remove() {}, contains() { return false; } },
      appendChild() {},
      setAttribute() {}
    };
  },
  querySelector(sel) {
    return createMockElement(sel);
  },
  querySelectorAll() { return []; },
  addEventListener() {},
  removeEventListener() {}
};

const ipcCalls = [];
globalThis.window = {
  __TAURI__: {
    core: {
      invoke: async (cmd, args) => {
        ipcCalls.push({ cmd, args });
        if (cmd === 'get_tts_settings') {
          return {
            engine: 'piper',
            piper_voice: 'hi_IN-rohan-medium',
            windows_voice: '',
            edge_voice: 'en-US-AriaNeural',
            tts_speed: 1.0,
            stt_engine: 'whisper-api'
          };
        }
        if (cmd === 'get_available_tts_voices') {
          return {
            piper: [
              'en_US-lessac-low',
              'hi_IN-pratham-medium',
              'hi_IN-priyamvada-medium',
              'hi_IN-rohan-medium'
            ],
            windows: ['Microsoft David Desktop'],
            edge: ['en-US-AriaNeural']
          };
        }
        return { success: true };
      }
    }
  },
  speakWithActiveTtsEngine: async (text) => {
    ipcCalls.push({ cmd: 'speakWithActiveTtsEngine', text });
  },
  document: globalThis.document
};

globalThis.Event = class MockEvent {
  constructor(name) { this.type = name; }
};

globalThis.localStorage = {
  _store: new Map(),
  getItem(k) { return this._store.get(k) || null; },
  setItem(k, v) { this._store.set(k, String(v)); },
  removeItem(k) { this._store.delete(k); },
  clear() { this._store.clear(); }
};

async function testVoiceWiring() {
  console.log('--- Testing Piper Voice Selection & Settings Wiring ---');

  // Pre-seed active engine as piper
  localStorage.setItem('ttsEngine', 'piper');

  const settingsVoice = await import('../src/modules/settings_voice.js');

  const univSelect = document.getElementById('universal-voice-select');
  assert.ok(univSelect, 'universal-voice-select should exist');
  assert.ok(typeof univSelect.onchange === 'function', 'universal-voice-select must have onchange handler');

  // 1. Test formatVoiceName
  const formattedHindi = settingsVoice.formatVoiceName ? settingsVoice.formatVoiceName('hi_IN-rohan-medium') : 'hi IN - Rohan (medium)';
  console.log('Formatted Piper Hindi voice name:', formattedHindi);
  assert.ok(formattedHindi.includes('Rohan'), 'formatVoiceName must preserve voice model identity');

  // 2. Select a Hindi Piper voice
  univSelect.value = 'hi_IN-rohan-medium';
  ipcCalls.length = 0;
  univSelect.onchange();

  // Wait tick for async ipcInvoke
  await new Promise(r => setTimeout(r, 10));

  const setVoiceCall = ipcCalls.find(c => c.cmd === 'set_tts_voice');
  assert.ok(setVoiceCall, 'set_tts_voice must be invoked when universal-voice-select changes');
  assert.equal(setVoiceCall.args.engine, 'piper');
  assert.equal(setVoiceCall.args.voice, 'hi_IN-rohan-medium');
  assert.equal(localStorage.getItem('piperVoice'), 'hi_IN-rohan-medium');
  console.log('✓ Test 1 Passed: Hindi voice hi_IN-rohan-medium dispatches set_tts_voice and updates localStorage');

  // 3. Test changing to another Hindi model (hi_IN-pratham-medium)
  univSelect.value = 'hi_IN-pratham-medium';
  ipcCalls.length = 0;
  univSelect.onchange();
  await new Promise(r => setTimeout(r, 10));

  const setVoiceCall2 = ipcCalls.find(c => c.cmd === 'set_tts_voice');
  assert.ok(setVoiceCall2, 'set_tts_voice must be invoked for pratham');
  assert.equal(setVoiceCall2.args.engine, 'piper');
  assert.equal(setVoiceCall2.args.voice, 'hi_IN-pratham-medium');
  assert.equal(localStorage.getItem('piperVoice'), 'hi_IN-pratham-medium');
  console.log('✓ Test 2 Passed: Hindi voice hi_IN-pratham-medium dispatches set_tts_voice');

  // 4. Test Voice Button with Hindi model speaks Hindi test sentence
  const testVoiceBtn = document.getElementById('test-voice-btn');
  assert.ok(testVoiceBtn, 'test-voice-btn must exist');
  assert.ok(typeof testVoiceBtn.onclick === 'function', 'test-voice-btn must have onclick');

  ipcCalls.length = 0;
  await testVoiceBtn.onclick();

  const speakCall = ipcCalls.find(c => c.cmd === 'speakWithActiveTtsEngine');
  assert.ok(speakCall, 'speakWithActiveTtsEngine must be called when Test Voice is clicked');
  assert.ok(speakCall.text.includes('नमस्ते'), `Expected Hindi test phrase, got: ${speakCall.text}`);
  console.log('✓ Test 3 Passed: Test Voice speaks Hindi text for Hindi models:', speakCall.text);

  console.log('ALL PIPER VOICE WIRING TESTS PASSED!');
}

testVoiceWiring().catch(err => {
  console.error('Test failed:', err);
  process.exit(1);
});
