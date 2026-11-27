// scripts/ig-bridge.mjs
// Instagram Embedded Session daemon for Megnix AI.
// Communicates with Rust backend via JSON-RPC over stdin/stdout.

import { IgApiClient } from 'instagram-private-api';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';

const ig = new IgApiClient();
let currentStatus = 'disconnected';
let currentUser = null;
let sessionDir = null;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Helper: send structured single-line JSON event to Rust
function emitEvent(event, data = {}) {
  const payload = { type: 'event', event, timestamp: Date.now(), ...data };
  process.stdout.write(JSON.stringify(payload) + '\n');
}

// Helper: send structured single-line JSON response to Rust
function sendResponse(id, success, dataOrError) {
  const payload = { type: 'response', id, success };
  if (success) {
    payload.data = dataOrError;
  } else {
    payload.error = typeof dataOrError === 'string' ? dataOrError : dataOrError?.message || String(dataOrError);
  }
  process.stdout.write(JSON.stringify(payload) + '\n');
}

// ── Session Persistence ─────────────────────────────────────────────────────

function getSessionPath() {
  return sessionDir ? path.join(sessionDir, 'ig_session.json') : null;
}

async function saveSession() {
  const sp = getSessionPath();
  if (!sp) return;
  try {
    const serialized = await ig.state.serialize();
    // Remove non-serializable keys
    delete serialized.constants;
    delete serialized.supportedCapabilities;
    fs.mkdirSync(path.dirname(sp), { recursive: true });
    fs.writeFileSync(sp, JSON.stringify(serialized), 'utf8');
  } catch (_) {}
}

async function loadSession() {
  const sp = getSessionPath();
  if (!sp || !fs.existsSync(sp)) return false;
  try {
    const raw = fs.readFileSync(sp, 'utf8');
    const state = JSON.parse(raw);
    await ig.state.deserialize(state);
    return true;
  } catch (_) {
    return false;
  }
}

// ── Command Handlers ────────────────────────────────────────────────────────

