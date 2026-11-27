/**
 * Welcome Screen & Quick Actions Dashboard Module
 * Handles welcome screen telemetry updates (terminals, external services, tasks),
 * quick action suggestions, capability cards, and recent activity history.
 * Extracted from main.js into a modular component.
 */

import { UI_STATE, AppState } from './state.js';
import { ProcessManager } from './process_manager.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[WELCOME] Tauri invoke is not available'));
};

let currentDeps = {};

export async function updateWelcomeScreenStatus() {
  const badgeCount = document.getElementById('welcome-terminal-count');
  const badgeDot = document.getElementById('welcome-terminal-dot');
  const stripText = document.getElementById('status-strip-text');

  const googleDot = document.getElementById('google-service-dot');
  const microsoftDot = document.getElementById('microsoft-service-dot');

  if (!badgeCount && !stripText) return; // Not on welcome screen

  let terminalsCount = 0;
  let terminalsList = [];
  let googleConnected = false;
  let microsoftConnected = false;

  try {
    const [data, googleStatus, msStatus] = await Promise.all([
      ipcInvoke('list_terminal_inventory').catch(() => null),
      ipcInvoke('get_google_status').catch(() => null),
      ipcInvoke('get_microsoft_status').catch(() => null)
    ]);

    if (data) {
      const visible = data.visible_terminals || data.terminals || [];
      const headless = data.headless_terminals || [];
      terminalsCount = visible.length + headless.length;

      terminalsList = [
        ...visible.map((t) => ({ id: t.pid, name: t.human_name || t.window_title || 'Terminal', type: 'visible', meta: t.cwd })),
        ...headless.map((t) => ({ id: t.uuid, name: t.title || t.cmd_str || 'Headless Session', type: 'headless', meta: t.status }))
      ];
    }

    if (googleStatus && googleStatus.connected) {
      googleConnected = true;
    }

    if (msStatus && msStatus.connected) {
      microsoftConnected = true;
    }
  } catch (err) {
    console.warn('[DASHBOARD] Failed to parallel fetch statuses:', err);
  }

  if (badgeCount) {
    badgeCount.textContent = `${terminalsCount} Session${terminalsCount !== 1 ? 's' : ''}`;
  }
  if (badgeDot) {
    if (terminalsCount > 0) {
      badgeDot.classList.add('active');
    } else {
      badgeDot.classList.remove('active');
    }
  }

  let servicesCount = 1;
  if (googleConnected) servicesCount++;
  if (microsoftConnected) servicesCount++;

  if (googleDot) {
    googleDot.className = googleConnected ? 'service-dot active' : 'service-dot pending';
  }

  if (microsoftDot) {
    microsoftDot.className = microsoftConnected ? 'service-dot active' : 'service-dot pending';
  }

  let activeTasksCount = 0;
  if (typeof ProcessManager !== 'undefined' && ProcessManager.activeProcesses) {
    activeTasksCount = ProcessManager.activeProcesses.filter((p) => p.status === 'RUNNING' || p.status === 'STARTING').length;
  }

  if (stripText) {
    stripText.textContent = `READY • ${terminalsCount} Session${terminalsCount !== 1 ? 's' : ''} • ${servicesCount} Service${servicesCount !== 1 ? 's' : ''} • ${activeTasksCount} Task${activeTasksCount !== 1 ? 's' : ''}`;
  }

  const popoverList = document.getElementById('terminal-popover-list');
  if (popoverList) {
    popoverList.innerHTML = '';
    if (terminalsList.length === 0) {
      popoverList.innerHTML = '<div class="popover-empty">No active terminal sessions</div>';
    } else {
      terminalsList.forEach((term, idx) => {
        const item = document.createElement('div');
        item.className = 'popover-item';
        item.innerHTML = `
          <div class="popover-item-header">
            <span class="popover-item-name" title="${term.name}">#${idx + 1} ${term.name}</span>
            <span class="popover-item-type ${term.type}">${term.type}</span>
          </div>
          <div class="popover-item-meta">PID: ${term.id}</div>
          ${term.meta ? `<div class="popover-item-meta" style="font-size: 9px; opacity: 0.7; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;">${term.meta}</div>` : ''}
        `;
        popoverList.appendChild(item);
      });
    }
  }
}

