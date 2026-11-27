/**
 * Autonomous Tasks & Scheduled Reminders Manager (Autonomous & Continuous Execution)
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const listen = (event, handler) => {
  const fn = window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(event, handler);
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

export function initTasksAndReminders(deps = {}) {
  const getSessionId = deps.getSessionId || (() => window.currentSessionId || 'default');
  const setSessionId = deps.setSessionId || ((id) => { window.currentSessionId = id; });
  const loadSessionsFn = deps.loadSessions || (() => (typeof window.loadSessions === 'function' ? window.loadSessions() : null));
  const sendMessageFn = deps.sendMessage || (() => (typeof window.sendMessage === 'function' ? window.sendMessage() : null));

  const tasksBtn = document.getElementById('tasks-reminders-btn');
  const tasksBadge = document.getElementById('tasks-badge');
  const tasksModal = document.getElementById('tasks-modal');
  const tasksModalCloseBtn = document.getElementById('tasks-modal-close-btn');
  const toggleNewTaskFormBtn = document.getElementById('toggle-new-task-form-btn');
  const newTaskFormContainer = document.getElementById('new-task-form-container');
  const cancelNewTaskBtn = document.getElementById('cancel-new-task-btn');
  const saveNewTaskBtn = document.getElementById('save-new-task-btn');
  const taskTitleInput = document.getElementById('task-title-input');
  const taskTimeInput = document.getElementById('task-time-input');
  const taskPrioritySelect = document.getElementById('task-priority-select');
  const taskRecurrenceSelect = document.getElementById('task-recurrence-select');
  const taskSituationInput = document.getElementById('task-situation-input');
  const tasksItemsList = document.getElementById('tasks-items-list');
  const tasksEmptyState = document.getElementById('tasks-empty-state');

  const triggeredBanner = document.getElementById('triggered-task-banner');
  const triggeredTagLabel = document.getElementById('triggered-tag-label');
  const triggeredTitle = document.getElementById('triggered-banner-title');
  const triggeredPriority = document.getElementById('triggered-banner-priority');
  const triggeredSituation = document.getElementById('triggered-banner-situation');
  const triggeredDismissBtn = document.getElementById('triggered-dismiss-btn');

  const taskReportBanner = document.getElementById('task-report-banner');
  const taskReportTitle = document.getElementById('task-report-title');
  const taskReportBody = document.getElementById('task-report-body');
  const taskReportCloseBtn = document.getElementById('task-report-close-btn');

  let allTasks = [];
  let allHistory = [];
  let activeFilter = 'pending';
  let activeTriggeredTask = null;
  let bannerDismissTimer = null;

  function toLocalDatetimeString(date) {
    const pad = (n) => String(n).padStart(2, '0');
    const y = date.getFullYear();
    const m = pad(date.getMonth() + 1);
    const d = pad(date.getDate());
    const h = pad(date.getHours());
    const min = pad(date.getMinutes());
    return `${y}-${m}-${d}T${h}:${min}`;
  }

  function playChimeSound() {
    try {
      const ctx = new (window.AudioContext || window.webkitAudioContext)();
      const osc1 = ctx.createOscillator();
      const osc2 = ctx.createOscillator();
      const gain = ctx.createGain();

      osc1.type = 'sine';
      osc1.frequency.setValueAtTime(880, ctx.currentTime);
      osc2.type = 'sine';
      osc2.frequency.setValueAtTime(1320, ctx.currentTime + 0.12);

      gain.gain.setValueAtTime(0.15, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.6);

      osc1.connect(gain);
      osc2.connect(gain);
      gain.connect(ctx.destination);

      osc1.start(ctx.currentTime);
      osc1.stop(ctx.currentTime + 0.2);
      osc2.start(ctx.currentTime + 0.12);
      osc2.stop(ctx.currentTime + 0.6);
    } catch (e) {
      console.warn('[AUDIO] Unable to play chime sound:', e);
    }
  }

  function formatRelativeTime(isoStr) {
    if (!isoStr) return '';
    try {
      const target = new Date(isoStr);
      if (isNaN(target.getTime())) return isoStr;
      const now = new Date();
      const diffMs = target.getTime() - now.getTime();
      const diffMins = Math.round(diffMs / (60 * 1000));

      if (diffMins < -60) {
        return target.toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
      } else if (diffMins < 0) {
        return `Overdue by ${Math.abs(diffMins)}m`;
      } else if (diffMins <= 1) {
        return 'Due now';
      } else if (diffMins < 60) {
        return `In ${diffMins} mins`;
      } else if (diffMins < 24 * 60) {
        const hours = Math.floor(diffMins / 60);
        const mins = diffMins % 60;
        return `In ${hours}h ${mins}m`;
      } else {
        return target.toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
      }
    } catch {
      return isoStr;
    }
  }

  function formatRecurrenceLabel(rec) {
    if (!rec || rec === 'none') return '';
    switch (rec.toLowerCase()) {
      case 'hourly': return 'Every 1h';
      case 'every_2h': return 'Every 2h';
      case 'every_6h': return 'Every 6h';
      case 'every_12h': return 'Every 12h';
      case 'daily': return 'Daily / 24h';
      case 'weekly': return 'Weekly';
      default: return rec;
    }
  }

  async function loadTasks() {
    try {
      allTasks = await ipcInvoke('get_scheduled_tasks', {});
      if (!Array.isArray(allTasks)) allTasks = [];
    } catch (e) {
      console.warn('[TASKS] Failed to load tasks:', e);
      allTasks = [];
    }

    try {
      allHistory = await ipcInvoke('get_scheduled_task_history', { limit: 50 });
      if (!Array.isArray(allHistory)) allHistory = [];
    } catch (e) {
      console.warn('[TASKS] Failed to load task history:', e);
      allHistory = [];
    }

    // Update Tab counts
    const pendingCount = allTasks.filter(t => t.status === 'pending' || t.status === 'in_progress').length;
    const continuousCount = allTasks.filter(t => t.recurrence && t.recurrence !== 'none').length;
    const rescheduledCount = allTasks.filter(t => (t.rescheduled_count && t.rescheduled_count > 0) || t.status === 'postponed' || t.status === 'preponed').length;

    const countAllEl = document.getElementById('count-all');
    const countPendingEl = document.getElementById('count-pending');
    const countContinuousEl = document.getElementById('count-continuous');
    const countRescheduledEl = document.getElementById('count-rescheduled');
    const countHistoryEl = document.getElementById('count-history');

    if (countAllEl) countAllEl.textContent = allTasks.length;
    if (countPendingEl) countPendingEl.textContent = pendingCount;
    if (countContinuousEl) countContinuousEl.textContent = continuousCount;
    if (countRescheduledEl) countRescheduledEl.textContent = rescheduledCount;
    if (countHistoryEl) countHistoryEl.textContent = allHistory.length;

    // Update Sidebar Badge
    if (tasksBadge) {
      if (pendingCount > 0) {
        tasksBadge.textContent = pendingCount;
        tasksBadge.classList.remove('hidden');

        const hasUrgent = allTasks.some(t => {
          if (t.status !== 'pending') return false;
          if (t.priority !== 'critical' && t.priority !== 'high') return false;
          const diffMs = new Date(t.scheduled_time).getTime() - Date.now();
          return diffMs <= 15 * 60 * 1000;
        });

        if (hasUrgent) {
          tasksBadge.classList.add('has-urgent');
        } else {
          tasksBadge.classList.remove('has-urgent');
        }
      } else {
        tasksBadge.classList.add('hidden');
        tasksBadge.classList.remove('has-urgent');
      }
    }

    renderTasks();
  }

  function renderTasks() {
    if (!tasksItemsList || !tasksEmptyState) return;

    if (activeFilter === 'history') {
      if (allHistory.length === 0) {
        tasksEmptyState.style.display = 'flex';
        tasksItemsList.innerHTML = '';
        return;
      }
      tasksEmptyState.style.display = 'none';
      tasksItemsList.innerHTML = '';

      allHistory.forEach(h => {
        const card = document.createElement('div');
        card.className = 'task-history-card';
        const isSuccess = h.status === 'success' || h.status === 'completed';
        const statusBadge = isSuccess
          ? `<span class="priority-pill low">✅ SUCCESS</span>`
          : h.status === 'postponed'
          ? `<span class="priority-pill medium">⏳ POSTPONED</span>`
          : h.status === 'preponed'
          ? `<span class="priority-pill high">⚡ PREPONED</span>`
          : `<span class="priority-pill">${escapeHtml(h.status.toUpperCase())}</span>`;

        card.innerHTML = `
          <div class="history-card-header">
            <span class="history-card-title">${escapeHtml(h.task_title)}</span>
            ${statusBadge}
          </div>
          <div class="history-card-time">Executed at: ${escapeHtml(h.run_at.replace('T', ' ').substring(0, 19))}</div>
          ${h.report ? `<div class="history-report-box">${escapeHtml(h.report)}</div>` : ''}
        `;
        tasksItemsList.appendChild(card);
      });
      return;
    }

    let filtered = allTasks;
    if (activeFilter === 'pending') {
      filtered = allTasks.filter(t => t.status === 'pending' || t.status === 'in_progress' || t.status === 'triggered');
    } else if (activeFilter === 'continuous') {
      filtered = allTasks.filter(t => t.recurrence && t.recurrence !== 'none');
    } else if (activeFilter === 'rescheduled') {
      filtered = allTasks.filter(t => (t.rescheduled_count && t.rescheduled_count > 0) || t.status === 'postponed' || t.status === 'preponed');
    }

    if (filtered.length === 0) {
      tasksEmptyState.style.display = 'flex';
      tasksItemsList.innerHTML = '';
      return;
    }

    tasksEmptyState.style.display = 'none';
    tasksItemsList.innerHTML = '';

    filtered.forEach(task => {
      const card = document.createElement('div');
      card.className = `task-card ${task.status} ${task.priority}`;

      const relTime = formatRelativeTime(task.scheduled_time);
      const isDueNow = relTime.includes('Due now') || relTime.includes('Overdue');

      const isRecurring = task.recurrence && task.recurrence !== 'none';
      const recurrenceBadgeHtml = isRecurring
        ? `<span class="recurrence-badge" title="Continuous recurring loop">🔁 ${formatRecurrenceLabel(task.recurrence)}</span>`
        : '';

      const isRescheduled = task.rescheduled_count && task.rescheduled_count > 0;
      const rescheduledBadgeHtml = isRescheduled
        ? `<span class="rescheduled-badge" title="Original time: ${escapeHtml(task.original_time || '')}">🕒 Rescheduled ${task.rescheduled_count}x</span>`
        : '';

      card.innerHTML = `
        <button class="task-status-checkbox" title="${task.status === 'completed' ? 'Mark Pending' : 'Mark Completed'}"></button>
        <div class="task-card-main">
          <div class="task-card-header-row">
            <span class="task-card-title">${escapeHtml(task.title)}</span>
            <span class="priority-pill ${task.priority}">${task.priority.toUpperCase()}</span>
            ${recurrenceBadgeHtml}
            ${rescheduledBadgeHtml}
            <span class="creator-pill ${task.created_by}">${task.created_by === 'ai' ? '🤖 AI' : '👤 You'}</span>
          </div>
          <div class="task-card-time ${isDueNow ? 'due-now' : ''}">
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"></circle><polyline points="12 6 12 12 16 14"></polyline></svg>
            <span>${relTime} • ${escapeHtml(task.scheduled_time.replace('T', ' ').substring(0, 16))}</span>
          </div>
          ${task.situation ? `<div class="task-card-situation"><b>Instructions / Context:</b> ${escapeHtml(task.situation)}</div>` : ''}

          <!-- Quick Postpone / Prepone Actions -->
          <div class="card-quick-actions">
            <span style="font-size: 0.7rem; color: #9ca3af;">Postpone:</span>
            <button class="quick-chip-btn postpone" data-shift="15m" title="Postpone +15 minutes">+15m</button>
            <button class="quick-chip-btn postpone" data-shift="1h" title="Postpone +1 hour">+1h</button>
            <button class="quick-chip-btn postpone" data-shift="1d" title="Postpone +1 day">+1d</button>
            <span style="font-size: 0.7rem; color: #9ca3af; margin-left: 4px;">Prepone:</span>
            <button class="quick-chip-btn prepone" data-shift="-15m" title="Prepone -15 minutes">-15m</button>
            <button class="quick-chip-btn prepone" data-shift="-1h" title="Prepone -1 hour">-1h</button>
          </div>
        </div>
        <div class="task-card-actions">
          <button class="task-action-icon-btn ai-btn" title="Dispatch to AI now">
            <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"></path></svg>
          </button>
          <button class="task-action-icon-btn delete-btn" title="Delete task">
            <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg>
          </button>
        </div>
      `;

      // Wire status checkbox
      const checkbox = card.querySelector('.task-status-checkbox');
      checkbox.addEventListener('click', async (e) => {
        e.stopPropagation();
        const nextStatus = task.status === 'completed' ? 'pending' : 'completed';
        try {
          await ipcInvoke('update_scheduled_task_status', { id: task.id, status: nextStatus });
          await loadTasks();
        } catch (err) {
          console.error('[TASKS] Failed to toggle status:', err);
        }
      });

      // Wire Quick Postpone / Prepone buttons
      card.querySelectorAll('.quick-chip-btn').forEach(btn => {
        btn.addEventListener('click', async (e) => {
          e.stopPropagation();
          const shift = btn.getAttribute('data-shift');
          const currentMs = new Date(task.scheduled_time).getTime();
          let newMs = currentMs;

          if (shift === '15m') newMs += 15 * 60 * 1000;
          else if (shift === '1h') newMs += 60 * 60 * 1000;
          else if (shift === '1d') newMs += 24 * 60 * 60 * 1000;
          else if (shift === '-15m') newMs -= 15 * 60 * 1000;
          else if (shift === '-1h') newMs -= 60 * 60 * 1000;

          const kind = shift.startsWith('-') ? 'preponed' : 'postponed';
          const newIso = new Date(newMs).toISOString();

          try {
            await ipcInvoke('reschedule_scheduled_task', {
              id: task.id,
              newTime: newIso,
              kind,
              reason: `Quick ${kind} ${shift}`
            });
            await loadTasks();
          } catch (err) {
            console.error('[TASKS] Failed to reschedule task:', err);
          }
        });
      });

      // Wire Ask AI button
      const aiBtn = card.querySelector('.ai-btn');
      aiBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        if (tasksModal) tasksModal.style.display = 'none';
        handleTriggeredTask(task);
      });

      // Wire Delete button
      const deleteBtn = card.querySelector('.delete-btn');
      deleteBtn.addEventListener('click', async (e) => {
        e.stopPropagation();
        try {
          await ipcInvoke('delete_scheduled_task', { id: task.id });
          await loadTasks();
        } catch (err) {
          console.error('[TASKS] Failed to delete task:', err);
        }
      });

      tasksItemsList.appendChild(card);
    });
  }

  // AUTONOMOUS TASK EXECUTION HANDLER
  // Automatically notifies user that task is in process, dispatches directly to AI,
  // monitors completion, produces finished work report, and advances continuous loops.
  async function handleTriggeredTask(task) {
    if (!task) return;
    activeTriggeredTask = task;

    // Play chime sound
    playChimeSound();

    // Mark as in_progress in DB
    try {
      await ipcInvoke('update_scheduled_task_status', { id: task.id, status: 'in_progress' });
    } catch (e) {
      console.warn('[TASKS] Failed to mark task in_progress:', e);
    }

    // Reload tasks state so UI shows current status
    await loadTasks();

    // Show In-Process Banner
    if (triggeredBanner) {
      if (triggeredTagLabel) triggeredTagLabel.textContent = 'AI IN PROCESS';
      if (triggeredTitle) triggeredTitle.textContent = task.title || 'Scheduled Task';
      if (triggeredPriority) {
        triggeredPriority.textContent = (task.priority || 'medium').toUpperCase();
        triggeredPriority.className = `priority-pill ${task.priority || 'medium'}`;
      }
      if (triggeredSituation) {
        triggeredSituation.textContent = `Megnix AI is autonomously executing: ${task.situation || task.title}...`;
      }
      triggeredBanner.classList.remove('hidden');

      if (bannerDismissTimer) clearTimeout(bannerDismissTimer);
      bannerDismissTimer = setTimeout(() => {
        triggeredBanner.classList.add('hidden');
      }, 30000);
    }

    // ENSURE REAL CHAT SESSION IS READY (Resolves welcome-screen or 'default' session bug)
    let curSession = getSessionId();
    if (!curSession || curSession === 'default') {
      try {
        const newSessionId = await ipcInvoke("new_chat");
        if (newSessionId && String(newSessionId).trim()) {
          setSessionId(newSessionId);
          await loadSessionsFn();
        }
      } catch (err) {
        console.warn('[TASKS] Auto-creating session for scheduled task failed:', err);
      }
    }

    // Hide welcome screen if showing
    const welcomeScreen = document.getElementById('welcome-screen');
    if (welcomeScreen) welcomeScreen.style.display = 'none';
    const chatMessages = document.getElementById('chat-messages');
    if (chatMessages) chatMessages.style.display = 'flex';

    // Formulate Autonomous Instruction Prompt
    const situationContext = task.situation ? task.situation.trim() : 'Execute scheduled task and produce finished work report.';
    const loopNote = (task.recurrence && task.recurrence !== 'none') ? ` [Continuous Loop: ${task.recurrence}]` : '';

    const autoPrompt = `[AUTONOMOUS SCHEDULED TASK EXECUTION]\nTask: "${task.title}"${loopNote}\nScheduled Time: ${task.scheduled_time}\nPriority: ${(task.priority || 'medium').toUpperCase()}\nSituation Context / Instructions: ${situationContext}\n\nPlease autonomously perform the required actions or checks right now without asking for confirmation, and deliver a concise, structured Finished Work Report with clear bullet points.`;

    // Hook Turn Completion to Record Work Report and Advance Continuous Loops
    window.activeScheduledTaskCompletion = {
      taskId: task.id,
      callback: async (finalResponseText) => {
        const summary = (finalResponseText && finalResponseText.trim())
          ? finalResponseText.trim().substring(0, 400)
          : 'Task executed successfully by Megnix AI.';

        try {
          await ipcInvoke('record_scheduled_task_run', {
            taskId: task.id,
            taskTitle: task.title,
            status: 'success',
            report: summary,
            advanceRecurring: true
          });
          await loadTasks();
        } catch (err) {
          console.warn('[TASKS] Failed to record run history:', err);
        }

        // Hide In-Process Banner
        if (triggeredBanner) triggeredBanner.classList.add('hidden');

        // Show Finished Work Report Banner
        if (taskReportBanner && taskReportTitle && taskReportBody) {
          taskReportTitle.textContent = task.title;
          taskReportBody.textContent = summary;
          taskReportBanner.classList.remove('hidden');

          setTimeout(() => {
            taskReportBanner.classList.add('hidden');
          }, 20000);
        }
      }
    };

    // Auto-dispatch directly to chat
    const chatInputEl = document.getElementById('chat-input');
    if (chatInputEl) {
      chatInputEl.value = autoPrompt;
      await sendMessageFn();
    }
  }

  // Wire Sidebar Button
  if (tasksBtn) {
    tasksBtn.addEventListener('click', () => {
      if (tasksModal) {
        tasksModal.style.display = 'flex';
        if (taskTimeInput) {
          const defaultDate = new Date(Date.now() + 60 * 60 * 1000);
          taskTimeInput.value = toLocalDatetimeString(defaultDate);
        }
        loadTasks();
      }
    });
  }

  // Wire Modal Close
  if (tasksModalCloseBtn && tasksModal) {
    tasksModalCloseBtn.addEventListener('click', () => {
      tasksModal.style.display = 'none';
    });
  }

  if (tasksModal) {
    tasksModal.addEventListener('click', (e) => {
      if (e.target === tasksModal) {
        tasksModal.style.display = 'none';
      }
    });
  }

  // Wire New Task Form Toggle
  if (toggleNewTaskFormBtn && newTaskFormContainer) {
    toggleNewTaskFormBtn.addEventListener('click', () => {
      newTaskFormContainer.classList.toggle('hidden');
      if (!newTaskFormContainer.classList.contains('hidden') && taskTitleInput) {
        taskTitleInput.focus();
      }
    });
  }

  if (cancelNewTaskBtn && newTaskFormContainer) {
    cancelNewTaskBtn.addEventListener('click', () => {
      newTaskFormContainer.classList.add('hidden');
    });
  }

  // Quick Preset Chips
  document.querySelectorAll('.time-chip').forEach(chip => {
    chip.addEventListener('click', () => {
      const offset = chip.getAttribute('data-offset');
      let targetDate = new Date();

      if (offset === '15m') {
        targetDate = new Date(Date.now() + 15 * 60 * 1000);
      } else if (offset === '30m') {
        targetDate = new Date(Date.now() + 30 * 60 * 1000);
      } else if (offset === '1h') {
        targetDate = new Date(Date.now() + 60 * 60 * 1000);
      } else if (offset === '3h') {
        targetDate = new Date(Date.now() + 3 * 60 * 60 * 1000);
      } else if (offset === 'tomorrow-9am') {
        targetDate.setDate(targetDate.getDate() + 1);
        targetDate.setHours(9, 0, 0, 0);
      }

      if (taskTimeInput) {
        taskTimeInput.value = toLocalDatetimeString(targetDate);
      }
    });
  });

  // Save Task Form Submission
  if (saveNewTaskBtn) {
    saveNewTaskBtn.addEventListener('click', async () => {
      const title = (taskTitleInput ? taskTitleInput.value : '').trim();
      if (!title) {
        if (taskTitleInput) {
          taskTitleInput.focus();
          taskTitleInput.style.borderColor = '#ef4444';
          setTimeout(() => { taskTitleInput.style.borderColor = ''; }, 1500);
        }
        return;
      }

      let timeVal = taskTimeInput ? taskTimeInput.value : '';
      let scheduledTime;
      if (timeVal) {
        scheduledTime = new Date(timeVal).toISOString();
      } else {
        scheduledTime = new Date(Date.now() + 60 * 60 * 1000).toISOString();
      }

      const priority = taskPrioritySelect ? taskPrioritySelect.value : 'medium';
      const recurrence = taskRecurrenceSelect ? taskRecurrenceSelect.value : 'none';
      const situation = (taskSituationInput ? taskSituationInput.value : '').trim();

      try {
        await ipcInvoke('create_scheduled_task', {
          title,
          description: null,
          scheduledTime,
          priority,
          situation: situation || null,
          recurrence
        });

        // Reset form
        if (taskTitleInput) taskTitleInput.value = '';
        if (taskSituationInput) taskSituationInput.value = '';
        if (taskRecurrenceSelect) taskRecurrenceSelect.value = 'none';
        if (newTaskFormContainer) newTaskFormContainer.classList.add('hidden');

        await loadTasks();
      } catch (err) {
        console.error('[TASKS] Failed to create task:', err);
        alert('Failed to save task: ' + err);
      }
    });
  }

  // Filter Tabs
  document.querySelectorAll('.task-tab').forEach(tab => {
    tab.addEventListener('click', () => {
      document.querySelectorAll('.task-tab').forEach(t => t.classList.remove('active'));
      tab.classList.add('active');
      activeFilter = tab.getAttribute('data-filter') || 'pending';
      renderTasks();
    });
  });

  // Triggered Banner Dismiss Button
  if (triggeredDismissBtn && triggeredBanner) {
    triggeredDismissBtn.addEventListener('click', () => {
      triggeredBanner.classList.add('hidden');
    });
  }

  // Work Report Banner Close Button
  if (taskReportCloseBtn && taskReportBanner) {
    taskReportCloseBtn.addEventListener('click', () => {
      taskReportBanner.classList.add('hidden');
    });
  }

  // Listen for background updates & triggers from Tauri
  listen('scheduled-tasks-updated', () => {
    loadTasks();
  });

  listen('scheduled-task-triggered', (event) => {
    const payload = event && event.payload ? event.payload : event;
    handleTriggeredTask(payload);
  });

  // Initial load
  loadTasks();
}

