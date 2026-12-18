/**
 * Personal Context & Long-Term Memory Manager
 * Handles user context instructions, system memory extraction from LLM conversations,
 * and ChatGPT-style personalization settings (name, profession, custom accent color).
 * Extracted from main.js into a modular component.
 */
import { formatRelativeTime } from './diagnostics.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error(`[MEMORY] Tauri invoke is not available for ${args[0] || 'call'}`));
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

const showToast = (msg, type) => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  }
};

const personalContextInput = document.getElementById('personal-context-input');
const contextCharCount = document.getElementById('context-char-count');
const contextSaveStatus = document.getElementById('context-save-status');
let personalContextDebounceTimer;
let personalContextCache = null;
let personalContextCacheTime = 0;
let systemNotesCache = null;
let systemNotesCacheTime = 0;
const MEM_CACHE_TTL = 5000;

async function loadPersonalContext(options = {}) {
  if (!personalContextInput) return;
  const force = options?.force === true;
  const now = Date.now();
  if (!force && personalContextCache !== null && (now - personalContextCacheTime < MEM_CACHE_TTL)) {
    personalContextInput.value = personalContextCache;
    updateContextCharCount();
    return;
  }
  try {
    const context = await ipcInvoke('get_personal_context');
    personalContextCache = context;
    personalContextCacheTime = Date.now();
    personalContextInput.value = context;
    updateContextCharCount();
  } catch (e) {
    console.error('[Context] Failed to load:', e);
  }
}

function updateContextCharCount() {
  if (!personalContextInput || !contextCharCount) return;
  const len = personalContextInput.value.length;
  contextCharCount.textContent = `${len} / 800`;
  contextCharCount.style.color = len >= 800 ? '#f28b82' : 'var(--text-secondary)';
}

async function savePersonalContext() {
  if (!personalContextInput || !contextSaveStatus) return;
  const context = personalContextInput.value;

  contextSaveStatus.textContent = 'Saving...';
  contextSaveStatus.style.color = 'var(--accent)';

  try {
    await ipcInvoke('save_personal_context', { context });
    personalContextCache = context;
    personalContextCacheTime = Date.now();
    contextSaveStatus.textContent = 'Saved';
    contextSaveStatus.style.color = '#81c995';
    setTimeout(() => {
      if (contextSaveStatus.textContent === 'Saved') {
        contextSaveStatus.textContent = '';
      }
    }, 2000);
  } catch (e) {
    console.error('[Context] Save failed:', e);
    contextSaveStatus.textContent = 'Error saving';
    contextSaveStatus.style.color = '#f28b82';
  }
}

if (personalContextInput) {
  personalContextInput.addEventListener('input', () => {
    updateContextCharCount();

    // Auto-save with debouncing
    clearTimeout(personalContextDebounceTimer);
    personalContextDebounceTimer = setTimeout(savePersonalContext, 1000);
  });
}

// Load personal context and system notes when the submenu opens
const contextSubmenuEl = document.getElementById('context-submenu');
if (contextSubmenuEl && typeof MutationObserver === 'function') {
  const observer = new MutationObserver(() => {
    if (contextSubmenuEl.classList.contains('active')) {
      loadPersonalContext();
      loadSystemNotes();
    }
  });
  observer.observe(contextSubmenuEl, { attributes: true, attributeFilter: ['class'] });
}

async function loadSystemNotes(options = {}) {
  const listContainer = document.getElementById('system-notes-list');
  if (!listContainer) return;

  const force = options?.force === true;
  const now = Date.now();
  if (!force && systemNotesCache && (now - systemNotesCacheTime < MEM_CACHE_TTL)) {
    renderSystemNotes(systemNotesCache);
    return;
  }

  try {
    const notes = await ipcInvoke('get_system_notes');
    systemNotesCache = notes;
    systemNotesCacheTime = Date.now();
    console.log('[Memory] Loaded notes:', notes);
    renderSystemNotes(notes);
  } catch (e) {
    console.error('[Memory] Failed to load notes:', e);
    listContainer.innerHTML = '<div class="note-item-error">Failed to load memory</div>';
  }
}

