// scripts/wa-bridge.mjs
// Lightweight, standalone WhatsApp multi-device IPC daemon for Megnix AI.
// Communicates with Rust backend over stdin/stdout using single-line JSON messages.

import makeWASocket, {
  DisconnectReason,
  useMultiFileAuthState,
  fetchLatestBaileysVersion,
  Browsers
} from '@whiskeysockets/baileys';
import QRCode from 'qrcode';
import readline from 'node:readline';
import fs from 'node:fs';
import path from 'node:path';
import pino from 'pino';

// Create a silent logger so internal Baileys logs never corrupt the stdout JSON stream
const logger = pino({ level: 'silent' });

// Built-in in-memory store for chats, contacts, and recent messages
const store = {
  chats: new Map(),
  contacts: new Map(),
  messages: new Map(),

  bind(ev) {
    ev.on('chats.set', ({ chats }) => {
      for (const chat of (chats || [])) {
        if (chat && chat.id) {
          const prev = store.chats.get(chat.id) || {};
          store.chats.set(chat.id, { ...prev, ...chat });
        }
      }
    });
    ev.on('chats.upsert', (chats) => {
      for (const chat of (chats || [])) {
        if (chat && chat.id) {
          const prev = store.chats.get(chat.id) || {};
          store.chats.set(chat.id, { ...prev, ...chat });
        }
      }
    });
    ev.on('chats.update', (updates) => {
      for (const update of (updates || [])) {
        if (update && update.id) {
          const prev = store.chats.get(update.id) || { id: update.id };
          store.chats.set(update.id, { ...prev, ...update });
        }
      }
    });
    ev.on('contacts.set', ({ contacts }) => {
      for (const contact of (contacts || [])) {
        if (contact && contact.id) {
          const prev = store.contacts.get(contact.id) || {};
          store.contacts.set(contact.id, { ...prev, ...contact });
        }
      }
    });
    ev.on('contacts.upsert', (contacts) => {
      for (const contact of (contacts || [])) {
        if (contact && contact.id) {
          const prev = store.contacts.get(contact.id) || {};
          store.contacts.set(contact.id, { ...prev, ...contact });
        }
      }
    });
    ev.on('messages.upsert', ({ messages }) => {
      for (const msg of (messages || [])) {
        if (!msg || !msg.key || !msg.key.remoteJid) continue;
        const jid = msg.key.remoteJid;
        if (!store.messages.has(jid)) {
          store.messages.set(jid, []);
        }
        const list = store.messages.get(jid);
        list.push(msg);
        if (list.length > 50) list.shift();

        const existingChat = store.chats.get(jid) || { id: jid };
        existingChat.timestamp = Number(msg.messageTimestamp) || Math.floor(Date.now() / 1000);
        if (!msg.key.fromMe) {
          existingChat.unreadCount = (existingChat.unreadCount || 0) + 1;
        }
        existingChat.lastMessage = msg;
        store.chats.set(jid, existingChat);
      }
    });
  }
};

let sock = null;
let authState = null;
let saveCreds = null;
let currentStatus = 'disconnected';
let currentUser = null;
let activeAuthDir = null;
let qrRetryCount = 0;
let connectionGeneration = 0;
let reconnectTimer = null;

// Helper: send structured single-line JSON event to Rust
function emitEvent(event, data = {}) {
  const payload = {
    type: 'event',
    event,
    timestamp: Date.now(),
    ...data
  };
  process.stdout.write(JSON.stringify(payload) + '\n');
}

// Helper: send structured single-line JSON response to Rust
function emitResponse(id, success, data = null, error = null) {
  const payload = {
    type: 'response',
    id,
    success,
    data,
    error: error ? String(error) : null,
    timestamp: Date.now()
  };
  process.stdout.write(JSON.stringify(payload) + '\n');
}

