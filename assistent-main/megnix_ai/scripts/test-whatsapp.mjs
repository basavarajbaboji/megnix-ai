// scripts/test-whatsapp.mjs
// Automated verification test suite for WhatsApp Multi-Device daemon

import cp from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

console.log('=== RUNNING WHATSAPP INTEGRATION TESTS ===\n');

const testAuthDir = path.join(process.cwd(), '.test_wa_suite_auth');
try { fs.rmSync(testAuthDir, { recursive: true, force: true }); } catch (_) {}

const daemon = cp.spawn('node', ['scripts/wa-bridge.mjs'], {
  stdio: ['pipe', 'pipe', 'inherit']
});

let testResults = {
  readyEvent: false,
  initSuccess: false,
  statusResponse: false,
  unknownActionRejected: false,
};

daemon.stdout.on('data', (chunk) => {
  const lines = chunk.toString().split('\n').filter(Boolean);
  for (const line of lines) {
    try {
      const msg = JSON.parse(line);
      console.log('  [IPC EVENT]', msg.type, msg.event || msg.id || '', msg.status || msg.code || '');

      if (msg.event === 'ready') {
        testResults.readyEvent = true;
      }

      if (msg.type === 'response' && msg.id === 'test-init') {
        testResults.initSuccess = msg.success;
      }

      if (msg.type === 'response' && msg.id === 'test-status') {
        testResults.statusResponse = msg.success;
      }

      if (msg.type === 'response' && msg.id === 'test-invalid') {
        testResults.unknownActionRejected = msg.success === false;
      }
    } catch (_) {}
  }
});

function sendCommand(id, action, params = {}) {
  const line = JSON.stringify({ id, action, params }) + '\n';
  daemon.stdin.write(line);
}

// Sequence:
// 1. Send init
// 2. Send get_status
// 3. Verify that invalid commands are rejected.
// This smoke test is deliberately non-networked: it does not create a session,
// request a pairing code, or contact WhatsApp.
setTimeout(() => {
  console.log('1. Testing init...');
  sendCommand('test-init', 'init', { auth_dir: testAuthDir });
}, 500);

setTimeout(() => {
  console.log('2. Testing get_status...');
  sendCommand('test-status', 'get_status');
}, 1000);

setTimeout(() => {
  console.log('3. Testing invalid-command rejection...');
  sendCommand('test-invalid', 'not_a_real_action');
}, 1500);

setTimeout(() => {
  console.log('\n=== TEST VERIFICATION SUMMARY ===');
  console.log('Daemon Ready Event:', testResults.readyEvent ? 'PASS' : 'FAIL');
  console.log('Init Response:', testResults.initSuccess ? 'PASS' : 'FAIL');
  console.log('Get Status Response:', testResults.statusResponse ? 'PASS' : 'FAIL');
  console.log('Invalid Command Rejected:', testResults.unknownActionRejected ? 'PASS' : 'FAIL');

  daemon.stdin.end();
  try { daemon.kill(); } catch (_) {}
  try { fs.rmSync(testAuthDir, { recursive: true, force: true }); } catch (_) {}

  const allPassed = testResults.readyEvent && testResults.initSuccess && testResults.statusResponse && testResults.unknownActionRejected;
  console.log('\nALL TESTS PASSED:', allPassed);
  process.exit(allPassed ? 0 : 1);
}, 3000);
