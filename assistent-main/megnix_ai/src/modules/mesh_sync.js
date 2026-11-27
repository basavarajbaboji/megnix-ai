/**
 * Mesh & Multi-Device Sync Settings
 * Handles P2P mesh node listing, workspace organization details, and device pairing challenges.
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

const showToast = (msg, type) => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  }
};

let pairingPollInterval = null;
let orgDetailsCache = null;
let orgDetailsCacheTime = 0;
let meshNodesCache = null;
let meshNodesCacheTime = 0;
const MESH_CACHE_TTL = 5000;

export async function loadOrganizationDetails(options = {}) {
  const orgNameEl = document.getElementById('org-name-display');
  const orgWorkspaceEl = document.getElementById('org-workspace-display');
  if (!orgNameEl || !orgWorkspaceEl) return;

  const force = options?.force === true;
  const now = Date.now();
  if (!force && orgDetailsCache && (now - orgDetailsCacheTime < MESH_CACHE_TTL)) {
    orgNameEl.textContent = orgDetailsCache.organization_name;
    orgWorkspaceEl.textContent = orgDetailsCache.workspace_id;
    return;
  }

  try {
    const details = await ipcInvoke('get_organization_details');
    orgDetailsCache = details;
    orgDetailsCacheTime = Date.now();
    orgNameEl.textContent = details.organization_name;
    orgWorkspaceEl.textContent = details.workspace_id;
  } catch (e) {
    console.error('[ORG] Failed to load organization details:', e);
  }
}

function renderMeshNodes(nodes) {
  const listEl = document.getElementById('mesh-nodes-list');
  if (!listEl) return;

  if (!Array.isArray(nodes) || nodes.length === 0) {
    listEl.innerHTML = `
      <div style="text-align: center; padding: 12px; color: var(--text-secondary); font-size: 13px;">
        No paired devices in this mesh workspace yet.
      </div>
    `;
    return;
  }

  listEl.innerHTML = nodes.map(node => {
    let icon = '💻';
    if (node.node_type.toLowerCase().includes('mobile') || node.node_type.toLowerCase().includes('phone')) {
      icon = '📱';
    } else if (node.node_type.toLowerCase().includes('server')) {
      icon = '🖥️';
    } else if (node.node_type.toLowerCase().includes('browser')) {
      icon = '🌐';
    }

    return `
      <div class="mesh-node-item" style="display: flex; align-items: center; justify-content: space-between; padding: 10px; background: var(--bg-secondary); border: 1px solid var(--border); border-radius: 6px; content-visibility: auto; contain-intrinsic-size: auto 48px;">
        <div style="display: flex; align-items: center; gap: 8px;">
          <span style="font-size: 18px;">${icon}</span>
          <div>
            <div style="font-size: 13px; font-weight: 600; color: var(--text-primary);">${escapeHtml(node.node_type)} Node</div>
            <div style="font-size: 11px; color: var(--text-secondary);">ID: ${escapeHtml(node.device_id.slice(0, 14))}...</div>
          </div>
        </div>
        <span class="service-badge" style="font-size: 10px; padding: 2px 6px; border-radius: 4px; background: rgba(255, 255, 255, 0.05); color: var(--text-secondary); font-weight: 600;">
          ${escapeHtml(node.last_seen_str)}
        </span>
      </div>
    `;
  }).join('');
}

export async function loadPairedMeshNodes(options = {}) {
  const listEl = document.getElementById('mesh-nodes-list');
  if (!listEl) return;

  const force = options?.force === true;
  const now = Date.now();
  if (!force && meshNodesCache && (now - meshNodesCacheTime < MESH_CACHE_TTL)) {
    renderMeshNodes(meshNodesCache);
    return;
  }

  try {
    const nodes = await ipcInvoke('get_paired_mesh_nodes');
    meshNodesCache = nodes;
    meshNodesCacheTime = Date.now();
    renderMeshNodes(nodes);
  } catch (e) {
    console.error('[ORG] Failed to load paired mesh nodes:', e);
    listEl.innerHTML = `<div style="color:var(--signal-danger); padding:10px;">Error loading nodes: ${escapeHtml(e.message)}</div>`;
  }
}

export async function pollPairingStatus() {
  const qrArea = document.getElementById('linkup-qr-area');
  const linkupBtn = document.getElementById('linkup-btn');
  if (!qrArea || !linkupBtn) return;

  try {
    const status = await ipcInvoke('get_pairing_status');
    console.log('[PAIRING] Current status:', status);

    if (status === 'Paired') {
      clearInterval(pairingPollInterval);
      pairingPollInterval = null;
      qrArea.classList.add('hidden');
      qrArea.style.display = 'none';
      linkupBtn.disabled = false;
      linkupBtn.innerHTML = `
        <svg viewBox="0 0 24 24" width="18" height="18" stroke="currentColor" stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;">
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"></path>
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"></path>
        </svg>
        <span>Link-Up Device</span>
      `;
      loadPairedMeshNodes();
      loadOrganizationDetails();
      showToast('Device linked successfully to your mesh workspace!');
    } else if (status === 'Stopped') {
      clearInterval(pairingPollInterval);
      pairingPollInterval = null;
      qrArea.classList.add('hidden');
      qrArea.style.display = 'none';
      linkupBtn.disabled = false;
      linkupBtn.innerHTML = `
        <svg viewBox="0 0 24 24" width="18" height="18" stroke="currentColor" stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;">
          <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"></path>
          <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"></path>
        </svg>
        <span>Link-Up Device</span>
      `;
      showToast('Pairing session expired or stopped.');
    } else if (status === 'WaitingForVerification') {
      linkupBtn.innerHTML = '⏳ Device Connected, Verifying...';
    }
  } catch (e) {
    console.error('[PAIRING] Polling status failed:', e);
  }
}

export async function startPairingSession() {
  const qrArea = document.getElementById('linkup-qr-area');
  const qrSvgContainer = document.getElementById('linkup-qr-svg');
  const linkupBtn = document.getElementById('linkup-btn');
  if (!qrArea || !qrSvgContainer || !linkupBtn) return;

  linkupBtn.disabled = true;
  linkupBtn.innerHTML = '⚡ Generating Challenge...';

  try {
    const response = await ipcInvoke('start_mesh_pairing');
    console.log('[PAIRING] Session started:', response);

    let cleanSvg = response.svg;
    const svgStart = cleanSvg.indexOf('<svg');
    if (svgStart !== -1) {
      cleanSvg = cleanSvg.substring(svgStart);
    }
    qrSvgContainer.innerHTML = cleanSvg;
    const svgEl = qrSvgContainer.querySelector('svg');
    if (svgEl) {
      svgEl.setAttribute('width', '100%');
      svgEl.setAttribute('height', '100%');
    }

    qrArea.classList.remove('hidden');
    qrArea.style.display = 'flex';
    linkupBtn.innerHTML = '⚡ Pairing Session Active';

    if (pairingPollInterval) clearInterval(pairingPollInterval);
    pairingPollInterval = setInterval(pollPairingStatus, 2500);

  } catch (e) {
    console.error('[PAIRING] Failed to start pairing:', e);
    linkupBtn.disabled = false;
    linkupBtn.innerHTML = `
      <svg viewBox="0 0 24 24" width="18" height="18" stroke="currentColor" stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round" style="vertical-align: middle;">
        <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"></path>
        <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"></path>
      </svg>
      <span>Link-Up Device</span>
    `;
    alert('Failed to start pairing session: ' + e.message);
  }
}

export function initMeshSync() {
  // Clean up polling interval if settings modal closes
  document.addEventListener('click', (e) => {
    const settingsBack = e.target.closest('#settings-back-btn');
    const modal = e.target.closest('#settings-modal');
    if (settingsBack || (modal && e.target === modal)) {
      if (pairingPollInterval) {
        clearInterval(pairingPollInterval);
        pairingPollInterval = null;
      }
    }
  });

  // Attach to window for global access
  window.loadOrganizationDetails = loadOrganizationDetails;
  window.loadPairedMeshNodes = loadPairedMeshNodes;
  window.startPairingSession = startPairingSession;
}