export function triggerDashboardAction(promptText) {
  const chatInput = document.getElementById('chat-input');
  if (!chatInput) return;

  chatInput.value = promptText;
  chatInput.dispatchEvent(new Event('input', { bubbles: true }));
  chatInput.focus();

  if (typeof AppState !== 'undefined' && AppState.state === UI_STATE.IDLE) {
    AppState.transition(UI_STATE.READY);
  }

  const inputWrapper = document.querySelector('.input-wrapper');
  if (inputWrapper) {
    inputWrapper.classList.add('card-triggered-glow');
    setTimeout(() => {
      inputWrapper.classList.remove('card-triggered-glow');
    }, 800);
  }
}

export function logRecentActivity(activityText) {
  try {
    let activities = JSON.parse(localStorage.getItem('megnixRecentActivity') || '[]');
    activities.unshift({
      text: activityText,
      timestamp: Date.now()
    });
    activities = activities.slice(0, 3);
    localStorage.setItem('megnixRecentActivity', JSON.stringify(activities));
    renderRecentActivity();
  } catch (e) {
    console.error('Failed to log activity:', e);
  }
}

export function renderRecentActivity() {
  const activityList = document.getElementById('recent-activity-list');
  if (!activityList) return;

  try {
    const activities = JSON.parse(localStorage.getItem('megnixRecentActivity') || '[]');
    if (activities.length > 0) {
      activityList.innerHTML = '';
      activities.forEach((act) => {
        const item = document.createElement('div');
        item.className = 'recent-activity-item';
        item.innerHTML = `
          <span class="activity-status-icon">✓</span>
          <span class="activity-text" title="${act.text}">${act.text}</span>
        `;
        activityList.appendChild(item);
      });
    }
  } catch (e) {
    console.error('Failed to render recent activity:', e);
  }
}

export function initWelcomeDashboard(deps = {}) {
  currentDeps = deps;

  if (typeof window !== 'undefined') {
    window.updateWelcomeScreenStatus = updateWelcomeScreenStatus;
    window.triggerDashboardAction = triggerDashboardAction;
    window.logRecentActivity = logRecentActivity;
    window.renderRecentActivity = renderRecentActivity;
    window.initWelcomeDashboard = initWelcomeDashboard;
  }

  function bindWelcomeUI() {
    const cards = document.querySelectorAll('.capability-card');
    const pills = document.querySelectorAll('.quick-action-pill');
    const badge = document.getElementById('welcome-terminal-badge');
    const popover = document.getElementById('terminal-popover');

    cards.forEach((card) => {
      card.onclick = () => {
        const promptText = card.getAttribute('data-prompt');
        triggerDashboardAction(promptText);
        const titleEl = card.querySelector('.capability-card-title');
        const titleText = titleEl ? titleEl.textContent : 'Card';
        logRecentActivity(`✓ ${titleText} triggered`);
      };
    });

    pills.forEach((pill) => {
      pill.onclick = () => {
        const promptText = pill.getAttribute('data-prompt');
        triggerDashboardAction(promptText);
        logRecentActivity(`✓ ${pill.textContent.trim()} triggered`);
      };
    });

    if (badge && popover) {
      badge.onclick = (e) => {
        e.stopPropagation();
        popover.classList.toggle('hidden');
        if (!popover.classList.contains('hidden')) {
          updateWelcomeScreenStatus();
        }
      };

      document.addEventListener('click', (e) => {
        if (!badge.contains(e.target) && !popover.contains(e.target)) {
          popover.classList.add('hidden');
        }
      });
    }

    renderRecentActivity();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bindWelcomeUI);
  } else {
    bindWelcomeUI();
  }
}
