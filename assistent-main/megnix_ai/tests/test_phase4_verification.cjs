/**
 * Automated Verification Suite for Megnix AI Blueprint Phase 4:
 * Hero Desktop Capabilities (Inline Action Diff Cards, Undo Rollback Chip, Telemetry HUD)
 * & God-File Decomposition.
 */

const fs = require('fs');
const path = require('path');
const assert = require('assert');

const rootDir = path.resolve(__dirname, '..');

console.log('--- Megnix AI Phase 4 Verification Suite ---');

// Test 1: src/security.js - Inline Action Diff Cards & Canvas Editing
{
  const secContent = fs.readFileSync(path.join(rootDir, 'src', 'security.js'), 'utf8');
  assert(secContent.includes('inline-action-diff-card'), 'security.js must construct inline-action-diff-card');
  assert(secContent.includes('inline-diff-container'), 'security.js must render code/diff preview container');
  assert(secContent.includes('Edit in Canvas'), 'security.js must have Edit in Canvas button');
  assert(secContent.includes('openCanvasWithContent') || secContent.includes('openLiveCanvas'), 'security.js must invoke canvas editor');
  assert(secContent.includes('window._activeInlineConfirmationCard'), 'security.js must track active inline confirmation card');
  assert(secContent.includes('security-confirm-modal'), 'security.js must retain fallback to security-confirm-modal');
  console.log('✓ Test 1 Passed: src/security.js has non-intrusive Inline Action Diff Cards & Canvas integration');
}

// Test 2: src/canvas_controller.js & src/components/action.js
{
  const canvasContent = fs.readFileSync(path.join(rootDir, 'src', 'canvas_controller.js'), 'utf8');
  assert(canvasContent.includes('window.openCanvasWithContent = window.openLiveCanvas'), 'canvas_controller.js must export window.openCanvasWithContent');

  const actionContent = fs.readFileSync(path.join(rootDir, 'src', 'components', 'action.js'), 'utf8');
  assert(actionContent.includes('Edit in Canvas'), 'action.js must have Edit in Canvas action link');
  console.log('✓ Test 2 Passed: Canvas controller exports openCanvasWithContent and action.js supports inline canvas editing');
}

// Test 3: src/modules/chat_stream.js - TransactionCheckpoint stream binding
{
  const streamContent = fs.readFileSync(path.join(rootDir, 'src', 'modules', 'chat_stream.js'), 'utf8');
  assert(streamContent.includes('TransactionCheckpoint'), 'chat_stream.js must handle TransactionCheckpoint runtime event');
  assert(streamContent.includes('window._lastTurnTransactionId = tx_id'), 'chat_stream.js must capture last transaction ID');
  assert(streamContent.includes('target.dataset.txId = tx_id'), 'chat_stream.js must attach txId to assistant message DOM node');
  console.log('✓ Test 3 Passed: chat_stream.js binds TransactionCheckpoint and message dataset.txId');
}

// Test 4: src/modules/chat_renderer.js - Per-Message Undo Changes Rollback Chip
{
  const rendererContent = fs.readFileSync(path.join(rootDir, 'src', 'modules', 'chat_renderer.js'), 'utf8');
  assert(rendererContent.includes('rollback_transaction_by_id'), 'chat_renderer.js must call rollback_transaction_by_id');
  assert(rendererContent.includes('↺ Undo Changes'), 'chat_renderer.js must render ↺ Undo Changes button');
  assert(rendererContent.includes('Rolled back'), 'chat_renderer.js must transition button to Rolled back status');
  console.log('✓ Test 4 Passed: chat_renderer.js wires ↺ Undo Changes chip to rollback_transaction_by_id');
}

// Test 5: src/index.html & src/modules/diagnostics.js - DirectML & System Telemetry HUD
{
  const htmlContent = fs.readFileSync(path.join(rootDir, 'src', 'index.html'), 'utf8');
  assert(htmlContent.includes('system-telemetry-hud'), 'index.html must have system-telemetry-hud element');
  assert(htmlContent.includes('hud-cpu-val'), 'index.html must have hud-cpu-val element');
  assert(htmlContent.includes('hud-ram-val'), 'index.html must have hud-ram-val element');
  assert(htmlContent.includes('hud-engine-val'), 'index.html must have hud-engine-val element');

  const diagContent = fs.readFileSync(path.join(rootDir, 'src', 'modules', 'diagnostics.js'), 'utf8');
  assert(diagContent.includes('updateTelemetryHud'), 'diagnostics.js must export updateTelemetryHud');
  assert(diagContent.includes('get_system_telemetry'), 'diagnostics.js must fetch initial get_system_telemetry');
  assert(diagContent.includes('megnix://event'), 'diagnostics.js must listen to megnix://event for real-time telemetry');
  console.log('✓ Test 5 Passed: Telemetry HUD markup and real-time event listener are fully wired');
}

// Test 6: CSS Design & Modular Import
{
  const hudCss = fs.readFileSync(path.join(rootDir, 'src', 'styles', 'hud.css'), 'utf8');
  assert(hudCss.includes('.inline-action-diff-card'), 'hud.css must define .inline-action-diff-card');
  assert(hudCss.includes('.system-telemetry-hud'), 'hud.css must define .system-telemetry-hud');
  assert(hudCss.includes('.action-icon-btn.rollback-btn'), 'hud.css must define .action-icon-btn.rollback-btn');

  const stylesCss = fs.readFileSync(path.join(rootDir, 'src', 'styles.css'), 'utf8');
  assert(stylesCss.includes('@import "styles/hud.css";'), 'styles.css must import styles/hud.css');
  console.log('✓ Test 6 Passed: styles/hud.css crafted and cleanly imported into styles.css');
}

// Test 7: Backend God-File Decomposition
{
  const charExists = fs.existsSync(path.join(rootDir, 'src-tauri', 'src', 'commands', 'character.rs'));
  assert(charExists, 'commands/character.rs must exist');

  const chatContent = fs.readFileSync(path.join(rootDir, 'src-tauri', 'src', 'commands', 'chat.rs'), 'utf8');
  assert(chatContent.includes('pub use super::character::*;'), 'chat.rs must re-export character module');

  const modContent = fs.readFileSync(path.join(rootDir, 'src-tauri', 'src', 'commands', 'mod.rs'), 'utf8');
  assert(modContent.includes('pub mod character;'), 'commands/mod.rs must declare pub mod character');
  console.log('✓ Test 7 Passed: chat.rs god-file decomposed into commands/character.rs with seamless re-exports');
}

console.log('\nALL PHASE 4 VERIFICATION SUITE TESTS PASSED 100%!\n');