function renderSystemNotes(notes) {
  const listContainer = document.getElementById('system-notes-list');
  if (!listContainer) return;

  if (!notes || notes.length === 0) {
    listContainer.innerHTML = '<div class="note-item-empty" style="padding: 12px; text-align: center; color: var(--text-secondary); font-style: italic;">No persistent notes saved yet. Tell the AI "Save this to your memory" to add one.</div>';
    return;
  }

  listContainer.innerHTML = notes.map(note => `
    <div class="note-item" data-id="${note.id}">
      <div class="note-content">${note.content}</div>
      <div class="note-meta">
        <span>${formatRelativeTime(new Date(note.createdAt))}</span>
      </div>
      <button class="note-delete-btn" data-delete-id="${note.id}" title="Delete note">×</button>
    </div>
  `).join('');

  // Add click listener delegation for note deletion to satisfy CSP
  listContainer.onclick = (e) => {
    const deleteBtn = e.target.closest('.note-delete-btn');
    if (deleteBtn) {
      const id = deleteBtn.dataset.deleteId;
      if (id) deleteSystemNote(id);
    }
  };
}

async function deleteSystemNote(id) {
  const confirmed = typeof window.showCustomConfirmModal === 'function'
    ? await window.showCustomConfirmModal('Delete Memory', 'Are you sure you want to delete this memory?')
    : await confirm('Are you sure you want to delete this memory?');
  if (!confirmed) return;

  try {
    await ipcInvoke('delete_system_note', { id });
    systemNotesCache = null;
    loadSystemNotes({ force: true }); // Refresh list
    showToast('Memory deleted');
  } catch (e) {
    console.error('[Memory] Delete failed:', e);
    showToast('Error deleting memory');
  }
}

// Manual Add Note button handler
const addNoteBtn = document.getElementById('add-note-btn');
const newNoteInput = document.getElementById('new-note-input');

if (addNoteBtn && newNoteInput) {
  addNoteBtn.addEventListener('click', async () => {
    const content = newNoteInput.value.trim();
    if (!content) {
      showToast('Please enter a note');
      return;
    }

    try {
      const id = await ipcInvoke('add_system_note', { content });
      console.log('[Memory] Saved note with ID:', id);
      showToast('Memory saved!');
      newNoteInput.value = '';
      systemNotesCache = null;
      loadSystemNotes({ force: true }); // Refresh list
    } catch (e) {
      console.error('[Memory] Save failed:', e);
      showToast('Error saving memory');
    }
  });

  // Also allow Enter key to add note
  newNoteInput.addEventListener('keypress', (e) => {
    if (e.key === 'Enter') {
      addNoteBtn.click();
    }
  });
}

// ============== LLM-Triggered Memory Updates ==============
// Extracts [MEMORY_UPDATE: ...] markers from AI response and prompts for confirmation
function extractMemoryUpdates(text) {
  const regex = /\[MEMORY_UPDATE:\s*(.+?)\]/gi;
  const matches = [];
  let match;
  while ((match = regex.exec(text)) !== null) {
    matches.push(match[1].trim());
  }
  return matches;
}

async function processMemoryUpdates(responseText) {
  const updates = extractMemoryUpdates(responseText);
  if (updates.length === 0) return;

  console.log('[MEMORY] Detected updates in AI response:', updates);

  // Fetch existing notes to prevent duplicate entries
  let existingNotes = [];
  try {
    const config = await ipcInvoke('get_config');
    if (config && config.settings && Array.isArray(config.settings.system_notes)) {
      existingNotes = config.settings.system_notes.map(n => (n.content || '').toLowerCase().trim());
    }
  } catch (_) {}

  for (const content of updates) {
    const cleanContent = content.trim();
    if (!cleanContent || cleanContent.length < 4) continue;
    const lower = cleanContent.toLowerCase();

    // Skip if already represented in memory notes
    if (existingNotes.some(existing => existing.includes(lower) || lower.includes(existing))) {
      console.log('[MEMORY] Fact already saved in memory:', cleanContent);
      continue;
    }

    try {
      const id = await ipcInvoke('add_system_note', { content: cleanContent });
      existingNotes.push(lower);
      console.log('[MEMORY] Saved note with ID:', id);
      const toastText = cleanContent.length > 40 ? cleanContent.slice(0, 37) + '...' : cleanContent;
      showToast('💾 Memory saved: ' + toastText);
    } catch (e) {
      console.error('[MEMORY] Save failed:', e);
      showToast('Error saving memory');
    }
  }
}

// Listen for background memory distillation events ("Dreaming")
if (window.__TAURI__ && window.__TAURI__.event) {
  window.__TAURI__.event.listen('memory-updated', () => {
    console.log('[MEMORY] Background memory distillation consolidated new facts.');
    showToast('💾 Background memory consolidated!');
  });
}

