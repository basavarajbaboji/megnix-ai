/**
 * Security, Permissions & Licensing Module
 * Controls autonomous/protected/adaptive permission modes, and license activation/verification in settings.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};
const invoke = (...args) => {
  const fn = window.__TAURI__?.core?.invoke || window.ipcInvoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[IPC] Tauri invoke is not available'));
};

const showToast = (msg, type) => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  }
};

export function updatePermissionUI(mode) {
  const zeroPermissionBtn = document.getElementById('zero-permission-btn');
  const permissionLayerBtn = document.getElementById('permission-layer-btn');
  const adaptiveTrustBtn = document.getElementById('adaptive-trust-btn');

  if (!zeroPermissionBtn || !permissionLayerBtn || !adaptiveTrustBtn) return;

  const zeroCheck = zeroPermissionBtn.querySelector('.check-icon');
  const layerCheck = permissionLayerBtn.querySelector('.check-icon');
  const adaptiveCheck = adaptiveTrustBtn.querySelector('.check-icon');

  // Reset all styles
  [zeroPermissionBtn, permissionLayerBtn, adaptiveTrustBtn].forEach(btn => {
    btn.classList.remove('active');
    btn.style.borderColor = 'rgba(255, 255, 255, 0.06)';
    btn.style.background = 'rgba(255, 255, 255, 0.02)';
    const chk = btn.querySelector('.check-icon');
    if (chk) chk.style.display = 'none';
  });

  if (mode === 'autonomous') {
    zeroPermissionBtn.classList.add('active');
    zeroPermissionBtn.style.borderColor = 'rgba(74, 222, 128, 0.4)';
    zeroPermissionBtn.style.background = 'rgba(74, 222, 128, 0.04)';
    if (zeroCheck) zeroCheck.style.display = 'block';
  } else if (mode === 'adaptive') {
    adaptiveTrustBtn.classList.add('active');
    adaptiveTrustBtn.style.borderColor = 'rgba(74, 222, 128, 0.4)';
    adaptiveTrustBtn.style.background = 'rgba(74, 222, 128, 0.04)';
    if (adaptiveCheck) adaptiveCheck.style.display = 'block';
  } else { // protected
    permissionLayerBtn.classList.add('active');
    permissionLayerBtn.style.borderColor = 'rgba(74, 222, 128, 0.4)';
    permissionLayerBtn.style.background = 'rgba(74, 222, 128, 0.04)';
    if (layerCheck) layerCheck.style.display = 'block';
  }
}

let securityModeCache = null;
let securityModeCacheTime = 0;
const PERM_CACHE_TTL = 5000;

export async function loadPermissionSettings(options = {}) {
  const force = options?.force === true;
  const now = Date.now();
  if (!force && securityModeCache && (now - securityModeCacheTime < PERM_CACHE_TTL)) {
    updatePermissionUI(securityModeCache);
    return;
  }
  try {
    const mode = await ipcInvoke('get_security_mode');
    securityModeCache = mode;
    securityModeCacheTime = Date.now();
    window.Security?.setCachedSecurityMode?.(mode);
    try { localStorage.setItem('megnix_security_mode', mode); } catch (_) {}
    updatePermissionUI(mode);
  } catch (e) {
    console.error('[Permissions] Failed to load settings:', e);
  }
}

export async function setPermissionMode(mode) {
  try {
    await ipcInvoke('set_security_mode', { mode });
    securityModeCache = mode;
    securityModeCacheTime = Date.now();
    window.Security?.setCachedSecurityMode?.(mode);
    try { localStorage.setItem('megnix_security_mode', mode); } catch (_) {}
    updatePermissionUI(mode);
    let toastMsg = 'Protected Mode enabled';
    if (mode === 'autonomous') toastMsg = 'Autonomous Mode enabled';
    if (mode === 'adaptive') toastMsg = 'Adaptive Trust Engine enabled';
    showToast(toastMsg);
  } catch (e) {
    console.error('[Permissions] Failed to save setting:', e);
    showToast('Failed to save permission setting');
  }
}

let licenseStatusCache = null;
let licenseStatusCacheTime = 0;

export async function loadSettingsLicenseStatus(options = {}) {
  const statusEl = document.getElementById('settings-license-status');
  const keyInput = document.getElementById('settings-key-input');
  const reasonGroup = document.getElementById('settings-license-reason-group');
  const reasonEl = document.getElementById('settings-license-reason');
  const reasonTitle = document.getElementById('settings-license-reason-title');

  if (!statusEl) return;

  const force = options?.force === true;
  const now = Date.now();

  try {
    let details;
    if (!force && licenseStatusCache && (now - licenseStatusCacheTime < PERM_CACHE_TTL)) {
      details = licenseStatusCache;
    } else {
      details = await invoke('check_activation_status');
      licenseStatusCache = details;
      licenseStatusCacheTime = Date.now();
    }
    const state = details.state;
    const reason = details.reason;

    let displayText = state;
    if (state === 'Missing') {
      displayText = 'Free (Local Tier)';
    } else if (state === 'HardBanned') {
      displayText = 'Banned';
    } else if (state === 'Suspended') {
      displayText = 'Temporarily Blocked';
    }
    statusEl.textContent = displayText;

    if (state === 'Active' || state === 'Missing') {
      statusEl.style.background = 'rgba(46, 160, 67, 0.15)';
      statusEl.style.color = '#3fb950';
      statusEl.style.border = '1px solid rgba(46, 160, 67, 0.3)';
    } else if (state === 'Quarantined' || state === 'Suspended') {
      statusEl.style.background = 'rgba(255, 153, 0, 0.15)';
      statusEl.style.color = '#ff9900';
      statusEl.style.border = '1px solid rgba(255, 153, 0, 0.3)';
    } else {
      statusEl.style.background = 'rgba(248, 81, 73, 0.15)';
      statusEl.style.color = '#f85149';
      statusEl.style.border = '1px solid rgba(248, 81, 73, 0.3)';
    }

    if (state === 'Active' || state === 'Quarantined') {
      if (keyInput) {
        keyInput.placeholder = "License active";
        keyInput.disabled = true;
        keyInput.value = "";
      }
    } else {
      if (keyInput) {
        keyInput.placeholder = "MEGNIX-PRO-XXXXX (Press Enter to activate)";
        keyInput.disabled = false;
      }
    }

    if (reasonGroup && reasonEl && reasonTitle) {
      if (reason && reason.trim().length > 0) {
        reasonEl.textContent = reason;
        if (state === 'HardBanned') {
          reasonTitle.textContent = 'Ban Reason:';
          reasonGroup.style.background = 'rgba(248, 81, 73, 0.08)';
          reasonGroup.style.border = '1px solid rgba(248, 81, 73, 0.15)';
          reasonTitle.style.color = '#f85149';
        } else if (state === 'Suspended') {
          reasonTitle.textContent = 'Block Reason:';
          reasonGroup.style.background = 'rgba(255, 153, 0, 0.08)';
          reasonGroup.style.border = '1px solid rgba(255, 153, 0, 0.15)';
          reasonTitle.style.color = '#ff9900';
        } else if (state === 'Quarantined') {
          reasonTitle.textContent = 'Quarantine Reason:';
          reasonGroup.style.background = 'rgba(255, 153, 0, 0.08)';
          reasonGroup.style.border = '1px solid rgba(255, 153, 0, 0.15)';
          reasonTitle.style.color = '#ff9900';
        } else {
          reasonTitle.textContent = 'Reason:';
          reasonGroup.style.background = 'rgba(248, 81, 73, 0.08)';
          reasonGroup.style.border = '1px solid rgba(248, 81, 73, 0.15)';
          reasonTitle.style.color = '#f85149';
        }
        reasonGroup.style.display = 'flex';
      } else {
        reasonGroup.style.display = 'none';
      }
    }
  } catch (e) {
    console.error("Failed to load settings license status:", e);
  }
}

export function initSettingsLicensing() {
  const purchaseBtn = document.getElementById('settings-purchase-btn');
  const keyInput = document.getElementById('settings-key-input');
  const errorEl = document.getElementById('settings-license-error');

  if (keyInput) {
    keyInput.onkeydown = async (e) => {
      if (e.key === 'Enter') {
        const key = keyInput.value.trim();
        if (!key) return;

        keyInput.disabled = true;
        keyInput.value = '';
        keyInput.placeholder = 'Verifying key...';
        if (errorEl) errorEl.style.display = 'none';

        try {
          await invoke('activate_license', { licenseKey: key });
          await loadSettingsLicenseStatus();
          alert("Megnix AI Pro activated successfully!");
        } catch (err) {
          if (errorEl) {
            errorEl.textContent = err;
            errorEl.style.display = 'block';
          }
        } finally {
          keyInput.disabled = false;
          keyInput.placeholder = 'MEGNIX-PRO-XXXXX';
        }
      }
    };
  }

  if (purchaseBtn) {
    purchaseBtn.onclick = async () => {
      showToast('Local testing tier runs free on-device. To test the self-hosted licensing server, run `assistent-main/license-server` locally.');
    };
  }
}

export function initPermissionsAndLicensing() {
  const zeroPermissionBtn = document.getElementById('zero-permission-btn');
  const permissionLayerBtn = document.getElementById('permission-layer-btn');
  const adaptiveTrustBtn = document.getElementById('adaptive-trust-btn');

  if (zeroPermissionBtn) zeroPermissionBtn.onclick = () => setPermissionMode('autonomous');
  if (permissionLayerBtn) permissionLayerBtn.onclick = () => setPermissionMode('protected');
  if (adaptiveTrustBtn) adaptiveTrustBtn.onclick = () => setPermissionMode('adaptive');

  const permissionsSubmenu = document.getElementById('permissions-submenu');
  if (permissionsSubmenu) {
    const observer = new MutationObserver(() => {
      if (permissionsSubmenu.classList.contains('active')) {
        loadPermissionSettings();
      }
    });
    observer.observe(permissionsSubmenu, { attributes: true, attributeFilter: ['class'] });
  }

  // Bind to window for global access
  window.loadPermissionSettings = loadPermissionSettings;
  window.loadSettingsLicenseStatus = loadSettingsLicenseStatus;
  window.initSettingsLicensing = initSettingsLicensing;

  initLegalDocumentReader();
}

export function initLegalDocumentReader() {
  const aboutBtn = document.querySelector('.settings-item[data-section="about"]');
  const aboutSubmenu = document.getElementById('about-submenu');
  
  if (aboutBtn && aboutSubmenu) {
    aboutBtn.addEventListener('click', () => {
      aboutSubmenu.classList.add('active');
    });
    
    const backBtn = aboutSubmenu.querySelector('.submenu-back-btn');
    if (backBtn) {
      backBtn.addEventListener('click', () => {
        aboutSubmenu.classList.remove('active');
      });
    }
  }

  const readerModal = document.getElementById('legal-reader-modal');
  const readerIframe = document.getElementById('legal-reader-iframe');
  const readerTitle = document.getElementById('legal-reader-title');
  const readerClose = document.getElementById('legal-reader-close');

  const openDocument = (url, title) => {
    if (readerIframe && readerTitle && readerModal) {
      readerTitle.textContent = title;
      readerIframe.src = url;
      readerModal.style.display = 'flex';
    }
  };

  const closeDocument = () => {
    if (readerModal && readerIframe) {
      readerModal.style.display = 'none';
      readerIframe.src = 'about:blank';
    }
  };

  if (readerClose) {
    readerClose.addEventListener('click', closeDocument);
  }
  if (readerModal) {
    readerModal.addEventListener('click', (e) => {
      if (e.target === readerModal) closeDocument();
    });
  }

  if (readerIframe) {
    readerIframe.addEventListener('load', () => {
      try {
        const doc = readerIframe.contentDocument || readerIframe.contentWindow?.document;
        if (doc) {
          const backBtn = doc.querySelector('.back-btn');
          if (backBtn) {
            backBtn.addEventListener('click', (e) => {
              e.preventDefault();
              closeDocument();
            });
          }
        }
      } catch (_) {}
    });
  }

  document.querySelectorAll('.legal-doc-btn').forEach(btn => {
    btn.addEventListener('click', () => {
      const url = btn.getAttribute('data-url');
      const title = btn.querySelector('span')?.textContent || 'Document';
      openDocument(url, title);
    });
  });

  document.querySelectorAll('.consent-legal-link').forEach(link => {
    link.addEventListener('click', (e) => {
      e.preventDefault();
      const url = link.getAttribute('data-url');
      const title = link.textContent || 'Document';
      openDocument(url, title);
    });
  });
}
