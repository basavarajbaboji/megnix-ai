/**
 * Web Search Engine & Toggle Module
 * Handles web search modes (Instant / Deep / Research), UI indicator toggling,
 * background search step streaming, and web answer extraction.
 * Extracted from main.js into a modular component.
 */

import { getMainThinkingIndicator } from './chat_renderer.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[WEB_AI] Tauri invoke is not available'));
};

const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};

// Web Search State
let webSearchEnabled = localStorage.getItem('webSearchEnabled') === 'true';
let searchMode = localStorage.getItem('searchMode') || 'web'; // 'web', 'deep', or 'research'
let webSearchStartTime = 0;
let latestWebSearchStep = null;
let webSearchDisplayTimer = null;

export function isWebSearchEnabled() {
  return Boolean(webSearchEnabled);
}

export function getSearchMode() {
  return searchMode;
}

export function toggleWebSearch() {
  webSearchEnabled = !webSearchEnabled;
  localStorage.setItem('webSearchEnabled', String(webSearchEnabled));
  updateWebSearchUI();
  console.log(`[WEB_AI] Web search mode: ${webSearchEnabled ? 'ON' : 'OFF'}`);
  return webSearchEnabled;
}

export function setSearchMode(mode) {
  searchMode = mode;
  localStorage.setItem('searchMode', mode);
  webSearchEnabled = true;
  localStorage.setItem('webSearchEnabled', 'true');
  updateWebSearchUI();
  console.log(`[WEB_AI] Search mode set to: ${mode}`);
}

export function updateWebSearchUI() {
  const btn = document.getElementById('web-search-toggle');
  if (btn) {
    btn.classList.toggle('active', webSearchEnabled);
    if (!webSearchEnabled) {
      btn.title = 'Web Search OFF (click to enable)';
      btn.innerHTML = '<svg viewBox="0 0 24 24" width="1.1em" height="1.1em" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;"><circle cx="12" cy="12" r="10"></circle><line x1="2" y1="12" x2="22" y2="12"></line><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"></path></svg>';
      btn.style.background = 'transparent';
      btn.style.borderColor = '#555';
      btn.style.boxShadow = 'none';
    } else if (searchMode === 'research') {
      btn.title = 'Research Mode (60 URLs, 3-wave deep extraction)';
      btn.innerHTML = '<svg viewBox="0 0 24 24" width="1.1em" height="1.1em" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;"><path d="M9 3h6M10 3v5.5L4.7 17.6A2 2 0 0 0 6.4 21h11.2a2 2 0 0 0 1.7-3.4L14 8.5V3M8.5 14h7"></path></svg>';
      btn.style.background = 'linear-gradient(135deg, #f97316, #ef4444)';
      btn.style.borderColor = 'transparent';
      btn.style.boxShadow = '0 0 8px rgba(249, 115, 22, 0.5)';
    } else if (searchMode === 'deep') {
      btn.title = 'Deep Search (live page text extraction)';
      btn.innerHTML = '<svg viewBox="0 0 24 24" width="1.1em" height="1.1em" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>';
      btn.style.background = 'linear-gradient(135deg, #6366f1, #a855f7)';
      btn.style.borderColor = 'transparent';
      btn.style.boxShadow = '0 0 8px rgba(168, 85, 247, 0.5)';
    } else {
      btn.title = 'Instant Search (quick snippets)';
      btn.innerHTML = '<svg viewBox="0 0 24 24" width="1.1em" height="1.1em" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;"><circle cx="12" cy="12" r="10"></circle><line x1="2" y1="12" x2="22" y2="12"></line><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"></path></svg>';
      btn.style.background = '#4CAF50';
      btn.style.borderColor = 'transparent';
      btn.style.boxShadow = '0 0 8px rgba(76, 175, 80, 0.5)';
    }
  }

  // Update active state in the attachment dropdown options
  const webOpt = document.getElementById('web-search-mode-opt');
  const deepOpt = document.getElementById('deep-search-mode-opt');
  const researchOpt = document.getElementById('research-mode-opt');
  if (webOpt && deepOpt) {
    if (webSearchEnabled) {
      webOpt.classList.toggle('active-mode', searchMode === 'web');
      deepOpt.classList.toggle('active-mode', searchMode === 'deep');
      if (researchOpt) researchOpt.classList.toggle('active-mode', searchMode === 'research');
    } else {
      webOpt.classList.remove('active-mode');
      deepOpt.classList.remove('active-mode');
      if (researchOpt) researchOpt.classList.remove('active-mode');
    }
  }
}

