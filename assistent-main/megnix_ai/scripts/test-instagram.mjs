// scripts/test-instagram.mjs
// Automated verification test suite for Instagram daemon bridge

import cp from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';

console.log('=== RUNNING INSTAGRAM INTEGRATION TESTS ===\n');

const testSessionDir = path.join(process.cwd(), '.test_ig_suite_session');
try { fs.rmSync(testSessionDir, { recursive: true, force: true }); } catch (_) {}

const daemon = cp.spawn('node', ['scripts/ig-bridge.mjs'], {
  stdio: ['pipe', 'pipe', 'inherit']
});

let testResults = {
  readyEvent: false,
  initSuccess: false,
  statusResponse: false,
  disconnectResponse: false,
  loginValidationResponse: false,
  sessionValidationResponse: false,
};

daemon.stdout.on('data', (chunk) => {
  const lines = chunk.toString().split('\n').filter(Boolean);
  for (const line of lines) {
    try {
      const msg = JSON.parse(line);
      console.log('  [IPC EVENT]', msg.type, msg.event || msg.id || '', msg.status || msg.error || '');

      if (msg.event === 'ready') {
        testResults.readyEvent = true;
      }

      if (msg.type === 'response' && msg.id === 'test-init') {
        testResults.initSuccess = msg.success;
      }

      if (msg.type === 'response' && msg.id === 'test-status') {
        testResults.statusResponse = msg.success;
      }

      if (msg.type === 'response' && msg.id === 'test-login-val') {
        if (!msg.success && (msg.error?.includes('Missing username or password') || msg.error?.includes('linked Facebook account'))) {
          testResults.loginValidationResponse = true;
        }
      }

      if (msg.type === 'response' && msg.id === 'test-session-val') {
        if (!msg.success && msg.error?.includes('Please provide a valid Instagram sessionid')) {
          testResults.sessionValidationResponse = true;
        }
      }

      if (msg.type === 'response' && msg.id === 'test-disconnect') {
        testResults.disconnectResponse = msg.success;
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
// 3. Send invalid login (test validation error handling)
// 4. Send disconnect
setTimeout(() => {
  console.log('1. Testing init...');
  sendCommand('test-init', 'init', { session_dir: testSessionDir });
}, 500);

setTimeout(() => {
  console.log('2. Testing get_status...');
  sendCommand('test-status', 'get_status');
}, 1000);

setTimeout(() => {
  console.log('3. Testing login validation error handling...');
  sendCommand('test-login-val', 'login', { session_dir: testSessionDir });
}, 1500);

setTimeout(() => {
  console.log('4. Testing sessionid validation...');
  sendCommand('test-session-val', 'login_with_session_id', { session_dir: testSessionDir });
}, 2000);

setTimeout(() => {
  console.log('5. Testing disconnect...');
  sendCommand('test-disconnect', 'disconnect');
}, 3500);

setTimeout(() => {
  console.log('\n=== TEST VERIFICATION SUMMARY ===');
  console.log('Daemon Ready Event:', testResults.readyEvent ? 'PASS' : 'FAIL');
  console.log('Init Response:', testResults.initSuccess ? 'PASS' : 'FAIL');
  console.log('Get Status Response:', testResults.statusResponse ? 'PASS' : 'FAIL');
  console.log('Login Validation Response:', testResults.loginValidationResponse ? 'PASS' : 'FAIL');
  console.log('Session Cookie Validation Response:', testResults.sessionValidationResponse ? 'PASS' : 'FAIL');
  console.log('Disconnect Response:', testResults.disconnectResponse ? 'PASS' : 'FAIL');

  daemon.stdin.end();
  try { daemon.kill(); } catch (_) {}
  try { fs.rmSync(testSessionDir, { recursive: true, force: true }); } catch (_) {}

  const allPassed = testResults.readyEvent && testResults.initSuccess && testResults.statusResponse && testResults.loginValidationResponse && testResults.sessionValidationResponse && testResults.disconnectResponse;
  console.log('\nALL TESTS PASSED:', allPassed);
  process.exit(allPassed ? 0 : 1);
}, 5500);
