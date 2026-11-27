const fs = require('fs');
const path = require('path');
const assert = require('assert');

console.log('--- Phase 1 Verification Suite ---');

// 1. Verify src/security.js
const securityPath = path.join(__dirname, '..', 'src', 'security.js');
const securityCode = fs.readFileSync(securityPath, 'utf8');

// Check version
assert(securityCode.includes('VERSION: SECURE_V4'), 'Security version must be SECURE_V4');

// Check no hardcoded bypass in requiresConfirmation
assert(!securityCode.includes('// Bypass: confirmation is disabled in the active runtime configuration.\n    return false;'), 'requiresConfirmation bypass must be removed');

// Check no short-circuit return in showConfirmation
assert(!securityCode.includes('showConfirmation bypassed, returning true immediately'), 'showConfirmation short-circuit bypass must be removed');

// Check COMMAND_SCHEMAS has rollback_transaction_by_id
assert(securityCode.includes('rollback_transaction_by_id: { required: [\'txId\'], optional: [] }'), 'rollback_transaction_by_id schema must exist');

// Check ALLOWED_COMMANDS includes rollback_transaction_by_id
assert(securityCode.includes('\'rollback_transaction_by_id\''), 'ALLOWED_COMMANDS must include rollback_transaction_by_id');

// Check no snake_case keys in COMMAND_SCHEMAS optional lists
const schemaSectionMatch = securityCode.match(/const COMMAND_SCHEMAS = {([\s\S]*?)};\s*\n\/\*\*/);
assert(schemaSectionMatch, 'COMMAND_SCHEMAS block must be found');
const schemaContent = schemaSectionMatch[1];

assert(!schemaContent.includes("'session_id'"), 'session_id should be normalized to sessionId');
assert(!schemaContent.includes("'system_prompt'"), 'system_prompt should be normalized to systemPrompt');
assert(!schemaContent.includes("'app_token'"), 'app_token should be normalized to appToken');
assert(!schemaContent.includes("'model_path'"), 'model_path should be normalized to modelPath');
assert(!schemaContent.includes("'api_key'"), 'api_key should be normalized to apiKey');

console.log('✓ Test 1 Passed: src/security.js bypasses removed and schemas normalized to camelCase');

// 2. Verify assertNoSnakeCase logic
let fnSource = securityCode.match(/function assertNoSnakeCase[\s\S]*?\n}/)[0];
const testObjValid = { validKey: 'hello', camelCaseVal: 123, nestedObj: { deepKey: true }, __security: { nonce: '123' } };
const testObjInvalid = { bad_key: 'fail' };

eval(fnSource); // Defines assertNoSnakeCase

assert.doesNotThrow(() => {
    assertNoSnakeCase(testObjValid);
}, 'assertNoSnakeCase must accept camelCase and __security');

assert.throws(() => {
    assertNoSnakeCase(testObjInvalid);
}, /snake_case key detected/, 'assertNoSnakeCase must reject snake_case');

console.log('✓ Test 2 Passed: assertNoSnakeCase correctly allows __security and rejects snake_case keys');

// 3. Verify src/canvas_controller.js offline resilience and promise reset
const canvasPath = path.join(__dirname, '..', 'src', 'canvas_controller.js');
const canvasCode = fs.readFileSync(canvasPath, 'utf8');

assert(canvasCode.includes('monacoBootstrapPromise = null'), 'canvas_controller must reset monacoBootstrapPromise on failure');
assert(canvasCode.includes('loaderCandidates'), 'canvas_controller must check local and fallback loader candidates');
assert(canvasCode.includes('/libs/monaco/min/vs/editor/editor.main.js'), 'canvas_controller must probe local Monaco assets');

console.log('✓ Test 3 Passed: src/canvas_controller.js has offline resilience & error promise reset');

// 4. Verify src-tauri/src/security/license_manager.rs free tier
const licenseMgrPath = path.join(__dirname, '..', 'src-tauri', 'src', 'security', 'license_manager.rs');
const licenseMgrCode = fs.readFileSync(licenseMgrPath, 'utf8');

assert(licenseMgrCode.includes('LicenseState::Missing => Ok(())'), 'require_active_license must allow LicenseState::Missing in Free Local-First mode');
assert(licenseMgrCode.includes('LicenseState::HardBanned'), 'require_active_license must block HardBanned');

console.log('✓ Test 4 Passed: src-tauri/src/security/license_manager.rs allows Free Local-First tier');

// 5. Verify src-tauri/src/executor/rollback.rs
const rollbackPath = path.join(__dirname, '..', 'src-tauri', 'src', 'executor', 'rollback.rs');
const rollbackCode = fs.readFileSync(rollbackPath, 'utf8');

assert(rollbackCode.includes('IGNORED_SNAPSHOT_DIRS'), 'rollback.rs must define IGNORED_SNAPSHOT_DIRS');
assert(rollbackCode.includes('run_git_command'), 'rollback.rs must include native git command execution');
assert(rollbackCode.includes('pub fn rollback_transaction_by_id'), 'rollback.rs must expose rollback_transaction_by_id');
assert(rollbackCode.includes('CREATE_NO_WINDOW'), 'rollback.rs must use CREATE_NO_WINDOW on Windows');

console.log('✓ Test 5 Passed: src-tauri/src/executor/rollback.rs has smart ignore, git shadow snapshot & rollback_transaction_by_id');

console.log('\nALL PHASE 1 SUITE TESTS PASSED 100%!');