export function initWebSearchToggle() {
  const inputWrapper = document.querySelector('.input-wrapper');
  if (!inputWrapper || document.getElementById('web-search-toggle')) return;

  const btn = document.createElement('button');
  btn.id = 'web-search-toggle';
  btn.type = 'button';
  btn.style.cssText = `
    border: 1px solid #555;
    border-radius: 50%;
    width: 32px;
    height: 32px;
    font-size: 16px;
    cursor: pointer;
    margin-right: 8px;
    transition: all 0.2s ease;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: center;
  `;
  btn.addEventListener('click', (e) => {
    e.preventDefault();
    toggleWebSearch();
  });

  const micBtn = document.getElementById('mic-btn');
  if (micBtn) {
    inputWrapper.insertBefore(btn, micBtn);
  } else {
    const actionBtn = document.getElementById('action-btn');
    if (actionBtn) {
      inputWrapper.insertBefore(btn, actionBtn);
    }
  }

  updateWebSearchUI();
  console.log('[WEB_AI] Web search toggle button initialized');
}

export async function performWebSearch(query) {
  console.log('[WEB_AI] Performing web search for:', query);

  try {
    const result = await ipcInvoke('web_search_answer', {
      query,
      useEmbeddings: false,
      deepSearch: Boolean(webSearchEnabled) && searchMode === 'deep'
    });

    if (!result || !result.success) {
      return {
        success: false,
        answer: result?.answer || "I couldn't find information about this.",
        sources: []
      };
    }

    let formattedAnswer = result.answer;
    if (result.sources && result.sources.length > 0) {
      formattedAnswer += '\n\n---\n**Sources:**\n';
      result.sources.forEach((src) => {
        const title = src.title || 'Source';
        formattedAnswer += `[${src.index}] [${title}](${src.url})\n`;
      });
    }

    return {
      success: true,
      answer: formattedAnswer,
      sources: result.sources,
      grounded: result.grounded
    };
  } catch (e) {
    console.error('[WEB_AI] Search failed:', e);
    return {
      success: false,
      answer: 'Web search failed: ' + e.message,
      sources: []
    };
  }
}

export function initWebSearch() {
  // Listen for background web search steps
  listen('web-search-step', (event) => {
    const step = event.payload;
    latestWebSearchStep = step;

    if (!webSearchStartTime) {
      webSearchStartTime = Date.now();
    }

    const elapsed = Date.now() - webSearchStartTime;
    const thinkingIndicator = getMainThinkingIndicator();
    if (!thinkingIndicator) return;

    if (webSearchDisplayTimer) {
      clearTimeout(webSearchDisplayTimer);
      webSearchDisplayTimer = null;
    }

    const updateUI = (text) => {
      const el = getMainThinkingIndicator();
      if (el) el.textContent = text;
    };

    const caIsStreaming = typeof window !== 'undefined' && Boolean(window.caIsStreaming);

    if (elapsed > 600) {
      updateUI(step);
      if (caIsStreaming) {
        const caThinking = document.getElementById('ca-typing');
        if (caThinking) caThinking.innerText = step;
      }
    } else {
      webSearchDisplayTimer = setTimeout(() => {
        if (latestWebSearchStep) {
          updateUI(latestWebSearchStep);
          if (caIsStreaming) {
            const caThinking = document.getElementById('ca-typing');
            if (caThinking) caThinking.innerText = latestWebSearchStep;
          }
        }
      }, 600 - elapsed);
    }
  });

  // Expose on window
  if (typeof window !== 'undefined') {
    window.toggleWebSearch = toggleWebSearch;
    window.setSearchMode = setSearchMode;
    window.updateWebSearchUI = updateWebSearchUI;
    window.performWebSearch = performWebSearch;
    window.initWebSearchToggle = initWebSearchToggle;
    window.isWebSearchEnabled = isWebSearchEnabled;
    window.getSearchMode = getSearchMode;
  }

  // Bind initial button
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => {
      setTimeout(initWebSearchToggle, 500);
      setTimeout(initWebSearchToggle, 1500);
    }, { once: true });
  } else {
    setTimeout(initWebSearchToggle, 100);
  }
}