// Helper: resolve / normalize input string into a valid WhatsApp JID
function normalizeJid(recipient) {
  if (!recipient || typeof recipient !== 'string') return null;
  const cleaned = recipient.trim();

  // Already a formatted JID
  if (cleaned.endsWith('@s.whatsapp.net') || cleaned.endsWith('@g.us') || cleaned.endsWith('@broadcast')) {
    return cleaned;
  }

  // Pure digits or phone with leading +
  const digitsOnly = cleaned.replace(/[^0-9]/g, '');
  if (digitsOnly.length >= 7) {
    return `${digitsOnly}@s.whatsapp.net`;
  }

  // Try matching against contacts/chats in store
  for (const [jid, contact] of store.contacts.entries()) {
    const name = (contact.name || contact.notify || contact.verifiedName || '').toLowerCase();
    if (name && name.includes(cleaned.toLowerCase())) {
      return jid;
    }
  }

  for (const [jid, chat] of store.chats.entries()) {
    const name = (chat.name || '').toLowerCase();
    if (name && name.includes(cleaned.toLowerCase())) {
      return jid;
    }
  }

  if (digitsOnly.length > 0) {
    return `${digitsOnly}@s.whatsapp.net`;
  }

  return null;
}

// Helper: sleep utility
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// Helper: get simple MIME type for documents/media
function getMimeType(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  switch (ext) {
    case '.pdf': return 'application/pdf';
    case '.doc': return 'application/msword';
    case '.docx': return 'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
    case '.xls': return 'application/vnd.ms-excel';
    case '.xlsx': return 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
    case '.ppt': return 'application/vnd.ms-powerpoint';
    case '.pptx': return 'application/vnd.openxmlformats-officedocument.presentationml.presentation';
    case '.txt': return 'text/plain';
    case '.csv': return 'text/csv';
    case '.zip': return 'application/zip';
    case '.png': return 'image/png';
    case '.jpg':
    case '.jpeg': return 'image/jpeg';
    case '.webp': return 'image/webp';
    case '.mp3': return 'audio/mp3';
    case '.wav': return 'audio/wav';
    case '.ogg':
    case '.opus': return 'audio/ogg';
    case '.mp4': return 'video/mp4';
    default: return 'application/octet-stream';
  }
}

let activePairingCode = null;
let activePairingPhone = null;
let pairingTimeoutTimer = null;

function clearReconnectTimer() {
  if (reconnectTimer) {
    clearTimeout(reconnectTimer);
    reconnectTimer = null;
  }
}

function clearPairingTimeout() {
  if (pairingTimeoutTimer) {
    clearTimeout(pairingTimeoutTimer);
    pairingTimeoutTimer = null;
  }
}

// Invalidate old event handlers before ending a socket. This prevents an
// intentional QR/code refresh from scheduling a second automatic reconnect.
function replaceSocket() {
  connectionGeneration += 1;
  clearReconnectTimer();
  const previousSocket = sock;
  sock = null;
  if (previousSocket) {
    try { previousSocket.end(undefined); } catch (_) {}
  }
  return connectionGeneration;
}

