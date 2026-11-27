import assert from 'node:assert';

// Import or recreate the unwrapLiveStreamEvent logic for testing
function unwrapLiveStreamEvent(event) {
  if (!event) return { text: null, status: null, isError: false, querySessionId: null, sessionId: null };

  let raw = event.payload !== undefined ? event.payload : event;

  // If double-wrapped or serialized JSON
  if (typeof raw === 'string') {
    const trimmed = raw.trim();
    if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('"') && trimmed.endsWith('"'))) {
      try {
        raw = JSON.parse(trimmed);
      } catch (_) {}
    }
  }

  let sessionId = null;
  let querySessionId = null;
  let innerPayload = raw;

  if (raw && typeof raw === 'object') {
    if ('session_id' in raw || 'query_session_id' in raw) {
      sessionId = raw.session_id || null;
      querySessionId = raw.query_session_id || null;
      innerPayload = raw.payload !== undefined ? raw.payload : raw;
    }
  }

  // If innerPayload is also a stringified JSON
  if (typeof innerPayload === 'string') {
    const trimmed = innerPayload.trim();
    if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('"') && trimmed.endsWith('"'))) {
      try {
        innerPayload = JSON.parse(trimmed);
      } catch (_) {}
    }
  }

  if (typeof innerPayload === 'string') {
    return { text: innerPayload, status: null, isError: false, querySessionId, sessionId };
  }

  if (innerPayload && typeof innerPayload === 'object') {
    if (innerPayload.Status !== undefined && typeof innerPayload.Status === 'string') {
      return { text: null, status: innerPayload.Status, isError: false, querySessionId, sessionId };
    }
    if (innerPayload.Event !== undefined || innerPayload.Timing !== undefined) {
      return { text: null, status: null, isError: false, querySessionId, sessionId };
    }
    if (innerPayload.Error !== undefined) {
      return { text: String(innerPayload.Error), status: null, isError: true, querySessionId, sessionId };
    }

    const possibleText = innerPayload.Text ?? innerPayload.text ?? innerPayload.content ?? innerPayload.delta ?? innerPayload.chunk ?? null;
    if (possibleText !== null && possibleText !== undefined) {
      return { text: String(possibleText), status: null, isError: false, querySessionId, sessionId };
    }
  }

  // Never return an object or [object Object]
  return { text: null, status: null, isError: false, querySessionId, sessionId };
}

// 1. Test Wrapped Tauri Payload with { Text: "Hello" }
const e1 = {
  event: 'chat-response',
  payload: {
    session_id: 's1',
    query_session_id: 'q1',
    payload: { Text: 'Hello ' }
  }
};
const res1 = unwrapLiveStreamEvent(e1);
assert.strictEqual(res1.text, 'Hello ');
assert.strictEqual(res1.querySessionId, 'q1');
assert.strictEqual(res1.sessionId, 's1');

// 2. Test Wrapped Tauri Payload with direct string payload
const e2 = {
  event: 'chat-response',
  payload: {
    session_id: 's2',
    query_session_id: 'q2',
    payload: 'world!'
  }
};
const res2 = unwrapLiveStreamEvent(e2);
assert.strictEqual(res2.text, 'world!');

// 3. Test Object with Text property (direct unwrapped event)
const e3 = {
  event: 'chat-response',
  payload: { Text: 'Direct ' }
};
const res3 = unwrapLiveStreamEvent(e3);
assert.strictEqual(res3.text, 'Direct ');

// 4. Test Stringified JSON wrapper
const e4 = {
  event: 'chat-response',
  payload: JSON.stringify({
    session_id: 's4',
    query_session_id: 'q4',
    payload: { Text: 'from json' }
  })
};
const res4 = unwrapLiveStreamEvent(e4);
assert.strictEqual(res4.text, 'from json');

// 5. Test Status message (should NOT produce text, but return status)
const e5 = {
  event: 'chat-response',
  payload: {
    session_id: 's5',
    query_session_id: 'q5',
    payload: { Status: 'Thinking...' }
  }
};
const res5 = unwrapLiveStreamEvent(e5);
assert.strictEqual(res5.text, null);
assert.strictEqual(res5.status, 'Thinking...');

// 6. Test Unrecognized generic object (must NEVER return [object Object])
const e6 = {
  event: 'chat-response',
  payload: {
    session_id: 's6',
    query_session_id: 'q6',
    payload: { unkownKey: 123 }
  }
};
const res6 = unwrapLiveStreamEvent(e6);
assert.strictEqual(res6.text, null);
assert.notStrictEqual(res6.text, '[object Object]');

// 7. Test Direct primitive string
const e7 = {
  event: 'chat-response',
  payload: 'simple string'
};
const res7 = unwrapLiveStreamEvent(e7);
assert.strictEqual(res7.text, 'simple string');

console.log('✅ All live streaming unwrapLiveStreamEvent tests passed!');
