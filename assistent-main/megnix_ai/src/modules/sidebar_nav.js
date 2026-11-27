/**
 * Navigation & Sidebar Panel Controller
 * Handles sidebar button actions (New Chat, Open Project Workspace, Multi-Agent panel, Settings modal),
 * system panel collapse/expand, and responsive sidebar width collapse/expand state persistence.
 * Extracted from main.js into a modular component.
 */

const invoke = (...args) => {
  const fn = window.__TAURI__?.core?.invoke || window.ipcInvoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};

export function initSidebarNavigation(deps = {}) {
  const AppState = deps.AppState || window.AppState;
  const UI_MODE = deps.UI_MODE || window.UI_MODE || { CHAT: 'chat', MULTI_AGENT: 'multi_agent' };
  const createNewChat = deps.createNewChat || (() => (typeof window.createNewChat === 'function' ? window.createNewChat() : null));

  // New Chat / New Session button
  const newChatBtn = document.getElementById('new-chat-btn');
  if (newChatBtn) {
    newChatBtn.addEventListener('click', async () => {
      console.log('[UI] New Session button clicked');
      if (AppState?.setMode) AppState.setMode(UI_MODE.CHAT);
      await createNewChat();
    });
  }

  // Open Project / Workspace button
  const projectWorkspaceBtn = document.getElementById('project-workspace-btn');
  const projectWorkspaceLabel = document.getElementById('project-workspace-label');
  if (projectWorkspaceBtn) {
    projectWorkspaceBtn.addEventListener('click', async () => {
      console.log('[UI] Open Project button clicked');
      try {
        const dialog = window.__TAURI__?.dialog;
        if (!dialog?.open) return;
        const selected = await dialog.open({
          directory: true,
          multiple: false,
          title: 'Select Project Directory'
        });
        if (selected) {
          console.log('[UI] Selected directory:', selected);
          if (projectWorkspaceLabel) {
            projectWorkspaceLabel.innerText = 'Opening...';
          }
          const res = await invoke('open_workspace', { path: selected });
          console.log('[UI] open_workspace success:', res);
          if (projectWorkspaceLabel) {
            projectWorkspaceLabel.innerText = 'Project: ' + res.workspace_name;
          }
        }
      } catch (err) {
        console.error('[UI] Failed to open workspace:', err);
        if (projectWorkspaceLabel) {
          projectWorkspaceLabel.innerText = 'Open Project';
        }
      }
    });
  }

  // Multi Agent button
  const multiAgentBtn = document.getElementById('multi-agent-btn');
  if (multiAgentBtn) {
    multiAgentBtn.addEventListener('click', () => {
      console.log('[UI] Multi Agent mode activated');
      if (AppState?.setMode) AppState.setMode(UI_MODE.MULTI_AGENT);

      const maPanel = document.getElementById('multi-agent-panel');
      if (maPanel) {
        maPanel.classList.add('active');
      }
    });
  }

  // Settings button
  const settingsBtn = document.getElementById('settings-btn');
  if (settingsBtn) {
    settingsBtn.addEventListener('click', () => {
      console.log('[UI] Settings button clicked');
      const settingsModalEl = document.getElementById('settings-modal');
      if (settingsModalEl) {
        settingsModalEl.style.display = "block";
      }
    });
  }

  // Collapse/expand system panel
  const collapseSystemBtn = document.getElementById('collapse-system-btn');
  const systemPanel = document.getElementById('system-panel');

  if (collapseSystemBtn && systemPanel) {
    const isCollapsed = localStorage.getItem('systemPanelCollapsed') === 'true';
    if (isCollapsed) {
      systemPanel.classList.add('collapsed');
    }

    collapseSystemBtn.addEventListener('click', () => {
      systemPanel.classList.toggle('collapsed');
      const nowCollapsed = systemPanel.classList.contains('collapsed');
      localStorage.setItem('systemPanelCollapsed', nowCollapsed);
      console.log('[UI] System panel', nowCollapsed ? 'collapsed' : 'expanded');
    });
  }

  // Main sidebar collapse/expand toggle logic and persistence
  const sidebar = document.querySelector('.sidebar');
  const collapseBtn = document.getElementById('sidebar-collapse-btn');
  const expandBtn = document.getElementById('sidebar-expand-btn');

  if (sidebar && collapseBtn && expandBtn) {
    const isCollapsed = localStorage.getItem('sidebarCollapsed') === 'true';
    if (isCollapsed) {
      sidebar.classList.add('collapsed');
      expandBtn.classList.remove('hidden');
    }

    collapseBtn.addEventListener('click', () => {
      sidebar.classList.add('collapsed');
      expandBtn.classList.remove('hidden');
      localStorage.setItem('sidebarCollapsed', 'true');
    });

    expandBtn.addEventListener('click', () => {
      sidebar.classList.remove('collapsed');
      expandBtn.classList.add('hidden');
      localStorage.setItem('sidebarCollapsed', 'false');
    });
  }
}
