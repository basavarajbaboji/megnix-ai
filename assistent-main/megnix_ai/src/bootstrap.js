/**
 * Immediate Runtime Bootstrap
 * Universal safety net for IPC, HTML escaping, and legacy DOM bindings.
 * Loaded synchronously as an external script to satisfy CSP 'self' directive.
 */
(function() {
  // 1. Universal ipcInvoke that works in both Tauri v1 and v2
  if (!window.ipcInvoke) {
    window.ipcInvoke = function(cmd, args) {
      var fn = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
      if (typeof fn === 'function') {
        return fn(cmd, args || {});
      }
      return Promise.reject(new Error('[IPC] Tauri invoke is not available for ' + cmd));
    };
  }

  // 2. Universal escapeHtml available globally
  if (!window.escapeHtml) {
    window.escapeHtml = function(str) {
      if (!str) return '';
      return String(str)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
    };
  }

  // 3. Fallback DOM accessors to prevent ReferenceError in module evaluations
  var defineDomAccessor = function(prop, id) {
    if (!(prop in window)) {
      Object.defineProperty(window, prop, {
        get: function() { return document.getElementById(id); },
        set: function(val) { Object.defineProperty(window, prop, { value: val, writable: true, configurable: true }); },
        configurable: true,
        enumerable: true
      });
    }
  };
  defineDomAccessor('characterAIBtn', 'character-ai-btn');
  defineDomAccessor('chatInput', 'chat-input');
  defineDomAccessor('actionBtn', 'action-btn');
  defineDomAccessor('welcomeScreen', 'welcome-screen');
  defineDomAccessor('chatHistory', 'chat-history');
})();
