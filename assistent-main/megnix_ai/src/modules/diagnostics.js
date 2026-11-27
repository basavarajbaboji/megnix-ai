/**
 * System Health & Diagnostics Module
 * Handles self-healing checks, component status dots, healing log viewer,
 * and knowledge graph topology diagnostics with in-memory TTL caching.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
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

export function formatRelativeTime(date) {
  const diff = Date.now() - date.getTime();
  const seconds = Math.floor(diff / 1000);
  if (seconds < 60) return 'just now';
  const minutes = Math.floor(seconds / 1000);
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  return date.toLocaleDateString();
}

export function updateHealthDot(id, status) {
  const dot = document.getElementById(id);
  if (!dot) return;
  dot.className = `health-dot ${(status || '').toLowerCase()}`;
}

// In-memory cache to eliminate IPC lag on rapid tab switches
const DIAG_CACHE_TTL = 4500;
let healthCache = null;
let healthCacheTime = 0;
let isHealthLoading = false;

let healingLogsCache = null;
let healingLogsCacheTime = 0;
let isLogsLoading = false;

let graphStatsCache = null;
let graphStatsCacheTime = 0;
let isGraphLoading = false;

function applyHealthData(health) {
  if (!health) return;
  updateHealthDot('health-db', health.database);
  updateHealthDot('health-models', health.modelRegistry);
  updateHealthDot('health-resilience', health.providerResilience);
  updateHealthDot('health-storage', health.storage);

  const lastUpdateEl = document.getElementById('health-last-update');
  if (lastUpdateEl && health.lastUpdate) {
    lastUpdateEl.textContent = `Last updated: ${new Date(health.lastUpdate).toLocaleTimeString()}`;
  }
}

export async function loadSystemHealth(options = {}) {
  const force = options?.force === true;
  const now = Date.now();

  if (!force && healthCache && (now - healthCacheTime < DIAG_CACHE_TTL)) {
    applyHealthData(healthCache);
    return;
  }
  if (isHealthLoading) return;
  isHealthLoading = true;

  try {
    const health = await ipcInvoke('get_system_health');
    healthCache = health;
    healthCacheTime = Date.now();
    applyHealthData(health);
  } catch (e) {
    console.error('Failed to load system health:', e);
  } finally {
    isHealthLoading = false;
  }
}

function applyHealingLogs(logs) {
  const healingLogsContainer = document.getElementById('healing-logs');
  if (!healingLogsContainer) return;

  if (!Array.isArray(logs) || logs.length === 0) {
    healingLogsContainer.innerHTML = '<div class="no-logs">No automated repairs recorded yet.</div>';
    return;
  }

  healingLogsContainer.innerHTML = logs.map(event => `
    <div class="healing-event">
      <div class="event-header">
        <span class="event-component">${escapeHtml(event.component)}</span>
        <span class="event-time">${formatRelativeTime(new Date(event.timestamp))}</span>
      </div>
      <div class="event-action">${escapeHtml(event.action)}</div>
      <div class="event-details">${escapeHtml(event.details)}</div>
    </div>
  `).join('');
}

export async function loadHealingLogs(options = {}) {
  const healingLogsContainer = document.getElementById('healing-logs');
  if (!healingLogsContainer) return;

  const force = options?.force === true;
  const now = Date.now();

  if (!force && healingLogsCache && (now - healingLogsCacheTime < DIAG_CACHE_TTL)) {
    applyHealingLogs(healingLogsCache);
    return;
  }
  if (isLogsLoading) return;
  isLogsLoading = true;

  try {
    const logs = await ipcInvoke('get_healing_logs');
    healingLogsCache = logs;
    healingLogsCacheTime = Date.now();
    applyHealingLogs(logs);
  } catch (e) {
    console.error('Failed to load healing logs:', e);
  } finally {
    isLogsLoading = false;
  }
}

function applyGraphDiagnostics(stats) {
  const entityCountEl = document.getElementById('graph-entities-count');
  const relationCountEl = document.getElementById('graph-relations-count');
  const densityEl = document.getElementById('graph-density');
  const provenanceListEl = document.getElementById('provenance-stats');
  const topReinforcedEl = document.getElementById('top-reinforced');

  if (!entityCountEl || !provenanceListEl) return;

  entityCountEl.textContent = Number(stats.entityCount || 0).toLocaleString();
  relationCountEl.textContent = Number(stats.relationshipCount || 0).toLocaleString();
  densityEl.textContent = ((Number(stats.graphDensity || 0)) * 100).toFixed(2) + '%';

  // Top reinforced
  if (Array.isArray(stats.reinforcedEntities) && stats.reinforcedEntities.length > 0) {
    topReinforcedEl.innerHTML = stats.reinforcedEntities
      .slice(0, 5)
      .map(e => `<span class="prov-count" style="margin-right: 4px;">${escapeHtml(e.name)} (${e.count})</span>`)
      .join(' ');
  } else {
    topReinforcedEl.textContent = 'None yet';
  }

  // Provenance List
  if (stats.provenance && Object.keys(stats.provenance).length > 0) {
    provenanceListEl.innerHTML = Object.entries(stats.provenance)
      .sort((a, b) => b[1] - a[1])
      .map(([sessionId, count]) => `
        <div class="provenance-item">
          <span class="prov-session" title="${escapeHtml(sessionId)}">${sessionId === 'null' || sessionId === null ? 'Legacy / Unknown' : escapeHtml(sessionId)}</span>
          <span class="prov-count">${count} entities</span>
        </div>
      `).join('');
  } else {
    provenanceListEl.innerHTML = '<div class="no-providers-msg">No session lineage found</div>';
  }
}

export async function loadGraphDiagnostics(options = {}) {
  const provenanceListEl = document.getElementById('provenance-stats');
  if (!provenanceListEl) return;

  const force = options?.force === true;
  const now = Date.now();

  if (!force && graphStatsCache && (now - graphStatsCacheTime < DIAG_CACHE_TTL)) {
    applyGraphDiagnostics(graphStatsCache);
    return;
  }
  if (isGraphLoading) return;
  isGraphLoading = true;

  if (!graphStatsCache) {
    provenanceListEl.innerHTML = '<div class="no-providers-msg">⚡ Running topological scan...</div>';
  }

  try {
    const stats = await ipcInvoke('get_graph_diagnostics');
    graphStatsCache = stats;
    graphStatsCacheTime = Date.now();
    applyGraphDiagnostics(stats);
  } catch (e) {
    console.error('[KNOWLEDGE] Diagnostics failed:', e);
    provenanceListEl.innerHTML = `<div class="no-providers-msg" style="color:var(--signal-danger)">Failed to load diagnostics: ${escapeHtml(e.message)}</div>`;
  } finally {
    isGraphLoading = false;
  }
}

export function updateTelemetryHud(data) {
  if (!data) return;
  const cpuVal = document.getElementById('hud-cpu-val');
  const cpuDot = document.getElementById('hud-cpu-dot');
  const ramVal = document.getElementById('hud-ram-val');
  const ramDot = document.getElementById('hud-ram-dot');
  const engineVal = document.getElementById('hud-engine-val');

  const cpu = typeof data.cpu_usage === 'number' ? data.cpu_usage : (typeof data.cpu_utilization === 'number' ? data.cpu_utilization : null);
  if (cpuVal && cpu !== null) {
    cpuVal.textContent = `${cpu.toFixed(1)}%`;
    if (cpuDot) {
      cpuDot.className = 'hud-dot ' + (cpu > 80 ? 'danger' : cpu > 50 ? 'warning' : 'active');
    }
  }

  const ramBytes = typeof data.used_memory === 'number' ? data.used_memory : (typeof data.ram_used_bytes === 'number' ? data.ram_used_bytes : null);
  if (ramVal && ramBytes !== null) {
    const ramMB = ramBytes / (1024 * 1024);
    if (ramMB >= 1024) {
      ramVal.textContent = `${(ramMB / 1024).toFixed(1)} GB`;
    } else {
      ramVal.textContent = `${Math.round(ramMB)} MB`;
    }
    if (ramDot) ramDot.className = 'hud-dot active';
  }

  if (engineVal && data.engine) {
    engineVal.textContent = data.engine;
  }
}

export function initDiagnostics() {
  const refreshHealthBtn = document.getElementById('refresh-health-btn');
  if (refreshHealthBtn) {
    refreshHealthBtn.addEventListener('click', () => {
      loadSystemHealth({ force: true });
      loadHealingLogs({ force: true });
    });
  }

  const refreshDiagBtn = document.getElementById('refresh-diagnostics-btn');
  if (refreshDiagBtn) {
    refreshDiagBtn.onclick = () => loadGraphDiagnostics({ force: true });
  }

  // Phase 4C: DirectML & System Telemetry HUD auto-sync
  ipcInvoke('get_system_telemetry')
    .then(updateTelemetryHud)
    .catch(() => {});

  const listenFn = window.__TAURI__?.event?.listen || (typeof window.listen === 'function' ? window.listen : null);
  if (listenFn) {
    listenFn('megnix://event', (ev) => {
      try {
        const payload = ev?.payload;
        const eventData = payload?.event_data || payload;
        if (eventData?.type === 'system_telemetry' && eventData?.payload) {
          updateTelemetryHud(eventData.payload);
        }
      } catch (err) {}
    });
  }

  // Bind to window for global access
  window.loadSystemHealth = loadSystemHealth;
  window.loadHealingLogs = loadHealingLogs;
  window.loadGraphDiagnostics = loadGraphDiagnostics;
  window.updateTelemetryHud = updateTelemetryHud;
}