// Initialize session and socket connection
async function initSession(authDir, generation = connectionGeneration + 1) {
  try {
    if (generation > connectionGeneration) {
      connectionGeneration = generation;
    }
    clearReconnectTimer();
    activeAuthDir = authDir;
    if (!fs.existsSync(authDir)) {
      fs.mkdirSync(authDir, { recursive: true });
    }

    const { state, saveCreds: sc } = await useMultiFileAuthState(authDir);
    authState = state;
    saveCreds = sc;

    const { version, isLatest } = await Promise.race([
      fetchLatestBaileysVersion(),
      new Promise((resolve) => setTimeout(() => resolve({ version: [2, 3000, 1043857760], isLatest: false }), 2000))
    ]).catch(() => ({
      version: [2, 3000, 1043857760],
      isLatest: false
    }));

    currentStatus = 'connecting';
    emitEvent('status', { status: 'connecting', version, isLatest });

    const sessionSocket = makeWASocket({
      version,
      logger,
      printQRInTerminal: false,
      auth: authState,
      browser: Browsers.windows('Chrome'),
      syncFullHistory: false,
      generateHighQualityLinkPreview: false
    });

    sock = sessionSocket;
    store.bind(sessionSocket.ev);

    sessionSocket.ev.on('creds.update', (...args) => {
      if (connectionGeneration === generation && sock === sessionSocket) {
        saveCreds(...args);
      }
    });

    sessionSocket.ev.on('connection.update', async (update) => {
      // A replaced socket is no longer allowed to affect state or reconnect.
      if (connectionGeneration !== generation || sock !== sessionSocket) return;
      const { connection, lastDisconnect, qr } = update;

      if (qr && !activePairingCode) {
        qrRetryCount++;
        currentStatus = 'awaiting_qr';
        try {
          const qrDataUrl = await QRCode.toDataURL(qr, {
            margin: 2,
            scale: 6,
            color: { dark: '#000000', light: '#ffffff' }
          });
          emitEvent('qr', { qr_data_url: qrDataUrl, raw_qr: qr, attempt: qrRetryCount });
          emitEvent('status', { status: 'awaiting_qr', qr_data_url: qrDataUrl });
        } catch (qrErr) {
          emitEvent('error', { message: `Failed to render QR Code: ${qrErr.message}` });
        }
      }

      if (connection === 'open') {
        if (pairingTimeoutTimer) {
          clearTimeout(pairingTimeoutTimer);
          pairingTimeoutTimer = null;
        }
        activePairingCode = null;
        activePairingPhone = null;
        currentStatus = 'connected';
        qrRetryCount = 0;
        currentUser = {
          id: sessionSocket.user?.id || '',
          name: sessionSocket.user?.name || sessionSocket.user?.notify || 'WhatsApp User',
          phone: (sessionSocket.user?.id || '').split(':')[0].split('@')[0]
        };
        emitEvent('status', { status: 'connected', user: currentUser });
      }

      if (connection === 'close') {
        const statusCode = lastDisconnect?.error?.output?.statusCode;
        const shouldReconnect = statusCode !== DisconnectReason.loggedOut;
        currentUser = null;

        // If we are currently awaiting pairing code input on the phone, keep pairing state intact!
        if (currentStatus === 'awaiting_code' && activePairingCode) {
          return;
        }

        if (statusCode === DisconnectReason.loggedOut) {
          currentStatus = 'disconnected';
          activePairingCode = null;
          emitEvent('logged_out');
          emitEvent('status', { status: 'disconnected', reason: 'logged_out' });
        } else if (shouldReconnect) {
          currentStatus = 'connecting';
          emitEvent('status', { status: 'connecting', reason: 'reconnect' });
          clearReconnectTimer();
          reconnectTimer = setTimeout(() => {
            reconnectTimer = null;
            if (activeAuthDir && connectionGeneration === generation && sock === sessionSocket) {
              initSession(activeAuthDir, generation).catch((error) => {
                currentStatus = 'error';
                emitEvent('error', { message: `Reconnect failed: ${error.message}` });
              });
            }
          }, 3000);
        } else {
          currentStatus = 'disconnected';
          activePairingCode = null;
          emitEvent('status', { status: 'disconnected', code: statusCode });
        }
      }
    });

    return { status: currentStatus };
  } catch (err) {
    currentStatus = 'error';
    emitEvent('error', { message: `Session initialization error: ${err.message}` });
    throw err;
  }
}