// ============== Personalization Settings (ChatGPT-style) ==============
const personalizationSettings = {
  baseStyle: 'professional',
  characteristics: {
    warm: 1,
    enthusiastic: 1,
    headers: 2,
    emoji: 1,
    empathy: 1
  },
  customInstructions: '',
  aboutYou: {
    nickname: '',
    occupation: '',
    interests: ''
  },
  memoryEnabled: true,
  chatHistoryEnabled: true
};

// Load personalization settings from backend (preferred) or localStorage (fallback)
async function loadPersonalizationSettings() {
  try {
    // Try to load from backend first
    const settings = await ipcInvoke('get_personalization');
    if (settings) {
      Object.assign(personalizationSettings, settings);
      console.log('[Personalization] Loaded from backend');
    }
    applyPersonalizationToUI();
  } catch (e) {
    console.warn('[Personalization] Backend load failed, trying localStorage:', e);
    // Fallback to localStorage
    try {
      const saved = localStorage.getItem('personalizationSettings');
      if (saved) {
        const parsed = JSON.parse(saved);
        Object.assign(personalizationSettings, parsed);
      }
      applyPersonalizationToUI();
    } catch (e2) {
      console.error('[Personalization] Failed to load from any source:', e2);
    }
  }
}

// Save personalization settings to backend (preferred) and localStorage (backup)
async function savePersonalizationSettings() {
  const saveStatus = document.getElementById('custom-instructions-save-status');
  if (saveStatus) {
    saveStatus.textContent = 'Saving...';
    saveStatus.style.color = 'var(--accent)';
  }

  try {
    // Save to backend
    await ipcInvoke('save_personalization', { settings: personalizationSettings });
    console.log('[Personalization] Saved to backend');
    if (saveStatus) {
      saveStatus.textContent = 'Saved';
      saveStatus.style.color = '#81c995';
      setTimeout(() => {
        if (saveStatus.textContent === 'Saved') {
          saveStatus.textContent = '';
        }
      }, 2000);
    }
  } catch (e) {
    console.warn('[Personalization] Backend save failed:', e);
    if (saveStatus) {
      saveStatus.textContent = 'Error saving';
      saveStatus.style.color = '#f28b82';
    }
  }

  // Also save to localStorage as backup
  try {
    localStorage.setItem('personalizationSettings', JSON.stringify(personalizationSettings));
  } catch (e) {
    console.error('[Personalization] LocalStorage backup failed:', e);
  }
}

// Apply settings to UI elements
function applyPersonalizationToUI() {
  // Custom instructions
  const customInstructions = document.getElementById('custom-instructions-input');
  if (customInstructions) customInstructions.value = personalizationSettings.customInstructions;

  // Memory toggles
  const memoryToggle = document.getElementById('memory-enabled-toggle');
  const chatHistoryToggle = document.getElementById('chat-history-enabled-toggle');

  if (memoryToggle) memoryToggle.checked = personalizationSettings.memoryEnabled;
  if (chatHistoryToggle) chatHistoryToggle.checked = personalizationSettings.chatHistoryEnabled;
}

// Initialize personalization UI handlers
function initPersonalizationHandlers() {
  // Custom instructions textarea
  const customInstructions = document.getElementById('custom-instructions-input');
  if (customInstructions) {
    let debounceTimer;
    customInstructions.oninput = () => {
      clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        personalizationSettings.customInstructions = customInstructions.value;
        savePersonalizationSettings();
      }, 500);
    };
  }

  // Memory toggles
  const memoryToggle = document.getElementById('memory-enabled-toggle');
  if (memoryToggle) {
    memoryToggle.onchange = () => {
      personalizationSettings.memoryEnabled = memoryToggle.checked;
      savePersonalizationSettings();
    };
  }

  const chatHistoryToggle = document.getElementById('chat-history-enabled-toggle');
  if (chatHistoryToggle) {
    chatHistoryToggle.onchange = () => {
      personalizationSettings.chatHistoryEnabled = chatHistoryToggle.checked;
      savePersonalizationSettings();
    };
  }

  // Manage memory button - show memories list
  const manageMemoryBtn = document.getElementById('manage-memory-btn');
  const memoriesListSection = document.getElementById('memories-list-section');
  if (manageMemoryBtn && memoriesListSection) {
    manageMemoryBtn.onclick = () => {
      const isVisible = memoriesListSection.style.display !== 'none';
      memoriesListSection.style.display = isVisible ? 'none' : 'block';
      manageMemoryBtn.textContent = isVisible ? 'Manage' : 'Hide';
      if (!isVisible) loadSystemNotes();
    };
  }
}

