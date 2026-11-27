/**
 * Mentions & Slash Command Autocomplete Module
 * Handles @ mentions (Terminals, Email, Accounts, Contacts) and / slash command suggestions,
 * populating the autocomplete dropdown, keyboard navigation, and chip badge rendering.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};

function escapeHtml(text) {
  if (!text) return '';
  return String(text)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}

function getChatInput() {
  return document.getElementById('chat-input');
}

// Proxy chatInput so original syntax works seamlessly
const chatInput = new Proxy({}, {
  get(target, prop) {
    const el = getChatInput();
    if (!el) return undefined;
    const val = el[prop];
    return typeof val === 'function' ? val.bind(el) : val;
  },
  set(target, prop, value) {
    const el = getChatInput();
    if (el) el[prop] = value;
    return true;
  }
});

// ============================================================
// MENTIONS IMPLEMENTATION
// ============================================================
const terminalMentionMenu = document.getElementById('terminal-mention-menu');
const terminalTargetChips = document.getElementById('terminal-target-chips');
let terminalMentionInventory = [];
let selectedTerminalTargets = [];
let terminalMentionRequestId = 0;

let emailMentionRequestId = 0;
let emailMentionDebounceTimer = null;
let currentEmailSearchQuery = null;

// Stores results from the streaming backend
let emailMentionInventory = [];
let accountMentionInventory = [];
let contactMentionInventory = [];

let selectedEmailTargets = [];
let selectedAccountTargets = [];
let selectedContactTargets = [];

// Listen for streaming search results from the backend
listen('email-search-result', (event) => {
  const payload = event.payload;
  if (payload.request_id !== emailMentionRequestId) return; // stale result

  if (payload.kind === 'account') {
    if (!accountMentionInventory.some(a => a.id === payload.id)) {
      accountMentionInventory.push(payload);
    }
  } else if (payload.kind === 'contact') {
    if (!contactMentionInventory.some(c => c.id === payload.id)) {
      contactMentionInventory.push(payload);
    }
  } else if (payload.kind === 'email') {
    if (!emailMentionInventory.some(e => e.id === payload.id)) {
      emailMentionInventory.push(payload);
    }
  }

  // Re-render when new results arrive
  if (currentEmailSearchQuery !== null) {
    renderTerminalMentionMenu(currentEmailSearchQuery, 'email');
  }
});

function terminalTargetKey(target) {
  return `${target.kind}:${target.id}`;
}

function renderTerminalTargetChips() {
  if (!terminalTargetChips) return;
  terminalTargetChips.innerHTML = '';

  // Render Terminal targets
  selectedTerminalTargets.forEach((target) => {
    const chip = document.createElement('span');
    chip.className = 'terminal-target-chip';
    chip.innerHTML = `<span>${escapeHtml(target.label)}</span>`;
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.title = 'Remove terminal target';
    remove.textContent = 'x';
    remove.onclick = () => {
      selectedTerminalTargets = selectedTerminalTargets.filter((item) => terminalTargetKey(item) !== terminalTargetKey(target));
      renderTerminalTargetChips();
    };
    chip.appendChild(remove);
    terminalTargetChips.appendChild(chip);
  });

  // Render Account targets
  selectedAccountTargets.forEach((target) => {
    const chip = document.createElement('span');
    chip.className = 'terminal-target-chip';
    chip.style.backgroundColor = 'var(--bg-accent)';
    chip.innerHTML = `<span>👤 ${escapeHtml(target.label)}</span>`;
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.title = 'Remove account target';
    remove.textContent = 'x';
    remove.onclick = () => {
      selectedAccountTargets = selectedAccountTargets.filter((item) => item.id !== target.id);
      renderTerminalTargetChips();
    };
    chip.appendChild(remove);
    terminalTargetChips.appendChild(chip);
  });

  // Render Contact targets
  selectedContactTargets.forEach((target) => {
    const chip = document.createElement('span');
    chip.className = 'terminal-target-chip';
    chip.style.backgroundColor = 'var(--bg-accent)';
    chip.innerHTML = `<span>👤 ${escapeHtml(target.label)}</span>`;
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.title = 'Remove contact target';
    remove.textContent = 'x';
    remove.onclick = () => {
      selectedContactTargets = selectedContactTargets.filter((item) => item.id !== target.id);
      renderTerminalTargetChips();
    };
    chip.appendChild(remove);
    terminalTargetChips.appendChild(chip);
  });

  // Render Email targets
  selectedEmailTargets.forEach((target) => {
    const chip = document.createElement('span');
    chip.className = 'terminal-target-chip';
    chip.innerHTML = `<span>📧 ${escapeHtml(target.label)}</span>`;
    const remove = document.createElement('button');
    remove.type = 'button';
    remove.title = 'Remove email target';
    remove.textContent = 'x';
    remove.onclick = () => {
      selectedEmailTargets = selectedEmailTargets.filter((item) => item.id !== target.id);
      renderTerminalTargetChips();
    };
    chip.appendChild(remove);
    terminalTargetChips.appendChild(chip);
  });
}

async function loadTerminalMentionInventory() {
  const data = await ipcInvoke('list_terminal_inventory');
  const visible = (data?.visible_terminals || data?.terminals || [])
    .filter(t => t.visibility === 'visible' || t.visibility === 'embedded_visible' || t.origin === 'assistant_created')
    .map((terminal) => ({
      kind: 'visible_terminal',
      id: String(terminal.pid),
      label: terminal.human_name || terminal.window_title || `Terminal ${terminal.pid}`,
      meta: [terminal.visibility, terminal.cwd, terminal.window_title].filter(Boolean).join(' | '),
    }));
  const visiblePids = new Set(visible.map(v => v.id));
  const headless = (data?.headless_terminals || [])
    .filter((terminal) => !terminal.pid || !visiblePids.has(String(terminal.pid)))
    .map((terminal) => ({
      kind: 'headless_terminal',
      id: String(terminal.uuid),
      label: terminal.title || terminal.cmd_str || `Headless ${terminal.uuid}`,
      meta: [terminal.status, terminal.cwd].filter(Boolean).join(' | '),
    }));
  terminalMentionInventory = [...visible, ...headless];
}

function getTerminalMentionQuery() {
  const caret = chatInput.selectionStart ?? chatInput.value.length;
  const beforeCaret = chatInput.value.slice(0, caret);
  const match = beforeCaret.match(/(^|\s)#([^\s#]*)$/);
  return match ? { raw: match[0], query: match[2] || '', caret } : null;
}

function getEmailMentionQuery() {
  const caret = chatInput.selectionStart ?? chatInput.value.length;
  const beforeCaret = chatInput.value.slice(0, caret);
  const match = beforeCaret.match(/(^|\s)@([^\s@]*)$/);
  return match ? { raw: match[0], query: match[2] || '', caret } : null;
}

function renderTerminalMentionMenu(query, type) {
  if (!terminalMentionMenu) return;
  terminalMentionMenu.innerHTML = '';

  if (type === 'terminal') {
    const lower = query.toLowerCase();
    const options = terminalMentionInventory
      .filter((target) => `${target.label} ${target.meta}`.toLowerCase().includes(lower))
      .slice(0, 50);

    if (options.length === 0) {
      const emptyMsg = document.createElement('div');
      emptyMsg.className = 'terminal-mention-option empty-message';
      emptyMsg.style.padding = '8px 12px';
      emptyMsg.style.color = 'var(--text-dim)';
      emptyMsg.style.fontStyle = 'italic';
      emptyMsg.textContent = 'No targets found.';
      terminalMentionMenu.appendChild(emptyMsg);
      terminalMentionMenu.classList.remove('hidden');
      return;
    }

    options.forEach((target) => {
      const button = document.createElement('button');
      button.type = 'button';
      button.className = 'terminal-mention-option';
      button.innerHTML = `
          <span>
            <span class="terminal-mention-name">${escapeHtml(target.label)}</span>
            <span class="terminal-mention-meta">${escapeHtml(target.meta || target.id)}</span>
          </span>
          <span class="terminal-mention-kind">${escapeHtml(target.kind === 'headless_terminal' ? 'headless' : 'visible')}</span>
        `;
      button.onclick = () => selectTerminalMention(target);
      terminalMentionMenu.appendChild(button);
    });
    terminalMentionMenu.classList.remove('hidden');
    return;
  }

  // Email & Account Mode
  if (type === 'email') {
    let hasResults = false;

    // 1. Render Accounts
    if (accountMentionInventory.length > 0) {
      hasResults = true;
      const accountHeader = document.createElement('div');
      accountHeader.style.padding = '4px 12px';
      accountHeader.style.fontSize = '10px';
      accountHeader.style.fontWeight = 'bold';
      accountHeader.style.color = 'var(--text-dim)';
      accountHeader.style.textTransform = 'uppercase';
      accountHeader.textContent = 'ACCOUNTS';
      terminalMentionMenu.appendChild(accountHeader);

      accountMentionInventory.forEach((target) => {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'terminal-mention-option';
        button.innerHTML = `
                <span>
                  <span class="terminal-mention-name">👤 ${escapeHtml(target.label)}</span>
                  <span class="terminal-mention-meta">${escapeHtml(target.meta || '')}</span>
                </span>
                <span class="terminal-mention-kind">${escapeHtml(target.provider)}</span>
              `;
        button.onclick = () => selectAccountMention(target);
        terminalMentionMenu.appendChild(button);
      });
    }

    // 2. Render Contacts
    if (contactMentionInventory.length > 0) {
      hasResults = true;
      const contactHeader = document.createElement('div');
      contactHeader.style.padding = '4px 12px';
      contactHeader.style.fontSize = '10px';
      contactHeader.style.fontWeight = 'bold';
      contactHeader.style.color = 'var(--text-dim)';
      contactHeader.style.textTransform = 'uppercase';
      contactHeader.textContent = 'CONTACTS';
      terminalMentionMenu.appendChild(contactHeader);

      contactMentionInventory.forEach((target) => {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'terminal-mention-option';
        button.innerHTML = `
                <span>
                  <span class="terminal-mention-name">👤 ${escapeHtml(target.label)}</span>
                  <span class="terminal-mention-meta">${escapeHtml(target.meta || '')}</span>
                </span>
                <span class="terminal-mention-kind">${escapeHtml(target.provider)}</span>
              `;
        button.onclick = () => selectContactMention(target);
        terminalMentionMenu.appendChild(button);
      });
    }

    // 3. Render Emails
    if (emailMentionInventory.length > 0) {
      hasResults = true;
      const emailHeader = document.createElement('div');
      emailHeader.style.padding = '4px 12px';
      emailHeader.style.fontSize = '10px';
      emailHeader.style.fontWeight = 'bold';
      emailHeader.style.color = 'var(--text-dim)';
      emailHeader.style.textTransform = 'uppercase';
      emailHeader.textContent = 'RECENT EMAILS';
      terminalMentionMenu.appendChild(emailHeader);

      emailMentionInventory.forEach((target) => {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'terminal-mention-option';
        button.innerHTML = `
                <span>
                  <span class="terminal-mention-name">📧 ${escapeHtml(target.label)}</span>
                  <span class="terminal-mention-meta">${escapeHtml(target.meta || target.id)}</span>
                </span>
                <span class="terminal-mention-kind">${escapeHtml(target.provider)}</span>
              `;
        button.onclick = () => selectEmailMention(target);
        terminalMentionMenu.appendChild(button);
      });
    }

    if (!hasResults) {
      const loadingMsg = document.createElement('div');
      loadingMsg.className = 'terminal-mention-option empty-message';
      loadingMsg.style.padding = '8px 12px';
      loadingMsg.style.color = 'var(--text-dim)';
      loadingMsg.style.fontStyle = 'italic';
      loadingMsg.textContent = 'Searching accounts and emails...';
      terminalMentionMenu.appendChild(loadingMsg);
    }

    terminalMentionMenu.classList.remove('hidden');
  }
}

async function handleTerminalMentionInput() {
  const termMention = getTerminalMentionQuery();
  if (termMention) {
    currentEmailSearchQuery = null;
    const requestId = ++terminalMentionRequestId;
    try {
      await loadTerminalMentionInventory();
      if (requestId === terminalMentionRequestId && getTerminalMentionQuery()) {
        renderTerminalMentionMenu(termMention.query, 'terminal');
      }
    } catch (error) {
      console.warn('[TERMINAL_MENTION] Failed to load inventory:', error);
    }
    return;
  }

  const emailMention = getEmailMentionQuery();
  if (emailMention) {
    // If the query changed, we need to search again
    if (currentEmailSearchQuery !== emailMention.query) {
      currentEmailSearchQuery = emailMention.query;
      const requestId = ++emailMentionRequestId;

      // Clear previous stream results
      emailMentionInventory = [];
      accountMentionInventory = [];
      contactMentionInventory = [];

      // Render immediately with "Searching..." placeholder
      renderTerminalMentionMenu(emailMention.query, 'email');

      // Debounce backend stream request to prevent spamming
      clearTimeout(emailMentionDebounceTimer);
      emailMentionDebounceTimer = setTimeout(async () => {
        try {
          if (requestId === emailMentionRequestId && getEmailMentionQuery()) {
            await ipcInvoke('stream_email_search', {
              query: emailMention.query,
              requestId: requestId
            });
          }
        } catch (error) {
          console.warn('[EMAIL_MENTION] Stream failed:', error);
          // We clear the menu on error to prevent indefinite "Searching..."
          if (requestId === emailMentionRequestId) {
            terminalMentionMenu.innerHTML = '';
            const emptyMsg = document.createElement('div');
            emptyMsg.className = 'terminal-mention-option empty-message';
            emptyMsg.style.padding = '8px 12px';
            emptyMsg.style.color = 'var(--error-text, #ff5555)';
            emptyMsg.style.fontStyle = 'italic';
            emptyMsg.textContent = `Search failed: ${error.message || error}`;
            terminalMentionMenu.appendChild(emptyMsg);
          }
        }
      }, 300);
    } else {
      // Just re-render existing results for the same query
      renderTerminalMentionMenu(emailMention.query, 'email');
    }
    return;
  }

  currentEmailSearchQuery = null;
  terminalMentionMenu?.classList.add('hidden');
}

function selectTerminalMention(target) {
  const mention = getTerminalMentionQuery();
  if (!mention) return;
  const start = mention.caret - mention.raw.length;
  const before = chatInput.value.slice(0, start);
  const after = chatInput.value.slice(mention.caret);
  const spacer = mention.raw.startsWith(' ') ? ' ' : '';
  chatInput.value = `${before}${spacer}#${target.label} ${after}`;
  if (!selectedTerminalTargets.some((item) => terminalTargetKey(item) === terminalTargetKey(target))) {
    selectedTerminalTargets.push(target);
  }
  terminalMentionMenu?.classList.add('hidden');
  renderTerminalTargetChips();
  chatInput.focus();
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
}

function selectEmailMention(target) {
  const mention = getEmailMentionQuery();
  if (!mention) return;
  const start = mention.caret - mention.raw.length;
  const before = chatInput.value.slice(0, start);
  const after = chatInput.value.slice(mention.caret);
  const spacer = mention.raw.startsWith(' ') ? ' ' : '';
  chatInput.value = `${before}${spacer}@${target.label} ${after}`;
  if (!selectedEmailTargets.some((item) => item.id === target.id)) {
    selectedEmailTargets.push(target);
  }
  terminalMentionMenu?.classList.add('hidden');
  renderTerminalTargetChips();
  chatInput.focus();
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
}

function selectAccountMention(target) {
  const mention = getEmailMentionQuery();
  if (!mention) return;
  const start = mention.caret - mention.raw.length;
  const before = chatInput.value.slice(0, start);
  const after = chatInput.value.slice(mention.caret);
  const spacer = mention.raw.startsWith(' ') ? ' ' : '';
  chatInput.value = `${before}${spacer}@${target.label} ${after}`;
  if (!selectedAccountTargets.some((item) => item.id === target.id)) {
    selectedAccountTargets.push(target);
  }
  terminalMentionMenu?.classList.add('hidden');
  renderTerminalTargetChips();
  chatInput.focus();
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
}

function selectContactMention(target) {
  const mention = getEmailMentionQuery();
  if (!mention) return;
  const start = mention.caret - mention.raw.length;
  const before = chatInput.value.slice(0, start);
  const after = chatInput.value.slice(mention.caret);
  const spacer = mention.raw.startsWith(' ') ? ' ' : '';
  chatInput.value = `${before}${spacer}@${target.label} ${after}`;
  if (!selectedContactTargets.some((item) => item.id === target.id)) {
    selectedContactTargets.push(target);
  }
  terminalMentionMenu?.classList.add('hidden');
  renderTerminalTargetChips();
  chatInput.focus();
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
}



export function getSelectedMentionTargets() {
  return {
    terminalTargets: [...selectedTerminalTargets],
    emailTargets: [...selectedEmailTargets],
    accountTargets: [...selectedAccountTargets],
    contactTargets: [...selectedContactTargets]
  };
}

export function clearSelectedMentionTargets() {
  selectedTerminalTargets.length = 0;
  selectedEmailTargets.length = 0;
  selectedAccountTargets.length = 0;
  selectedContactTargets.length = 0;
  renderTerminalTargetChips();
}

export function initMentions(deps = {}) {
  // Expose on window
  window.handleTerminalMentionInput = handleTerminalMentionInput;
  window.loadTerminalMentionInventory = loadTerminalMentionInventory;
  window.renderTerminalMentionMenu = renderTerminalMentionMenu;
  window.selectTerminalMention = selectTerminalMention;
  window.selectEmailMention = selectEmailMention;
  window.selectAccountMention = selectAccountMention;
  window.selectContactMention = selectContactMention;
  window.getSelectedMentionTargets = getSelectedMentionTargets;
  window.clearSelectedMentionTargets = clearSelectedMentionTargets;

  window.selectedTerminalTargets = selectedTerminalTargets;
  window.selectedEmailTargets = selectedEmailTargets;
  window.selectedAccountTargets = selectedAccountTargets;
  window.selectedContactTargets = selectedContactTargets;

  // Initial preload of terminal mention inventory
  loadTerminalMentionInventory().catch(() => {});
}

export {
  handleTerminalMentionInput,
  loadTerminalMentionInventory,
  renderTerminalMentionMenu,
  selectTerminalMention,
  selectEmailMention,
  selectAccountMention,
  selectContactMention,
  selectedTerminalTargets,
  selectedEmailTargets,
  selectedAccountTargets,
  selectedContactTargets,
  renderTerminalTargetChips
};