// Command Handlers
const handlers = {
  // 1. Initialize daemon with auth directory (only auto-connect if previous session exists)
  async init(params) {
    const authDir = params?.auth_dir || path.join(process.cwd(), '.wa_auth');
    activeAuthDir = authDir;
    const credsFile = path.join(authDir, 'creds.json');
    if (fs.existsSync(credsFile)) {
      const generation = replaceSocket();
      return await initSession(authDir, generation);
    }
    currentStatus = 'disconnected';
    return { status: 'disconnected' };
  },

  // 2. Explicitly start QR authentication flow
  async start_auth(params) {
    activePairingCode = null;
    activePairingPhone = null;
    clearPairingTimeout();
    const authDir = params?.auth_dir || activeAuthDir || path.join(process.cwd(), '.wa_auth');
    const generation = replaceSocket();

    // Clean unlinked auth state to ensure a fresh QR code is generated by WhatsApp
    const credsFile = path.join(authDir, 'creds.json');
    if (fs.existsSync(credsFile)) {
      try {
        const creds = JSON.parse(fs.readFileSync(credsFile, 'utf8'));
        if (!creds.registered) {
          fs.rmSync(authDir, { recursive: true, force: true });
        }
      } catch (_) {
        try { fs.rmSync(authDir, { recursive: true, force: true }); } catch (_) {}
      }
    }

    return await initSession(authDir, generation);
  },

  // 3. Request 8-character phone pairing code (persisted until user connects or 3 min timeout)
  async request_pairing_code(params) {
    const rawPhone = params?.phone || '';
    const cleanPhone = rawPhone.replace(/[^0-9]/g, '');
    if (!cleanPhone || cleanPhone.length < 7) {
      throw new Error('Please provide a valid phone number with country code (e.g. +12025550123 or +919876543210)');
    }

    activePairingCode = null;
    activePairingPhone = null;
    const authDir = params?.auth_dir || activeAuthDir || path.join(process.cwd(), '.wa_auth');
    clearPairingTimeout();
    const generation = replaceSocket();

    // Clean unlinked auth state to ensure a fresh pairing code is issued
    const credsFile = path.join(authDir, 'creds.json');
    if (fs.existsSync(credsFile)) {
      try {
        const creds = JSON.parse(fs.readFileSync(credsFile, 'utf8'));
        if (!creds.registered) {
          fs.rmSync(authDir, { recursive: true, force: true });
        }
      } catch (_) {
        try { fs.rmSync(authDir, { recursive: true, force: true }); } catch (_) {}
      }
    }

    await initSession(authDir, generation);

    let attempts = 0;
    while (attempts < 20) {
      attempts++;
      if (sock && connectionGeneration === generation && !authState?.creds?.registered) {
        try {
          const code = await sock.requestPairingCode(cleanPhone);
          const formattedCode = code ? (code.match(/.{1,4}/g)?.join('-') || code) : code;
          
          activePairingCode = formattedCode;
          activePairingPhone = cleanPhone;
          currentStatus = 'awaiting_code';

          if (pairingTimeoutTimer) clearTimeout(pairingTimeoutTimer);
          // Set 180 seconds timeout (WhatsApp mobile pairing window)
          pairingTimeoutTimer = setTimeout(() => {
            if (connectionGeneration === generation && currentStatus === 'awaiting_code') {
              activePairingCode = null;
              activePairingPhone = null;
              currentStatus = 'disconnected';
              emitEvent('status', { status: 'disconnected', reason: 'pairing_code_expired' });
            }
          }, 180000);

          emitEvent('pairing_code', { code: formattedCode, raw_code: code, phone: cleanPhone });
          emitEvent('status', { status: 'awaiting_code', code: formattedCode, phone: cleanPhone });
          return { code: formattedCode, phone: cleanPhone };
        } catch (err) {
          await sleep(500);
        }
      } else {
        await sleep(500);
      }
    }

    throw new Error('Failed to obtain WhatsApp pairing code after multiple attempts.');
  },

  // 4. Get current status
  async get_status() {
    return {
      status: currentStatus,
      user: currentUser,
      pairing_code: activePairingCode,
      pairing_phone: activePairingPhone
    };
  },

  // 4. Get recent conversations observed during this app session.
  async get_chats(params) {
    const limit = Number(params?.limit) || 20;
    const chats = [];

    for (const [id, chat] of store.chats.entries()) {
      if (!id) continue;
      const isGroup = id.endsWith('@g.us');
      chats.push({
        id,
        name: chat.name || (isGroup ? 'Group Chat' : id.split('@')[0]),
        is_group: isGroup,
        unread_count: chat.unreadCount || 0,
        timestamp: chat.timestamp || 0,
        last_message_snippet: chat.lastMessage?.message?.conversation || ''
      });
    }

    chats.sort((a, b) => (b.timestamp || 0) - (a.timestamp || 0));
    return chats.slice(0, limit);
  },

  // 5. Get recent messages observed during this app session (not full history).
  async get_messages(params) {
    const recipient = params?.recipient;
    const limit = Number(params?.limit) || 20;
    const jid = normalizeJid(recipient);

    if (!jid) {
      throw new Error(`Could not resolve recipient '${recipient}' to a valid WhatsApp address`);
    }

    const messages = [];
    const list = store.messages.get(jid) || [];
    for (const m of list.slice(-limit)) {
      if (!m || !m.message) continue;
      const text = m.message.conversation ||
        m.message.extendedTextMessage?.text ||
        m.message.imageMessage?.caption ||
        m.message.documentMessage?.caption ||
        (m.message.imageMessage ? '[Photo]' : m.message.documentMessage ? '[Document]' : '[Media]');

      messages.push({
        id: m.key.id,
        from_me: Boolean(m.key.fromMe),
        sender: m.pushName || (m.key.fromMe ? 'Me' : jid.split('@')[0]),
        text,
        timestamp: Number(m.messageTimestamp) || 0,
        is_media: Boolean(m.message.imageMessage || m.message.documentMessage || m.message.videoMessage || m.message.audioMessage)
      });
    }

    return { jid, messages };
  },

  // 6. Get unread messages observed during this app session.
  async get_unread_messages(params) {
    const limitPerChat = Number(params?.limit_per_chat) || 5;
    const unreadSummary = [];

    for (const [jid, chat] of store.chats.entries()) {
      if (!chat || !chat.unreadCount || chat.unreadCount <= 0) continue;
      const chatName = chat.name || jid.split('@')[0];

      const chatMessages = [];
      const list = store.messages.get(jid) || [];
      for (const m of list.slice(-limitPerChat)) {
        if (!m || !m.message) continue;
        const text = m.message.conversation ||
          m.message.extendedTextMessage?.text ||
          m.message.imageMessage?.caption ||
          '[Media]';
        chatMessages.push({
          sender: m.pushName || jid.split('@')[0],
          text,
          timestamp: Number(m.messageTimestamp) || 0
        });
      }

      unreadSummary.push({
        jid,
        name: chatName,
        unread_count: chat.unreadCount,
        recent_messages: chatMessages
      });
    }

    return unreadSummary;
  },

  // 7. Search contacts & conversations with smart token matching and relevance scoring
  async search_contacts(params) {
    const rawQuery = (params?.query || '').toLowerCase().trim();
    if (!rawQuery) {
      const results = [];
      for (const [jid, contact] of store.contacts.entries()) {
        if (!jid.endsWith('@s.whatsapp.net')) continue;
        const phone = jid.split('@')[0];
        results.push({
          jid,
          phone,
          name: contact.name || contact.notify || contact.verifiedName || phone
        });
      }
      return results.slice(0, 30);
    }

    const tokens = rawQuery.split(/\s+/).filter(Boolean);
    const resultMap = new Map();

    function computeScore(name, phone, extraText = '') {
      const lowerName = (name || '').toLowerCase();
      const lowerPhone = (phone || '').toLowerCase();
      const lowerExtra = (extraText || '').toLowerCase();
      let score = 0;

      if (lowerName === rawQuery || lowerPhone === rawQuery) {
        score += 100;
      } else if (lowerName.includes(rawQuery) || lowerPhone.includes(rawQuery)) {
        score += 80;
      } else {
        let matchedTokens = 0;
        for (const token of tokens) {
          if (lowerName.includes(token) || lowerPhone.includes(token) || lowerExtra.includes(token)) {
            matchedTokens++;
          }
        }
        if (matchedTokens === tokens.length) score += 60;
        else if (matchedTokens > 0) score += 20 * matchedTokens;
      }
      return score;
    }

    // 1. Search in store.contacts
    for (const [jid, contact] of store.contacts.entries()) {
      const isGroup = jid.endsWith('@g.us');
      const name = contact.name || contact.notify || contact.verifiedName || '';
      const phone = jid.split('@')[0];

      const score = computeScore(name, phone);
      if (score > 0) {
        resultMap.set(jid, {
          jid,
          phone,
          name: name || phone,
          is_group: isGroup,
          score
        });
      }
    }

    // 2. Search in store.chats (covers recent conversations & chat names)
    for (const [jid, chat] of store.chats.entries()) {
      if (!jid) continue;
      const isGroup = jid.endsWith('@g.us');
      const name = chat.name || jid.split('@')[0];
      const phone = jid.split('@')[0];

      const score = computeScore(name, phone);
      if (score > 0) {
        const existing = resultMap.get(jid);
        if (!existing || score > existing.score) {
          resultMap.set(jid, {
            jid,
            phone,
            name: name || phone,
            is_group: isGroup,
            score
          });
        }
      }
    }

    // 3. Search in store.messages (pushNames from senders)
    for (const [jid, msgList] of store.messages.entries()) {
      if (!jid) continue;
      const pushNames = (msgList || []).map(m => m.pushName).filter(Boolean).join(' ');
      const phone = jid.split('@')[0];

      const score = computeScore('', phone, pushNames);
      if (score > 0 && !resultMap.has(jid)) {
        resultMap.set(jid, {
          jid,
          phone,
          name: pushNames.trim() || phone,
          is_group: jid.endsWith('@g.us'),
          score
        });
      }
    }

    const sorted = Array.from(resultMap.values()).sort((a, b) => b.score - a.score);
    return sorted.map(({ score, ...contact }) => contact).slice(0, 30);
  },

  // 8. Verify phone numbers registered on WhatsApp
  async check_number_registered(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const phones = Array.isArray(params?.phones) ? params.phones : [params?.phone].filter(Boolean);
    const results = [];

    for (const phone of phones) {
      const jid = normalizeJid(phone);
      if (!jid) {
        results.push({ phone, exists: false, jid: null });
        continue;
      }
      try {
        const [result] = await sock.onWhatsApp(jid);
        results.push({
          phone,
          exists: Boolean(result?.exists),
          jid: result?.jid || jid
        });
      } catch {
        results.push({ phone, exists: false, jid });
      }
    }

    return results;
  },

  // 9. Send individual 1-on-1 text message
  async send_message(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const recipient = params?.recipient;
    const text = params?.text;

    if (!text || typeof text !== 'string') {
      throw new Error('Message text is required');
    }

    const jid = normalizeJid(recipient);
    if (!jid) {
      throw new Error(`Could not resolve recipient '${recipient}'`);
    }

    // Human typing simulation (anti-ban pacing)
    try {
      await sock.sendPresenceUpdate('composing', jid);
      await sleep(1200);
      await sock.sendPresenceUpdate('paused', jid);
    } catch (_) {}

    const result = await sock.sendMessage(jid, { text });
    return {
      success: true,
      message_id: result.key.id,
      jid,
      timestamp: Date.now()
    };
  },

  // 10. Send media or document (PDF, images, invoices)
  async send_media(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const recipient = params?.recipient;
    const filePath = params?.path;
    const caption = params?.caption || '';
    const fileName = params?.file_name || path.basename(filePath || '');

    if (!filePath || !fs.existsSync(filePath)) {
      throw new Error(`File not found at path: '${filePath}'`);
    }

    const jid = normalizeJid(recipient);
    if (!jid) {
      throw new Error(`Could not resolve recipient '${recipient}'`);
    }

    const ext = path.extname(filePath).toLowerCase();
    const fileBuffer = fs.readFileSync(filePath);
    const mimeType = getMimeType(filePath);

    let messagePayload;
    if (['.jpg', '.jpeg', '.png', '.webp'].includes(ext)) {
      messagePayload = { image: fileBuffer, caption };
    } else if (['.mp4', '.mov'].includes(ext)) {
      messagePayload = { video: fileBuffer, caption };
    } else if (['.mp3', '.wav', '.ogg', '.opus'].includes(ext)) {
      messagePayload = { audio: fileBuffer, mimetype: 'audio/mp4', ptt: false };
    } else {
      messagePayload = {
        document: fileBuffer,
        mimetype: mimeType,
        fileName,
        caption
      };
    }

    try {
      await sock.sendPresenceUpdate('composing', jid);
      await sleep(1500);
      await sock.sendPresenceUpdate('paused', jid);
    } catch (_) {}

    const result = await sock.sendMessage(jid, messagePayload);
    return {
      success: true,
      message_id: result.key.id,
      jid,
      file: fileName
    };
  },

  // 11. Send bulk broadcast messages with anti-ban delay
  async send_bulk_messages(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const messages = Array.isArray(params?.messages) ? params.messages : [];
    const customDelay = Number(params?.delay_ms) || 0;

    if (messages.length === 0) {
      throw new Error('No messages provided for bulk sending');
    }

    const sent = [];
    const failed = [];

    for (let i = 0; i < messages.length; i++) {
      const item = messages[i];
      const jid = normalizeJid(item.recipient);

      if (!jid) {
        failed.push({ recipient: item.recipient, error: 'Invalid address' });
        continue;
      }

      try {
        await sock.sendPresenceUpdate('composing', jid);
        const delay = customDelay > 0 ? customDelay : 2000 + Math.floor(Math.random() * 2000);
        await sleep(delay);
        await sock.sendPresenceUpdate('paused', jid);

        const result = await sock.sendMessage(jid, { text: item.text });
        sent.push({ recipient: item.recipient, jid, message_id: result.key.id });

        emitEvent('bulk_progress', {
          current: i + 1,
          total: messages.length,
          percentage: Math.round(((i + 1) / messages.length) * 100)
        });
      } catch (err) {
        failed.push({ recipient: item.recipient, error: err.message });
      }
    }

    return {
      total: messages.length,
      sent_count: sent.length,
      failed_count: failed.length,
      sent,
      failed
    };
  },

  // 12. Get group info
  async get_group_info(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const groupIdentifier = params?.group;
    let groupJid = normalizeJid(groupIdentifier);

    if (!groupJid || !groupJid.endsWith('@g.us')) {
      for (const [jid, chat] of store.chats.entries()) {
        if (jid.endsWith('@g.us') && chat.name && chat.name.toLowerCase().includes((groupIdentifier || '').toLowerCase())) {
          groupJid = jid;
          break;
        }
      }
    }

    if (!groupJid) {
      throw new Error(`Could not find group '${groupIdentifier}'`);
    }

    const metadata = await sock.groupMetadata(groupJid);
    return {
      id: metadata.id,
      subject: metadata.subject,
      owner: metadata.owner,
      description: metadata.desc,
      participants_count: metadata.participants?.length || 0,
      participants: (metadata.participants || []).map((p) => ({
        id: p.id,
        phone: p.id.split('@')[0],
        admin: p.admin || null
      }))
    };
  },

  // 13. Send group message
  async send_group_message(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const groupIdentifier = params?.group;
    const text = params?.text;
    if (!text || typeof text !== 'string') {
      throw new Error('Message text is required');
    }

    let groupJid = normalizeJid(groupIdentifier);
    if (!groupJid || !groupJid.endsWith('@g.us')) {
      for (const [jid, chat] of store.chats.entries()) {
        if (jid.endsWith('@g.us') && chat.name && chat.name.toLowerCase().includes((groupIdentifier || '').toLowerCase())) {
          groupJid = jid;
          break;
        }
      }
    }

    if (!groupJid) {
      throw new Error(`Could not find group '${groupIdentifier}'`);
    }

    try {
      await sock.sendPresenceUpdate('composing', groupJid);
      await sleep(1000);
      await sock.sendPresenceUpdate('paused', groupJid);
    } catch (_) {}

    const result = await sock.sendMessage(groupJid, { text });
    return {
      success: true,
      group_jid: groupJid,
      message_id: result.key.id
    };
  },

  // 14. Archive / unarchive chat
  async archive_chat(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const recipient = params?.recipient;
    const archive = params?.archive !== false;
    const jid = normalizeJid(recipient);

    if (!jid) throw new Error(`Could not resolve recipient '${recipient}'`);

    await sock.chatModify({ archive }, jid);
    return { success: true, jid, archive };
  },

  // 15. Pin / unpin chat
  async pin_chat(params) {
    if (!sock) throw new Error('WhatsApp is not connected');
    const recipient = params?.recipient;
    const pin = params?.pin !== false;
    const jid = normalizeJid(recipient);

    if (!jid) throw new Error(`Could not resolve recipient '${recipient}'`);

    await sock.chatModify({ pin }, jid);
    return { success: true, jid, pin };
  },

  // 16. Disconnect / Logout
  async disconnect() {
    connectionGeneration += 1;
    clearReconnectTimer();
    clearPairingTimeout();
    if (sock) {
      try {
        await sock.logout();
      } catch (_) {}
      sock.end(undefined);
      sock = null;
    }
    currentStatus = 'disconnected';
    currentUser = null;

    if (activeAuthDir && fs.existsSync(activeAuthDir)) {
      try {
        fs.rmSync(activeAuthDir, { recursive: true, force: true });
      } catch (_) {}
    }

    emitEvent('status', { status: 'disconnected' });
    return { success: true };
  }
};

// Process stdin stream line by line
const rl = readline.createInterface({
  input: process.stdin,
  terminal: false
});

rl.on('line', async (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;

  let request;
  try {
    request = JSON.parse(trimmed);
  } catch (err) {
    emitResponse('unknown', false, null, `Malformed JSON: ${err.message}`);
    return;
  }

  const { id, action, params } = request;
  const handler = handlers[action];

  if (!handler) {
    emitResponse(id, false, null, `Unknown action '${action}'`);
    return;
  }

  try {
    const result = await handler(params);
    emitResponse(id, true, result, null);
  } catch (err) {
    emitResponse(id, false, null, err.message);
  }
});

process.on('uncaughtException', (err) => {
  emitEvent('error', { message: `Uncaught daemon exception: ${err.message}` });
});

process.on('unhandledRejection', (reason) => {
  emitEvent('error', { message: `Unhandled daemon rejection: ${reason}` });
});

// Clean shutdown when parent process terminates stdin
process.stdin.on('end', () => {
  if (sock) {
    try { sock.end(undefined); } catch (_) {}
  }
  process.exit(0);
});

// Emit initial ready event
emitEvent('ready', { pid: process.pid });
