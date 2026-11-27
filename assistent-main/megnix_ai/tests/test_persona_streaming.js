import assert from 'node:assert';

// 1. Test unwrapEventPayload behavior with wrapped and raw events
function unwrapEventPayload(event) {
  if (!event) return { sessionId: null, querySessionId: null, payload: null };
  if (event.sessionId !== undefined || event.querySessionId !== undefined) {
    return {
      sessionId: event.sessionId,
      querySessionId: event.querySessionId,
      payload: event.payload
    };
  }
  if (event._rawWrapper) {
    return {
      sessionId: event._rawWrapper.session_id || null,
      querySessionId: event._rawWrapper.query_session_id || null,
      payload: event._rawWrapper.payload !== undefined ? event._rawWrapper.payload : event.payload
    };
  }

  let raw = event.payload;
  if (typeof raw === 'string') {
    try {
      raw = JSON.parse(raw);
    } catch (_) {}
  }
  let sessionId = null;
  let querySessionId = null;
  let payload = raw;

  if (raw && typeof raw === 'object') {
    if ('session_id' in raw || 'query_session_id' in raw) {
      sessionId = raw.session_id || null;
      querySessionId = raw.query_session_id || null;
      payload = raw.payload !== undefined ? raw.payload : raw;
    }
  }

  if (typeof payload === 'string') {
    try {
      const nested = JSON.parse(payload);
      if (nested && typeof nested === 'object' && ('session_id' in nested || 'query_session_id' in nested)) {
        sessionId = nested.session_id || sessionId;
        querySessionId = nested.query_session_id || querySessionId;
        payload = nested.payload !== undefined ? nested.payload : payload;
      }
    } catch (_) {}
  }

  return { sessionId, querySessionId, payload };
}

// Test Case 1: Wrapped Tauri payload (the root cause bug)
const wrappedTauriEvent = {
  event: 'char-response',
  id: 42,
  payload: {
    session_id: 'sess-123',
    query_session_id: 'query-abc',
    payload: 'Hello world'
  }
};
const unwrapped1 = unwrapEventPayload(wrappedTauriEvent);
assert.strictEqual(unwrapped1.payload, 'Hello world');
assert.strictEqual(unwrapped1.querySessionId, 'query-abc');
assert.strictEqual(unwrapped1.sessionId, 'sess-123');

// Test Case 2: Stringified wrapped JSON
const stringifiedWrappedEvent = {
  event: 'char-thinking',
  payload: JSON.stringify({
    session_id: null,
    query_session_id: 'query-abc',
    payload: 'Thinking: analyzing context'
  })
};
const unwrapped2 = unwrapEventPayload(stringifiedWrappedEvent);
assert.strictEqual(unwrapped2.payload, 'Thinking: analyzing context');
assert.strictEqual(unwrapped2.querySessionId, 'query-abc');

// Test Case 3: Raw string event (legacy / unwrapped)
const rawEvent = {
  event: 'char-response',
  payload: 'Direct text'
};
const unwrapped3 = unwrapEventPayload(rawEvent);
assert.strictEqual(unwrapped3.payload, 'Direct text');

// Test Case 4: Zero text / empty payload
const emptyEvent = {
  event: 'char-response',
  payload: {
    session_id: null,
    query_session_id: 'query-abc',
    payload: ''
  }
};
const unwrapped4 = unwrapEventPayload(emptyEvent);
assert.strictEqual(unwrapped4.payload, '');

console.log('✅ All persona streaming & unwrapEventPayload tests passed!');