// Theme and Accent Settings Handler
export function initThemeAndAccent() {
  const themeOptions = document.querySelectorAll('.theme-option');
  const colorSwatches = document.querySelectorAll('.color-swatch');
  const customColorInput = document.getElementById('custom-accent-color');

  themeOptions.forEach(option => {
    option.onclick = () => {
      themeOptions.forEach(o => o.classList.remove('active'));
      option.classList.add('active');
      const theme = option.dataset.theme;

      if (theme === 'light') {
        document.body.classList.add('light-theme');
      } else if (theme === 'dark') {
        document.body.classList.remove('light-theme');
      } else if (theme === 'system') {
        const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;
        document.body.classList.toggle('light-theme', !prefersDark);
      }

      localStorage.setItem('theme', theme);
    };
  });

  function setAccentColor(color) {
    if (!color) return;
    document.documentElement.style.setProperty('--accent', color);
    document.documentElement.style.setProperty('--accent-hover', color + 'cc');
    localStorage.setItem('accentColor', color);
  }

  colorSwatches.forEach(swatch => {
    swatch.onclick = () => {
      colorSwatches.forEach(s => s.classList.remove('active'));
      swatch.classList.add('active');
      setAccentColor(swatch.dataset.color);
      if (customColorInput) customColorInput.value = swatch.dataset.color;
    };
  });

  if (customColorInput) {
    customColorInput.oninput = () => {
      colorSwatches.forEach(s => s.classList.remove('active'));
      setAccentColor(customColorInput.value);
    };
  }

  // Load saved theme and color on startup
  const savedTheme = localStorage.getItem('theme');
  const savedColor = localStorage.getItem('accentColor');

  if (savedTheme && themeOptions.length > 0) {
    themeOptions.forEach(o => o.classList.remove('active'));
    const activeTheme = document.querySelector(`.theme-option[data-theme="${savedTheme}"]`);
    if (activeTheme) activeTheme.classList.add('active');

    if (savedTheme === 'light') {
      document.body.classList.add('light-theme');
    }
  }

  if (savedColor) {
    setAccentColor(savedColor);
    colorSwatches.forEach(s => s.classList.remove('active'));
    const activeSwatch = document.querySelector(`.color-swatch[data-color="${savedColor}"]`);
    if (activeSwatch) activeSwatch.classList.add('active');
    if (customColorInput) customColorInput.value = savedColor;
  }
}

export function initPersonalContextAndMemory(deps = {}) {
  // Load settings on startup
  loadPersonalContext();
  loadPersonalizationSettings();
  initPersonalizationHandlers();
  initThemeAndAccent();

  // Wire mode toggle if elements exist
  const modeManualBtn = document.getElementById('mode-manual') || document.getElementById('mode-manual-btn');
  const modeAutoBtn = document.getElementById('mode-auto') || document.getElementById('mode-auto-btn');
  if (modeManualBtn && modeAutoBtn) {
    modeManualBtn.onclick = () => {
      if (deps.setIsAutoMode) deps.setIsAutoMode(false);
      window.isAutoMode = false;
      modeManualBtn.classList.add('active');
      modeAutoBtn.classList.remove('active');
    };

    modeAutoBtn.onclick = () => {
      if (deps.setIsAutoMode) deps.setIsAutoMode(true);
      window.isAutoMode = true;
      modeAutoBtn.classList.add('active');
      modeManualBtn.classList.remove('active');
    };
  }

  // Attach to window for global access
  window.loadPersonalContext = loadPersonalContext;
  window.savePersonalContext = savePersonalContext;
  window.loadSystemNotes = loadSystemNotes;
  window.processMemoryUpdates = processMemoryUpdates;
  window.loadPersonalizationSettings = loadPersonalizationSettings;
  window.initThemeAndAccent = initThemeAndAccent;
}

// Auto-bind on DOM ready if elements are present
if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', () => initPersonalContextAndMemory(), { once: true });
} else {
  setTimeout(() => initPersonalContextAndMemory(), 100);
}

export {
  loadPersonalContext,
  savePersonalContext,
  loadSystemNotes,
  deleteSystemNote,
  extractMemoryUpdates,
  processMemoryUpdates,
  loadPersonalizationSettings,
  savePersonalizationSettings
};