const handlers = {
  // 1. Initialize: try to resume saved session
  async init(params) {
    sessionDir = params?.session_dir || path.join(process.cwd(), '.ig_session');
    const loaded = await loadSession();
    if (loaded) {
      try {
        const userInfo = await ig.account.currentUser();
        currentUser = {
          pk: String(userInfo.pk),
          username: userInfo.username,
          full_name: userInfo.full_name,
          profile_pic_url: userInfo.profile_pic_url || null,
        };
        currentStatus = 'connected';
        emitEvent('status', { status: 'connected', user: currentUser });
        return { status: 'connected', user: currentUser };
      } catch (_) {
        currentStatus = 'disconnected';
        return { status: 'disconnected', reason: 'session_expired' };
      }
    }
    currentStatus = 'disconnected';
    return { status: 'disconnected' };
  },

  // Disconnect / Clear session
  async disconnect() {
    currentUser = null;
    currentStatus = 'disconnected';
    const sp = getSessionPath();
    if (sp && fs.existsSync(sp)) {
      try { fs.unlinkSync(sp); } catch (_) {}
    }
    emitEvent('status', { status: 'disconnected' });
    return { status: 'disconnected' };
  },

  // 2. Login with username + password
  async login(params) {
    const { username, password } = params || {};
    if (!username || !password) throw new Error('Missing username or password');

    sessionDir = params?.session_dir || sessionDir || path.join(process.cwd(), '.ig_session');
    ig.state.generateDevice(username);

    currentStatus = 'authenticating';
    emitEvent('status', { status: 'authenticating' });

    try {
      const auth = await ig.account.login(username, password);
      currentUser = {
        pk: String(auth.pk),
        username: auth.username,
        full_name: auth.full_name,
        profile_pic_url: auth.profile_pic_url || null,
      };
      currentStatus = 'connected';
      await saveSession();
      emitEvent('status', { status: 'connected', user: currentUser });
      return { status: 'connected', user: currentUser };
    } catch (err) {
      if (err.name === 'IgCheckpointError') {
        // Checkpoint challenge required
        await ig.challenge.auto(true);
        currentStatus = 'awaiting_checkpoint';
        emitEvent('status', { status: 'awaiting_checkpoint', message: 'Instagram sent a verification code to your email/phone.' });
        return { status: 'awaiting_checkpoint', message: 'Verification code sent. Use submit_checkpoint.' };
      }
      if (err.name === 'IgLoginTwoFactorRequiredError') {
        const twoFactorInfo = err.response?.body?.two_factor_info;
        const tfi = twoFactorInfo?.two_factor_identifier || '';
        const phoneMask = twoFactorInfo?.obfuscated_phone_number || '';
        currentStatus = 'awaiting_2fa';
        emitEvent('status', { status: 'awaiting_2fa', two_factor_identifier: tfi, phone_mask: phoneMask });
        return { status: 'awaiting_2fa', two_factor_identifier: tfi, phone_mask: phoneMask };
      }
      currentStatus = 'error';
      let userMsg = err.message || String(err);
      if (userMsg.includes('linked Facebook account') || userMsg.includes('400 Bad Request')) {
        userMsg = 'This Instagram account is linked to Facebook. Please switch to the "Session Cookie" tab and enter your sessionid.';
      }
      emitEvent('status', { status: 'error', message: userMsg });
      throw new Error(userMsg);
    }
  },

  // 2b. Login via Direct Session Cookie (sessionid)
  async login_with_session_id(params) {
    const rawSessionId = params?.session_id || params?.sessionId || '';
    const inputStr = rawSessionId.trim().replace(/^['"]|['"]$/g, '');
    if (!inputStr) throw new Error('Please provide a valid Instagram sessionid cookie.');

    sessionDir = params?.session_dir || sessionDir || path.join(process.cwd(), '.ig_session');

    // Extract numeric user ID if sessionid has standard IG format: 123456789%3A...
    let usernameStr = 'user_' + Date.now();
    const cleanVal = inputStr.includes('sessionid=') ? inputStr.split('sessionid=')[1].split(';')[0].trim() : inputStr.trim();

    if (cleanVal.includes('%3A') || cleanVal.includes(':')) {
      const parts = cleanVal.split(/%3A|:/);
      if (parts[0] && /^\d+$/.test(parts[0])) {
        usernameStr = 'user_' + parts[0];
        try { ig.state.cookieUserId = parts[0]; } catch (_) {}
      }
    }
    ig.state.generateDevice(usernameStr);

    currentStatus = 'authenticating';
    emitEvent('status', { status: 'authenticating' });

    try {
      const setCookieUrl = (str, url) => {
        if (ig.state?.cookieJar?._jar?.setCookieSync) {
          ig.state.cookieJar._jar.setCookieSync(str, url);
        } else if (ig.state?.cookieJar?.setCookie) {
          ig.state.cookieJar.setCookie(str, url);
        } else {
          throw new Error(`ig.state.cookieJar is ${typeof ig.state?.cookieJar} (keys: ${Object.keys(ig.state || {}).join(',')}). Cannot inject session cookie.`);
        }
      };

      // Handle multi-cookie header string (e.g. sessionid=...; ds_user_id=...)
      const pairs = inputStr.split(';').map((p) => p.trim()).filter(Boolean);
      let setAny = false;
      for (const pair of pairs) {
        if (pair.includes('=')) {
          const [k, ...vParts] = pair.split('=');
          const key = k.trim();
          const val = vParts.join('=').trim();
          if (key && val) {
            const cookieStr = `${key}=${val}; Domain=.instagram.com; Path=/; Secure; HttpOnly`;
            setCookieUrl(cookieStr, 'https://instagram.com');
            setCookieUrl(cookieStr, 'https://www.instagram.com');
            setAny = true;
          }
        }
      }

      if (!setAny) {
        const cookieStr = `sessionid=${cleanVal}; Domain=.instagram.com; Path=/; Secure; HttpOnly`;
        setCookieUrl(cookieStr, 'https://instagram.com');
        setCookieUrl(cookieStr, 'https://www.instagram.com');
      }

      const userInfo = await ig.account.currentUser();
      currentUser = {
        pk: String(userInfo.pk),
        username: userInfo.username,
        full_name: userInfo.full_name,
        profile_pic_url: userInfo.profile_pic_url || null,
      };
      currentStatus = 'connected';
      await saveSession();
      emitEvent('status', { status: 'connected', user: currentUser });
      return { status: 'connected', user: currentUser };
    } catch (err) {
      currentStatus = 'error';
      const errMsg = `Invalid or expired sessionid cookie: ${err.message || String(err)}`;
      emitEvent('status', { status: 'error', message: errMsg });
      throw new Error(errMsg);
    }
  },

  // 3. Submit 2FA verification code
  async submit_2fa(params) {
    const { code, two_factor_identifier, verification_method } = params || {};
    if (!code) throw new Error('Missing 2FA code');

    try {
      const auth = await ig.account.twoFactorLogin({
        username: ig.state.cookieUserId || params?.username || '',
        verificationCode: code,
        twoFactorIdentifier: two_factor_identifier || '',
        verificationMethod: verification_method || '1',
        trustThisDevice: '1',
      });
      currentUser = {
        pk: String(auth.pk),
        username: auth.username,
        full_name: auth.full_name,
        profile_pic_url: auth.profile_pic_url || null,
      };
      currentStatus = 'connected';
      await saveSession();
      emitEvent('status', { status: 'connected', user: currentUser });
      return { status: 'connected', user: currentUser };
    } catch (err) {
      currentStatus = 'error';
      emitEvent('status', { status: 'error', message: err.message });
      throw err;
    }
  },

  // 3b. Submit checkpoint verification code (email/SMS)
  async submit_checkpoint(params) {
    const { code } = params || {};
    if (!code) throw new Error('Missing checkpoint verification code');

    try {
      await ig.challenge.sendSecurityCode(code);
      const userInfo = await ig.account.currentUser();
      currentUser = {
        pk: String(userInfo.pk),
        username: userInfo.username,
        full_name: userInfo.full_name,
        profile_pic_url: userInfo.profile_pic_url || null,
      };
      currentStatus = 'connected';
      await saveSession();
      emitEvent('status', { status: 'connected', user: currentUser });
      return { status: 'connected', user: currentUser };
    } catch (err) {
      currentStatus = 'error';
      emitEvent('status', { status: 'error', message: err.message });
      throw err;
    }
  },

  // 4. Get current status
  async get_status() {
    return { status: currentStatus, user: currentUser, session_dir: sessionDir };
  },

  // 5. Disconnect / logout
  async disconnect() {
    try {
      await ig.account.logout();
    } catch (_) {}
    currentStatus = 'disconnected';
    currentUser = null;
    const sp = getSessionPath();
    if (sp && fs.existsSync(sp)) {
      try { fs.rmSync(path.dirname(sp), { recursive: true, force: true }); } catch (_) {}
    }
    emitEvent('status', { status: 'disconnected', reason: 'user_logout' });
    return { status: 'disconnected' };
  },

  // ── DM Operations ──────────────────────────────────────────────────────────

  // 6. Get Direct Inbox (recent DM threads)
  async get_direct_inbox(params) {
    const feed = ig.feed.directInbox();
    const threads = await feed.items();
    const limit = Number(params?.limit) || 20;
    return {
      threads: threads.slice(0, limit).map((t) => ({
        thread_id: t.thread_id,
        thread_title: t.thread_title || '',
        users: (t.users || []).map((u) => ({ pk: String(u.pk), username: u.username, full_name: u.full_name })),
        last_activity_at: t.last_activity_at,
        is_group: (t.users || []).length > 1,
        has_newer: t.has_newer,
        read_state: t.read_state,
        last_item: t.items?.[0] ? { text: t.items[0].text, timestamp: t.items[0].timestamp, item_type: t.items[0].item_type } : null,
      })),
    };
  },

  // 7. Get thread messages
  async get_thread_messages(params) {
    const threadId = params?.thread_id;
    if (!threadId) throw new Error("Missing 'thread_id' parameter");
    const feed = ig.feed.directThread({ thread_id: threadId, oldest_cursor: undefined });
    const items = await feed.items();
    const limit = Number(params?.limit) || 20;
    return {
      messages: items.slice(0, limit).map((m) => ({
        item_id: m.item_id,
        user_id: String(m.user_id),
        timestamp: m.timestamp,
        item_type: m.item_type,
        text: m.text || null,
        media_url: m.media?.image_versions2?.candidates?.[0]?.url || null,
      })),
    };
  },

  // 8. Get unread messages summary
  async get_unread_messages(params) {
    const feed = ig.feed.directInbox();
    const threads = await feed.items();
    const limitPerThread = Number(params?.limit_per_thread) || 5;
    const unread = [];
    for (const t of threads) {
      if (t.read_state === 0 || (t.items && t.items.length > 0)) {
        unread.push({
          thread_id: t.thread_id,
          thread_title: t.thread_title || (t.users || []).map((u) => u.username).join(', '),
          recent_messages: (t.items || []).slice(0, limitPerThread).map((m) => ({
            text: m.text || `[${m.item_type}]`,
            user_id: String(m.user_id),
            timestamp: m.timestamp,
          })),
        });
      }
    }
    return { unread_threads: unread.slice(0, 20) };
  },

  // 9. Send direct message
  async send_direct_message(params) {
    const { recipient, text } = params || {};
    if (!recipient || !text) throw new Error("Missing 'recipient' or 'text'");

    // ponytail: lookup by username if not a numeric pk
    let userPk = recipient;
    if (!/^\d+$/.test(recipient)) {
      const searchResults = await ig.user.searchExact(recipient);
      userPk = String(searchResults.pk);
    }

    const thread = ig.entity.directThread([userPk]);
    const result = await thread.broadcastText(text);
    return { success: true, thread_id: result.thread_id || null, item_id: result.item_id || null };
  },

  // 10. Send direct media (photo)
  async send_direct_media(params) {
    const { recipient, file_path, caption } = params || {};
    if (!recipient || !file_path) throw new Error("Missing 'recipient' or 'file_path'");

    let userPk = recipient;
    if (!/^\d+$/.test(recipient)) {
      const searchResults = await ig.user.searchExact(recipient);
      userPk = String(searchResults.pk);
    }

    const photoBuffer = fs.readFileSync(file_path);
    const thread = ig.entity.directThread([userPk]);
    const result = await thread.broadcastPhoto({ file: photoBuffer });
    return { success: true, thread_id: result.thread_id || null };
  },

  // ── Profile & Search ───────────────────────────────────────────────────────

  // 11. Search users
  async search_users(params) {
    const query = params?.query || '';
    if (!query) throw new Error("Missing 'query' parameter");
    const results = await ig.user.search(query);
    return {
      users: (results.users || []).slice(0, 20).map((u) => ({
        pk: String(u.pk),
        username: u.username,
        full_name: u.full_name,
        is_private: u.is_private,
        is_verified: u.is_verified,
        profile_pic_url: u.profile_pic_url,
      })),
    };
  },

  // 12. Get user profile
  async get_user_profile(params) {
    const username = params?.username;
    if (!username) throw new Error("Missing 'username' parameter");
    const userId = await ig.user.getIdByUsername(username);
    const info = await ig.user.info(userId);
    return {
      pk: String(info.pk),
      username: info.username,
      full_name: info.full_name,
      biography: info.biography,
      follower_count: info.follower_count,
      following_count: info.following_count,
      media_count: info.media_count,
      is_private: info.is_private,
      is_verified: info.is_verified,
      profile_pic_url: info.hd_profile_pic_url_info?.url || info.profile_pic_url,
      external_url: info.external_url || null,
    };
  },

  // 13. Get user posts
  async get_user_posts(params) {
    const username = params?.username;
    if (!username) throw new Error("Missing 'username' parameter");
    const userId = await ig.user.getIdByUsername(username);
    const feed = ig.feed.user(userId);
    const items = await feed.items();
    const limit = Number(params?.limit) || 12;
    return {
      posts: items.slice(0, limit).map((p) => ({
        pk: String(p.pk),
        media_type: p.media_type,
        caption: p.caption?.text || '',
        like_count: p.like_count,
        comment_count: p.comment_count,
        taken_at: p.taken_at,
        image_url: p.image_versions2?.candidates?.[0]?.url || null,
      })),
    };
  },

  // 14. Get feed timeline
  async get_feed_timeline(params) {
    const feed = ig.feed.timeline();
    const items = await feed.items();
    const limit = Number(params?.limit) || 20;
    return {
      posts: items.slice(0, limit).map((p) => ({
        pk: String(p.pk),
        user: { username: p.user?.username, full_name: p.user?.full_name },
        caption: p.caption?.text || '',
        like_count: p.like_count,
        comment_count: p.comment_count,
        taken_at: p.taken_at,
        image_url: p.image_versions2?.candidates?.[0]?.url || null,
      })),
    };
  },

  // 15. Post comment on a media
  async post_comment(params) {
    const { media_id, text } = params || {};
    if (!media_id || !text) throw new Error("Missing 'media_id' or 'text'");
    const result = await ig.media.comment({ mediaId: media_id, text });
    return { success: true, comment_id: String(result.pk), text: result.text };
  },

  // 16. Like/unlike a post
  async like_post(params) {
    const { media_id, action } = params || {};
    if (!media_id) throw new Error("Missing 'media_id'");
    if (action === 'unlike') {
      await ig.media.unlike({ mediaId: media_id, moduleInfo: { module_name: 'feed_timeline' } });
    } else {
      await ig.media.like({ mediaId: media_id, moduleInfo: { module_name: 'feed_timeline' } });
    }
    return { success: true, action: action || 'like' };
  },

  // 17. Bulk DM broadcast with anti-spam delay
  async send_bulk_direct_messages(params) {
    const { recipients, text, delay_seconds } = params || {};
    if (!recipients || !Array.isArray(recipients) || !text) {
      throw new Error("Missing 'recipients' array or 'text'");
    }
    const delayMs = (Number(delay_seconds) || 3) * 1000;
    const results = [];
    for (const recipient of recipients) {
      try {
        let userPk = recipient;
        if (!/^\d+$/.test(recipient)) {
          const searchResults = await ig.user.searchExact(recipient);
          userPk = String(searchResults.pk);
        }
        const thread = ig.entity.directThread([userPk]);
        const result = await thread.broadcastText(text);
        results.push({ recipient, success: true, thread_id: result.thread_id || null });
      } catch (err) {
        results.push({ recipient, success: false, error: err.message });
      }
      // ponytail: anti-spam jitter (2-5s range around target delay)
      const jitter = delayMs + Math.floor(Math.random() * 2000) - 1000;
      await sleep(Math.max(2000, jitter));
    }
    return { sent: results.length, results };
  },
};

// ── Stdin JSON-RPC Listener ─────────────────────────────────────────────────

const rl = readline.createInterface({ input: process.stdin, terminal: false });

rl.on('line', async (line) => {
  let parsed;
  try {
    parsed = JSON.parse(line.trim());
  } catch (_) {
    return;
  }

  const { id, action, params } = parsed;
  if (!action || !id) return;

  const handler = handlers[action];
  if (!handler) {
    sendResponse(id, false, `Unknown action: ${action}`);
    return;
  }

  try {
    const result = await handler(params || {});
    sendResponse(id, true, result);
  } catch (err) {
    sendResponse(id, false, err.message || String(err));
  }
});

rl.on('close', () => process.exit(0));

// Signal ready
emitEvent('ready', { pid: process.pid });
