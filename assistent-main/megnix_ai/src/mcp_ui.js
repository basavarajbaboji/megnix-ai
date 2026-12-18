// src/mcp_ui.js
// Senior Lead MCP Store Controller with Smart Zero-Config & Key-Required Input Workflow

function getIpcInvoke() {
  if (typeof window.ipcInvoke === 'function') return window.ipcInvoke;
  if (typeof window.invoke === 'function') return window.invoke;
  if (window.__TAURI__?.core?.invoke) return window.__TAURI__.core.invoke;
  if (window.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke;
  return null;
}

let pendingConnectItem = null;

window.loadMcpServers = async function() {
  const listContainer = document.getElementById('mcp-servers-list');
  const badgeEl = document.getElementById('mcp-servers-count-badge');
  const invokeFn = getIpcInvoke();

  if (!invokeFn) return;

  try {
    const activeServers = await invokeFn('get_mcp_servers');
    if (badgeEl) badgeEl.innerText = activeServers ? activeServers.length : 0;
    
    if (listContainer) {
      window.renderMcpServersSenior(activeServers || []);
    }
    window.renderMcpStoreCatalog('', activeServers || []);
  } catch (e) {
    console.error('[MCP UI] Failed to load MCP servers:', e);
    if (listContainer) listContainer.innerHTML = '<div class="no-providers-msg">Failed to load active MCP servers</div>';
    window.renderMcpStoreCatalog('', []);
  }
};

window.renderMcpStoreCatalog = function(query = '', activeServers = []) {
  const catalogContainer = document.getElementById('mcp-store-catalog-list');
  if (!catalogContainer) return;

  const catalog = window.MCP_CATALOG_50 || [];
  const activeNames = new Set((activeServers || []).map(s => s.name.toLowerCase()));

  const filtered = catalog.filter(item => {
    if (!query.trim()) return true;
    const q = query.toLowerCase();
    return (
      item.name.toLowerCase().includes(q) ||
      item.description.toLowerCase().includes(q) ||
      item.category.toLowerCase().includes(q)
    );
  });

  const headerTitle = document.getElementById('mcp-catalog-header-title');
  if (headerTitle) {
    headerTitle.innerText = query.trim() ? `Search Results (${filtered.length})` : `Available MCP Servers (${catalog.length})`;
  }

  if (filtered.length === 0) {
    catalogContainer.innerHTML = `
      <div class="no-providers-msg" style="padding: 20px; text-align: center; color: var(--text-secondary); font-size: 0.85rem;">
        No MCP servers match "${query}"
      </div>
    `;
    return;
  }

  catalogContainer.innerHTML = filtered.map(item => {
    const isConnected = activeNames.has(item.name.toLowerCase()) || activeNames.has(item.id.toLowerCase());
    const hasInputs = item.requiredInputs && item.requiredInputs.length > 0;
    
    return `
      <div class="mcp-store-row" style="display: flex; justify-content: space-between; align-items: flex-start; gap: 14px; padding: 14px 16px; border-radius: 10px; background: rgba(255, 255, 255, 0.03); border: 1px solid rgba(255, 255, 255, 0.06); backdrop-filter: blur(10px); transition: all 0.2s cubic-bezier(0.4, 0, 0.2, 1);">
        <div style="display: flex; gap: 14px; flex: 1; min-width: 0;">
          <div class="mcp-store-logo" style="width: 40px; height: 40px; border-radius: 10px; background: rgba(255,255,255,0.06); display: flex; align-items: center; justify-content: center; flex-shrink: 0; border: 1px solid rgba(255,255,255,0.08);">
            ${item.svg}
          </div>
          <div style="flex: 1; min-width: 0;">
            <div style="display: flex; align-items: center; gap: 8px; margin-bottom: 2px;">
              <div style="font-size: 0.925rem; font-weight: 600; color: #f3f4f6; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">${item.name}</div>
              <span style="font-size: 0.7rem; font-weight: 600; padding: 2px 6px; border-radius: 4px; background: rgba(99, 102, 241, 0.12); color: #818cf8; white-space: nowrap;">${item.category}</span>
              ${hasInputs ? `<span style="font-size: 0.68rem; font-weight: 600; padding: 2px 6px; border-radius: 4px; background: rgba(245, 158, 11, 0.15); color: #f59e0b; white-space: nowrap;">Key Required</span>` : `<span style="font-size: 0.68rem; font-weight: 600; padding: 2px 6px; border-radius: 4px; background: rgba(16, 185, 129, 0.15); color: #10b981; white-space: nowrap;">Zero Config</span>`}
            </div>
            <div style="font-size: 0.8rem; color: #9ca3af; line-height: 1.4; display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;">
              ${item.description}
            </div>
          </div>
        </div>
        
        <div id="mcp-action-cell-${item.id}" style="flex-shrink: 0; margin-top: 2px;">
          ${
            isConnected
              ? `<span style="font-size: 0.78rem; font-weight: 600; color: #10b981; padding: 6px 12px; border-radius: 6px; background: rgba(16, 185, 129, 0.12); display: inline-flex; align-items: center; gap: 4px;">✓ Connected</span>`
              : `<button data-mcp-action="connect" 
                        data-mcp-id="${item.id}"
                        title="Install ${item.name} MCP Server"
                        style="width: 34px; height: 34px; border-radius: 8px; border: 1px solid rgba(255,255,255,0.15); background: rgba(255,255,255,0.08); color: #fff; display: flex; align-items: center; justify-content: center; cursor: pointer; transition: all 0.2s ease;">
                  <svg viewBox="0 0 24 24" width="18" height="18" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"></path>
                    <polyline points="7 10 12 15 17 10"></polyline>
                    <line x1="12" y1="15" x2="12" y2="3"></line>
                  </svg>
                 </button>`
          }
        </div>
      </div>
    `;
  }).join('');
};

window.renderMcpServersSenior = function(servers) {
  const listContainer = document.getElementById('mcp-servers-list');
  if (!listContainer) return;

  if (!servers || servers.length === 0) {
    listContainer.innerHTML = `
      <div class="no-providers-msg" style="padding: 12px; text-align: center; color: var(--text-secondary); font-size: 0.82rem;">
        No active connected MCP subprocesses. Click the download icon (↓) on any server below to connect.
      </div>
    `;
    return;
  }

  listContainer.innerHTML = servers.map(srv => `
    <div class="mcp-card" style="margin-bottom: 8px; padding: 12px;">
      <div class="mcp-card-header" style="margin-bottom: 6px;">
        <div class="mcp-card-icon" style="background: rgba(16, 163, 127, 0.15); width: 32px; height: 32px;">
          <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <rect x="2" y="2" width="20" height="8" rx="2" ry="2"></rect>
            <rect x="2" y="14" width="20" height="8" rx="2" ry="2"></rect>
          </svg>
        </div>
        <div style="flex: 1; overflow: hidden;">
          <div style="display: flex; justify-content: space-between; align-items: center;">
            <div class="mcp-card-title" style="font-size: 0.875rem;">${srv.name}</div>
            <span class="mcp-badge-pill ${srv.enabled ? 'active' : ''}">
              <span class="mcp-badge-dot"></span> ${srv.enabled ? 'Active' : 'Disabled'}
            </span>
          </div>
          <div style="font-size: 0.75rem; font-family: var(--font-mono); color: var(--text-secondary); opacity: 0.8; margin-top: 2px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">
            ${srv.command} ${(srv.args || []).join(' ')}
          </div>
        </div>
      </div>
      <div class="mcp-card-footer" style="padding-top: 6px; margin-top: 2px;">
        <span style="font-size: 0.72rem; color: var(--text-muted);">JSON-RPC Stdio Transport</span>
        <div style="display: flex; gap: 6px;">
          <button data-mcp-action="toggle" data-mcp-name="${srv.name}" data-mcp-enabled="${!srv.enabled}" class="mcp-btn-install" style="padding: 4px 10px; font-size: 0.75rem;">
            ${srv.enabled ? 'Disable' : 'Enable'}
          </button>
          <button data-mcp-action="delete" data-mcp-name="${srv.name}" class="mcp-btn-install" style="padding: 4px 10px; font-size: 0.75rem; background: rgba(239,68,68,0.1); border-color: rgba(239,68,68,0.3); color: #ef4444;">
            Delete
          </button>
        </div>
      </div>
    </div>
  `).join('');
};

window.openSetupModal = function(catalogItem) {
  pendingConnectItem = catalogItem;
  const modal = document.getElementById('mcp-setup-modal');
  const title = document.getElementById('mcp-setup-modal-title');
  const fieldsContainer = document.getElementById('mcp-setup-modal-fields');

  if (!modal || !fieldsContainer) return;

  if (title) title.innerText = `Configure ${catalogItem.name}`;

  fieldsContainer.innerHTML = (catalogItem.requiredInputs || []).map((inp, idx) => `
    <div>
      <label style="display: block; font-size: 0.8rem; font-weight: 600; color: #d1d5db; margin-bottom: 6px;">${inp.label}</label>
      <input type="${inp.type || 'text'}" 
             data-mcp-input-idx="${idx}"
             class="settings-input" 
             placeholder="${inp.placeholder || ''}" 
             style="width: 100%; padding: 10px 12px; border-radius: 6px; border: 1px solid rgba(255,255,255,0.15); background: rgba(0,0,0,0.3); color: #fff; font-size: 0.85rem;" />
    </div>
  `).join('');

  modal.style.display = 'flex';
};

window.closeSetupModal = function() {
  const modal = document.getElementById('mcp-setup-modal');
  if (modal) modal.style.display = 'none';
  pendingConnectItem = null;
};

window.installCatalogMcpWithProgress = async function(id, name, command, args, env = null) {
  const cell = document.getElementById(`mcp-action-cell-${id}`);
  const invokeFn = getIpcInvoke();

  if (!invokeFn) {
    alert('Tauri IPC invoke not ready');
    return;
  }

  if (cell) {
    cell.innerHTML = `
      <div class="mcp-install-progress">
        <span class="mcp-spinner"></span>
        <span id="mcp-progress-text-${id}">Spawning (33%)...</span>
      </div>
      <div class="mcp-progress-bar-bg">
        <div id="mcp-progress-bar-${id}" class="mcp-progress-bar-fill" style="width: 33%;"></div>
      </div>
    `;
  }

  await new Promise(r => setTimeout(r, 400));
  const pText = document.getElementById(`mcp-progress-text-${id}`);
  const pBar = document.getElementById(`mcp-progress-bar-${id}`);

  if (pText) pText.innerText = 'Handshake (66%)...';
  if (pBar) pBar.style.width = '66%';
  await new Promise(r => setTimeout(r, 400));

  if (pText) pText.innerText = 'Initializing (100%)...';
  if (pBar) pBar.style.width = '100%';

  try {
    await invokeFn('add_mcp_server', { name, command, args, env });
    if (typeof showToast === 'function') {
      showToast(`Connected ${name} MCP server!`);
    }
    await window.loadMcpServers();
  } catch (e) {
    alert('Failed to connect MCP server: ' + e);
    await window.loadMcpServers();
  }
};

// CSP Event Delegation Handler
document.addEventListener('click', async (e) => {
  const btn = e.target.closest('[data-mcp-action]');
  if (!btn) return;

  const action = btn.getAttribute('data-mcp-action');
  const name = btn.getAttribute('data-mcp-name');
  const invokeFn = getIpcInvoke();

  if (action === 'connect') {
    const id = btn.getAttribute('data-mcp-id');
    const catalog = window.MCP_CATALOG_50 || [];
    const item = catalog.find(c => c.id === id || c.name === name);

    if (item) {
      if (item.requiredInputs && item.requiredInputs.length > 0) {
        window.openSetupModal(item);
      } else {
        window.installCatalogMcpWithProgress(item.id, item.name, item.command, item.args, null);
      }
    }
  } else if (action === 'toggle') {
    const enabled = btn.getAttribute('data-mcp-enabled') === 'true';
    if (invokeFn) {
      try {
        await invokeFn('toggle_mcp_server', { name, enabled });
        await window.loadMcpServers();
      } catch (err) {
        alert('Failed to toggle MCP server: ' + err);
      }
    }
  } else if (action === 'delete') {
    const confirmed = typeof window.showCustomConfirmModal === 'function'
      ? await window.showCustomConfirmModal('Delete MCP Server', `Delete MCP server '${name}'?`)
      : await confirm(`Delete MCP server '${name}'?`);
    if (!confirmed) return;
    if (invokeFn) {
      try {
        await invokeFn('delete_mcp_server', { name });
        await window.loadMcpServers();
      } catch (err) {
        alert('Failed to delete MCP server: ' + err);
      }
    }
  }
});

document.addEventListener('DOMContentLoaded', () => {
  // Modal Close / Cancel Buttons
  document.getElementById('mcp-setup-modal-close')?.addEventListener('click', window.closeSetupModal);
  document.getElementById('mcp-setup-modal-cancel')?.addEventListener('click', window.closeSetupModal);

  // Modal Submit Button
  document.getElementById('mcp-setup-modal-submit')?.addEventListener('click', () => {
    if (!pendingConnectItem) return;

    const item = pendingConnectItem;
    const env = {};
    const args = [...item.args];

    let valid = true;
    (item.requiredInputs || []).forEach((inp, idx) => {
      const inputEl = document.querySelector(`[data-mcp-input-idx="${idx}"]`);
      const val = inputEl?.value.trim();

      if (!val) {
        alert(`Please fill in '${inp.label}'.`);
        valid = false;
        return;
      }

      if (inp.envKey) {
        env[inp.envKey] = val;
      } else if (inp.argIndex !== undefined) {
        args[inp.argIndex] = val;
      }
    });

    if (!valid) return;

    window.closeSetupModal();
    window.installCatalogMcpWithProgress(item.id, item.name, item.command, args, Object.keys(env).length > 0 ? env : null);
  });

  // Live Search Listener with Real-Time Ecosystem npm & Registry Querying
  const searchInput = document.getElementById('mcp-store-search');
  let searchDebounceTimer = null;

  if (searchInput) {
    searchInput.addEventListener('input', (e) => {
      const val = e.target.value;
      window.renderMcpStoreCatalog(val);

      clearTimeout(searchDebounceTimer);
      if (val.trim().length >= 2 && typeof window.searchLiveMcpEcosystem === 'function') {
        searchDebounceTimer = setTimeout(async () => {
          const liveResults = await window.searchLiveMcpEcosystem(val);
          if (liveResults && liveResults.length > 0) {
            // Append live ecosystem discoveries to catalog
            const existingIds = new Set(window.MCP_CATALOG_50.map(s => s.id.toLowerCase()));
            for (const item of liveResults) {
              if (!existingIds.has(item.id.toLowerCase())) {
                window.MCP_CATALOG_50.push(item);
                existingIds.add(item.id.toLowerCase());
              }
            }
            window.renderMcpStoreCatalog(val);
          }
        }, 350);
      }
    });
  }

  // Manage Connected Toggle Button Listener
  const toggleBtn = document.getElementById('mcp-toggle-view-btn');
  const connectedContainer = document.getElementById('mcp-connected-container');
  if (toggleBtn && connectedContainer) {
    toggleBtn.addEventListener('click', () => {
      const isHidden = connectedContainer.style.display === 'none';
      connectedContainer.style.display = isHidden ? 'block' : 'none';
      toggleBtn.innerText = isHidden ? 'Hide Connected' : 'Manage Connected';
    });
  }

  // JSON Import Listener
  const importBtn = document.getElementById('mcp-import-json-btn');
  if (importBtn) {
    importBtn.addEventListener('click', async () => {
      const invokeFn = getIpcInvoke();
      if (!invokeFn) return;

      const jsonInput = prompt("Paste your MCP JSON Config (e.g. claude_desktop_config.json containing 'mcpServers'):");
      if (!jsonInput || !jsonInput.trim()) return;

      try {
        const parsed = JSON.parse(jsonInput.trim());
        const mcpServers = parsed.mcpServers || parsed;

        let importedCount = 0;
        for (const [sName, cfg] of Object.entries(mcpServers)) {
          if (cfg && cfg.command) {
            const cArgs = cfg.args || [];
            const cEnv = cfg.env || null;
            await invokeFn('add_mcp_server', { name: sName, command: cfg.command, args: cArgs, env: cEnv });
            importedCount++;
          }
        }

        if (importedCount > 0) {
          if (typeof showToast === 'function') showToast(`Successfully imported ${importedCount} MCP server(s)`);
          else alert(`Successfully imported ${importedCount} MCP server(s)`);
          await window.loadMcpServers();
        }
      } catch (e) {
        alert("Invalid JSON payload: " + e);
      }
    });
  }

  // Submenu Mutation Observer
  const mcpSubmenuEl = document.getElementById('mcp-submenu');
  if (mcpSubmenuEl) {
    const observer = new MutationObserver(() => {
      if (mcpSubmenuEl.classList.contains('active')) {
        window.loadMcpServers();
        if (typeof window.fetchLiveMcpRegistry === 'function') {
          window.fetchLiveMcpRegistry();
        }
      }
    });
    observer.observe(mcpSubmenuEl, { attributes: true, attributeFilter: ['class'] });
  }

  // Initial Load & Live Registry Auto-Sync
  setTimeout(() => {
    window.loadMcpServers();
    if (typeof window.fetchLiveMcpRegistry === 'function') {
      window.fetchLiveMcpRegistry();
    }
  }, 300);
});
