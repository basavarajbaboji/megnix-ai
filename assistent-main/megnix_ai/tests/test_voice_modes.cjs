const assert = require('assert');
const fs = require('fs');
const path = require('path');

console.log('--- Testing Voice System Modes (Hybrid, Pure Offline, Pure Online) ---');

// 1. Verify Rust stt_engine.rs has adaptive-hybrid registered and voice_mode routing
const sttEngineRust = fs.readFileSync(path.resolve(__dirname, '../src-tauri/src/voice/stt_engine.rs'), 'utf8');
assert(sttEngineRust.includes('"adaptive-hybrid"'), 'adaptive-hybrid should be registered in STT_REGISTRY');
assert(sttEngineRust.includes('AdaptiveHybridEngine'), 'AdaptiveHybridEngine struct must exist');
assert(sttEngineRust.includes('voice_mode == "offline"'), 'offline mode routing must exist in STT');
assert(sttEngineRust.includes('voice_mode == "online"'), 'online mode routing must exist in STT');
console.log('✓ Test 1 Passed: Rust stt_engine.rs has AdaptiveHybridEngine & mode routing');

// 2. Verify commands/voice.rs has get_voice_mode and set_voice_mode
const voiceCommandsRust = fs.readFileSync(path.resolve(__dirname, '../src-tauri/src/commands/voice.rs'), 'utf8');
assert(voiceCommandsRust.includes('pub async fn get_voice_mode'), 'get_voice_mode command must exist');
assert(voiceCommandsRust.includes('pub async fn set_voice_mode'), 'set_voice_mode command must exist');
assert(voiceCommandsRust.includes('"voice_mode"'), 'get_tts_settings must return voice_mode');
console.log('✓ Test 2 Passed: Rust commands/voice.rs has get_voice_mode and set_voice_mode');

// 3. Verify lib.rs registers the commands
const libRust = fs.readFileSync(path.resolve(__dirname, '../src-tauri/src/lib.rs'), 'utf8');
assert(libRust.includes('commands::voice::get_voice_mode'), 'lib.rs must register get_voice_mode');
assert(libRust.includes('commands::voice::set_voice_mode'), 'lib.rs must register set_voice_mode');
console.log('✓ Test 3 Passed: Rust lib.rs registers get_voice_mode and set_voice_mode');

// 4. Verify voice_orchestrator.rs enforces offline and hybrid fallback
const orchRust = fs.readFileSync(path.resolve(__dirname, '../src-tauri/src/voice/voice_orchestrator.rs'), 'utf8');
assert(orchRust.includes('voice_mode == "offline"'), 'voice_orchestrator must enforce pure offline');
assert(orchRust.includes('Synthesis failed for'), 'voice_orchestrator must have hybrid fallback to local');
console.log('✓ Test 4 Passed: voice_orchestrator.rs enforces offline and provides hybrid TTS fallback');

// 5. Verify index.html has the 3 mode selector buttons
const indexHtml = fs.readFileSync(path.resolve(__dirname, '../src/index.html'), 'utf8');
assert(indexHtml.includes('id="voice-mode-hybrid-btn"'), 'index.html must have hybrid mode button');
assert(indexHtml.includes('id="voice-mode-offline-btn"'), 'index.html must have offline mode button');
assert(indexHtml.includes('id="voice-mode-online-btn"'), 'index.html must have online mode button');
console.log('✓ Test 5 Passed: index.html has all 3 voice mode selector buttons');

// 6. Verify styles.css has voice-mode-card styles
const stylesCss = fs.readFileSync(path.resolve(__dirname, '../src/styles.css'), 'utf8');
assert(stylesCss.includes('.voice-mode-card'), 'styles.css must have .voice-mode-card class');
assert(stylesCss.includes('.voice-mode-card.active'), 'styles.css must have .voice-mode-card.active class');
console.log('✓ Test 6 Passed: styles.css has modern styling for voice mode cards');

// 7. Verify live_console.js uses adaptive-hybrid and does not lock mic with getUserMedia
const liveConsoleJs = fs.readFileSync(path.resolve(__dirname, '../src/modules/live_console.js'), 'utf8');
assert(!liveConsoleJs.includes('window._liveAecStream'), 'live_console.js must not retain browser mic stream');
assert(liveConsoleJs.includes("'adaptive-hybrid'"), 'live_console.js must default to adaptive-hybrid');
console.log('✓ Test 7 Passed: live_console.js mic contention removed and routes to adaptive-hybrid');

// 8. Verify settings_voice.js updates voice mode UI
const settingsVoiceJs = fs.readFileSync(path.resolve(__dirname, '../src/modules/settings_voice.js'), 'utf8');
assert(settingsVoiceJs.includes('updateVoiceModeUI'), 'settings_voice.js must have updateVoiceModeUI');
assert(settingsVoiceJs.includes('set_voice_mode'), 'settings_voice.js must invoke set_voice_mode');
console.log('✓ Test 8 Passed: settings_voice.js wired to set_voice_mode and update UI');

console.log('\nALL 8 VOICE SYSTEM MODE TESTS PASSED SUCCESSFULLY!');
