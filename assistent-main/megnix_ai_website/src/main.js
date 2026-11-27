import { SITE } from './config/site';

/* --- 1. Global Setup & Init --- */
document.addEventListener('DOMContentLoaded', () => {
  initTheme();
  initNavbar();
  initFooter();
  initCookieBanner();
  initMouseGrid();
  initKeyboardShortcuts();
  initSearchPalette();

  // Page-specific initializers based on pathname
  const path = window.location.pathname;
  const isLanding = path === '/' || path === '' || path === '/index.html' || (path.endsWith('/index.html') && !path.includes('/docs/') && !path.includes('/download/') && !path.includes('/architecture/') && !path.includes('/changelog/') && !path.includes('/legal/'));

  if (isLanding) {
    initLandingMockup();
  } else if (path.includes('/docs/')) {
    initDocsCenter();
  } else if (path.includes('/download/')) {
    initDownloadsPage();
  } else if (path.includes('/architecture/')) {
    initArchitecturePage();
  } else if (path.includes('/changelog/')) {
    initChangelogPage();
  } else if (path.includes('/legal/')) {
    initLegalCenter();
  }
});

/* --- 2. Theme Controller (Light/Dark) --- */
function initTheme() {
  const themeToggle = document.getElementById('theme-toggle');
  const storedTheme = localStorage.getItem('theme') || 'light';
  
  document.documentElement.setAttribute('data-theme', storedTheme);
  updateThemeIcon(storedTheme);

  if (themeToggle) {
    themeToggle.addEventListener('click', () => {
      const currentTheme = document.documentElement.getAttribute('data-theme');
      const newTheme = currentTheme === 'dark' ? 'light' : 'dark';
      
      document.documentElement.setAttribute('data-theme', newTheme);
      localStorage.setItem('theme', newTheme);
      updateThemeIcon(newTheme);
    });
  }
}

function updateThemeIcon(theme) {
  const themeToggle = document.getElementById('theme-toggle');
  if (!themeToggle) return;
  
  if (theme === 'dark') {
    themeToggle.innerHTML = `
      <svg viewBox="0 0 24 24" width="20" height="20" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
        <circle cx="12" cy="12" r="5"></circle>
        <line x1="12" y1="1" x2="12" y2="3"></line>
        <line x1="12" y1="21" x2="12" y2="23"></line>
        <line x1="4.22" y1="4.22" x2="5.64" y2="5.64"></line>
        <line x1="18.36" y1="18.36" x2="19.78" y2="19.78"></line>
        <line x1="1" y1="12" x2="3" y2="12"></line>
        <line x1="21" y1="12" x2="23" y2="12"></line>
        <line x1="4.22" y1="19.78" x2="5.64" y2="18.36"></line>
        <line x1="18.36" y1="5.64" x2="19.78" y2="4.22"></line>
      </svg>
    `;
  } else {
    themeToggle.innerHTML = `
      <svg viewBox="0 0 24 24" width="20" height="20" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round">
        <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"></path>
      </svg>
    `;
  }
}

/* --- 3. Global Navigation Navbar/Footer Bindings --- */
function initNavbar() {
  const path = window.location.pathname;
  const navLinks = document.querySelectorAll('.nav-link');
  
  navLinks.forEach(link => {
    const href = link.getAttribute('href');
    const isLinkLanding = href === '/' && (path === '/' || path === '/index.html' || (path.endsWith('/index.html') && !path.includes('/docs/') && !path.includes('/download/') && !path.includes('/architecture/') && !path.includes('/changelog/') && !path.includes('/legal/')));
    if (isLinkLanding) {
      link.classList.add('active');
    } else if (href !== '/' && path.includes(href)) {
      link.classList.add('active');
    } else {
      link.classList.remove('active');
    }
  });

  // Display version tag
  const verBadge = document.getElementById('navbar-version');
  if (verBadge) {
    verBadge.querySelector('span:last-child').textContent = SITE.version;
  }
}

function initFooter() {
  const copyrightEl = document.getElementById('footer-copyright');
  if (copyrightEl) {
    copyrightEl.textContent = SITE.copyright;
  }
}

/* --- 4. Cookie / Privacy banner --- */
function initCookieBanner() {
  const banner = document.getElementById('cookie-banner');
  const acceptBtn = document.getElementById('btn-cookie-accept');
  
  if (!banner || !acceptBtn) return;
  
  const accepted = localStorage.getItem('cookie-accepted');
  if (!accepted) {
    setTimeout(() => {
      banner.classList.add('show');
    }, 1500);
  }

  acceptBtn.addEventListener('click', () => {
    localStorage.setItem('cookie-accepted', 'true');
    banner.classList.remove('show');
  });
}

/* --- 5. Mouse-Tracking Grid overlay --- */
function initMouseGrid() {
  const grid = document.querySelector('.blueprint-grid');
  if (!grid) return;

  document.body.addEventListener('mousemove', (e) => {
    const rect = grid.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    grid.style.setProperty('--mouse-x', `${x}px`);
    grid.style.setProperty('--mouse-y', `${y}px`);
  });
}

/* --- 6. Keyboard Shortcuts Overlay --- */
function initKeyboardShortcuts() {
  const overlay = document.getElementById('shortcuts-overlay');
  if (!overlay) return;

  window.addEventListener('keydown', (e) => {
    // Press '?' to toggle shortcuts modal
    if (e.key === '?' && e.target.tagName !== 'INPUT' && e.target.tagName !== 'TEXTAREA') {
      overlay.classList.toggle('show');
    }
    // Escape to close
    if (e.key === 'Escape') {
      overlay.classList.remove('show');
    }
  });

  overlay.addEventListener('click', (e) => {
    if (e.target === overlay) {
      overlay.classList.remove('show');
    }
  });
}

/* --- 7. Search Command Palette (Ctrl + K) --- */
let searchIndex = null;
let selectedIndex = 0;

function initSearchPalette() {
  const modal = document.getElementById('search-modal');
  const input = document.getElementById('search-input');
  const resultsContainer = document.getElementById('search-results');
  const triggerBtn = document.getElementById('btn-search-trigger');

  if (!modal || !input) return;

  // Toggle modal on trigger click
  if (triggerBtn) {
    triggerBtn.addEventListener('click', () => toggleSearch(true));
  }

  // Open modal on Ctrl+K or /
  window.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === 'k') {
      e.preventDefault();
      toggleSearch(true);
    }
    if (e.key === '/' && e.target.tagName !== 'INPUT' && e.target.tagName !== 'TEXTAREA') {
      e.preventDefault();
      toggleSearch(true);
    }
    if (e.key === 'Escape') {
      toggleSearch(false);
    }
  });

  modal.addEventListener('click', (e) => {
    if (e.target === modal) {
      toggleSearch(false);
    }
  });

  input.addEventListener('keydown', (e) => {
    const items = resultsContainer.querySelectorAll('.search-result-item');
    if (items.length === 0) return;

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      selectedIndex = (selectedIndex + 1) % items.length;
      updateSelectedResult(items);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      selectedIndex = (selectedIndex - 1 + items.length) % items.length;
      updateSelectedResult(items);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const selectedLink = items[selectedIndex]?.querySelector('a');
      if (selectedLink) {
        selectedLink.click();
      }
    }
  });

  function updateSelectedResult(items) {
    items.forEach((item, idx) => {
      if (idx === selectedIndex) {
        item.classList.add('selected');
        item.scrollIntoView({ block: 'nearest' });
      } else {
        item.classList.remove('selected');
      }
    });
  }

  input.addEventListener('input', async (e) => {
    const query = e.target.value.toLowerCase().trim();
    if (!query) {
      resultsContainer.innerHTML = '';
      selectedIndex = 0;
      return;
    }

    if (!searchIndex) {
      try {
        const response = await fetch('/search-index.json');
        searchIndex = await response.json();
      } catch (err) {
        console.error('Failed to load search index', err);
        return;
      }
    }

    // Filter index
    const matches = searchIndex.filter(item => 
      item.title.toLowerCase().includes(query) ||
      item.content.toLowerCase().includes(query) ||
      item.category.toLowerCase().includes(query)
    ).slice(0, 8);

    selectedIndex = 0;
    renderSearchResults(matches);
  });
}

function toggleSearch(show) {
  const modal = document.getElementById('search-modal');
  const input = document.getElementById('search-input');
  if (!modal || !input) return;

  if (show) {
    modal.classList.add('show');
    input.value = '';
    selectedIndex = 0;
    const resultsContainer = document.getElementById('search-results');
    if (resultsContainer) resultsContainer.innerHTML = '';
    setTimeout(() => input.focus(), 50);
  } else {
    modal.classList.remove('show');
  }
}

function renderSearchResults(matches) {
  const container = document.getElementById('search-results');
  if (!container) return;

  if (matches.length === 0) {
    container.innerHTML = `<li class="search-result-item" style="padding: 16px; font-size: 0.88rem; color: var(--text-light);">No results found</li>`;
    return;
  }

  container.innerHTML = matches.map((match, idx) => `
    <li class="search-result-item ${idx === 0 ? 'selected' : ''}">
      <a href="${match.url}" class="search-result-link">
        <span class="search-result-title">${match.category} &rarr; ${match.title}</span>
        <span class="search-result-snippet">${match.snippet}...</span>
      </a>
    </li>
  `).join('');
}

/* --- 8. Landing Page Live Mockup Simulator --- */
function initLandingMockup() {
  const lines = document.querySelectorAll('.mockup-line');
  if (lines.length === 0) return;

  let currentLine = 0;
  
  function runLoop() {
    lines.forEach(l => {
      l.style.opacity = 0;
      l.classList.remove('active');
    });

    currentLine = 0;
    showNextLine();
  }

  function showNextLine() {
    if (currentLine >= lines.length) {
      setTimeout(runLoop, 4000); // Wait 4 seconds before looping
      return;
    }

    const l = lines[currentLine];
    l.style.opacity = 1;
    l.classList.add('active');

    currentLine++;
    
    // Simulate natural typing/processing pauses
    const delay = parseInt(l.getAttribute('data-delay') || '1000', 10);
    setTimeout(showNextLine, delay);
  }

  runLoop();
}

/* --- 9. Documentation Center Controller --- */
async function initDocsCenter() {
  const contentBody = document.getElementById('docs-markdown-body');
  const itemBtns = document.querySelectorAll('.sidebar-item-btn');
  
  if (!contentBody || itemBtns.length === 0) return;

  // Resolve active page from query parameter
  const urlParams = new URLSearchParams(window.location.search);
  let activePage = urlParams.get('page') || 'getting-started';

  // Load and mount the page
  await loadHtmlContent(contentBody, `/content/en/docs/${activePage}.html`, itemBtns, activePage);

  // Set click bindings
  itemBtns.forEach(btn => {
    btn.addEventListener('click', async () => {
      const targetPage = btn.getAttribute('data-page');
      if (targetPage === activePage) return;

      // Update URL without full refresh
      const url = new URL(window.location);
      url.searchParams.set('page', targetPage);
      window.history.pushState({}, '', url);

      activePage = targetPage;

      // Wrap in View Transition if supported
      if (document.startViewTransition) {
        document.startViewTransition(() => {
          return loadHtmlContent(contentBody, `/content/en/docs/${targetPage}.html`, itemBtns, targetPage);
        });
      } else {
        await loadHtmlContent(contentBody, `/content/en/docs/${targetPage}.html`, itemBtns, targetPage);
      }
    });
  });

  // Support browser history back/forward navigation
  window.addEventListener('popstate', () => {
    const freshParams = new URLSearchParams(window.location.search);
    const freshPage = freshParams.get('page') || 'getting-started';
    activePage = freshPage;
    loadHtmlContent(contentBody, `/content/en/docs/${freshPage}.html`, itemBtns, freshPage);
  });
}

/* --- 10. Legal Center Controller --- */
async function initLegalCenter() {
  const contentBody = document.getElementById('legal-markdown-body');
  const itemBtns = document.querySelectorAll('.sidebar-item-btn');
  
  if (!contentBody || itemBtns.length === 0) return;

  // Resolve active document from query param
  const urlParams = new URLSearchParams(window.location.search);
  let activeDoc = urlParams.get('doc') || 'privacy';

  await loadHtmlContent(contentBody, `/content/en/legal/${activeDoc}.html`, itemBtns, activeDoc);

  itemBtns.forEach(btn => {
    btn.addEventListener('click', async () => {
      const targetDoc = btn.getAttribute('data-doc');
      if (targetDoc === activeDoc) return;

      const url = new URL(window.location);
      url.searchParams.set('doc', targetDoc);
      window.history.pushState({}, '', url);

      activeDoc = targetDoc;

      if (document.startViewTransition) {
        document.startViewTransition(() => {
          return loadHtmlContent(contentBody, `/content/en/legal/${targetDoc}.html`, itemBtns, targetDoc);
        });
      } else {
        await loadHtmlContent(contentBody, `/content/en/legal/${targetDoc}.html`, itemBtns, targetDoc);
      }
    });
  });

  window.addEventListener('popstate', () => {
    const freshParams = new URLSearchParams(window.location.search);
    const freshDoc = freshParams.get('doc') || 'privacy';
    activeDoc = freshDoc;
    loadHtmlContent(contentBody, `/content/en/legal/${freshDoc}.html`, itemBtns, freshDoc);
  });
}

/* Helper to load HTML page content directly, and highlight active sidebar */
async function loadHtmlContent(targetContainer, fetchUrl, sidebarButtons, activeKey) {
  // Update sidebar active buttons
  sidebarButtons.forEach(btn => {
    if (btn.getAttribute('data-page') === activeKey || btn.getAttribute('data-doc') === activeKey) {
      btn.classList.add('active');
    } else {
      btn.classList.remove('active');
    }
  });

  // Render loading skeleton
  targetContainer.innerHTML = `
    <div class="skeleton-title"></div>
    <div class="skeleton-line"></div>
    <div class="skeleton-line"></div>
    <div class="skeleton-line short"></div>
    <div style="margin-top: 32px;" class="skeleton-line"></div>
    <div class="skeleton-line short"></div>
  `;

  try {
    const response = await fetch(fetchUrl);
    if (!response.ok) throw new Error('HTML file not found');
    const htmlText = await response.text();
    
    targetContainer.innerHTML = htmlText;
    
    // Add copy-code buttons to code blocks
    setupCodeBlockWrappers(targetContainer);
  } catch (err) {
    targetContainer.innerHTML = `<div class="markdown-body"><h1>Error Loading Document</h1><p>We are sorry, but the requested page could not be loaded. Please ensure the link is correct or try again later.</p></div>`;
  }
}

function setupCodeBlockWrappers(container) {
  const preElements = container.querySelectorAll('pre');
  preElements.forEach(pre => {
    const code = pre.querySelector('code');
    if (!code) return;

    // Extract language label
    const classes = code.className.split(' ');
    const langClass = classes.find(c => c.startsWith('language-'));
    const lang = langClass ? langClass.replace('language-', '') : 'text';

    // Wrap pre element
    const wrapper = document.createElement('div');
    wrapper.className = 'code-block-wrapper';
    pre.parentNode.insertBefore(wrapper, pre);
    
    const header = document.createElement('div');
    header.className = 'code-block-header';
    header.innerHTML = `
      <span class="code-lang-label">${lang}</span>
      <button class="btn-copy-code">
        <svg viewBox="0 0 24 24" width="12" height="12" stroke="currentColor" stroke-width="2.5" fill="none" stroke-linecap="round" stroke-linejoin="round">
          <rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect>
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
        </svg>
        <span>Copy</span>
      </button>
    `;
    
    wrapper.appendChild(header);
    wrapper.appendChild(pre);

    const copyBtn = header.querySelector('.btn-copy-code');
    copyBtn.addEventListener('click', () => {
      navigator.clipboard.writeText(code.innerText).then(() => {
        copyBtn.querySelector('span').textContent = 'Copied';
        setTimeout(() => {
          copyBtn.querySelector('span').textContent = 'Copy';
        }, 2000);
      });
    });
  });
}


/* --- 11. Downloads & Dynamic Hardware Calculator --- */
function initDownloadsPage() {
  const cpuSelect = document.getElementById('calc-cpu');
  const ramSelect = document.getElementById('calc-ram');
  const gpuSelect = document.getElementById('calc-gpu');
  const vramSelect = document.getElementById('calc-vram');

  if (!cpuSelect || !ramSelect || !gpuSelect || !vramSelect) return;

  // Architecture Switcher Logic
  const btnArch64 = document.getElementById('btn-arch-64');
  const btnArch32 = document.getElementById('btn-arch-32');
  
  const exeMeta = document.getElementById('exe-meta-text');
  const msiMeta = document.getElementById('msi-meta-text');
  const compatText = document.getElementById('win-compat-text');
  
  const btnDownloadExe = document.getElementById('btn-download-exe');
  const btnDownloadMsi = document.getElementById('btn-download-msi');

  const archData = {
    '64': {
      compat: 'Compatible with Windows 10 &amp; 11 (64-bit systems, primary target)',
      exeMeta: 'Build command: <code>npm run build:x64</code><br>Output: <code>bundle/nsis/*-setup.exe</code>',
      msiMeta: 'Build command: <code>npm run build:x64</code><br>Output: <code>bundle/msi/*.msi</code>',
      hasMsi: true
    },
    '32': {
      compat: 'Compatible with Windows 10 &amp; 11 (32-bit systems)',
      exeMeta: 'Build command: <code>npm run build:x86</code><br>Output: <code>bundle/nsis/*-setup.exe</code>',
      msiMeta: '32-bit targets use NSIS (.exe) installer only.',
      hasMsi: false
    }
  };

  function checkAndConfigureDownload(btn, url, type, arch) {
    if (!btn) return;
    
    const data = archData[arch];
    const isMsi = type === 'msi';
    const isAvailable = isMsi ? Boolean(data?.hasMsi) : Boolean(data);

    if (!isAvailable || !url) {
      btn.disabled = true;
      btn.style.cursor = 'not-allowed';
      btn.style.opacity = '0.6';
      btn.textContent = `.${type} (Use .exe for x86)`;
      btn.onclick = null;
      return;
    }

    btn.disabled = false;
    btn.style.cursor = 'pointer';
    btn.style.opacity = '1';
    btn.textContent = `Install / Build .${type} (${arch === '64' ? 'x64' : 'x86'})`;
    btn.onclick = () => {
      window.location.href = url;
    };
  }

  function detectArchitecture() {
    const ua = navigator.userAgent.toLowerCase();
    const platform = (navigator.userAgentData?.platform || navigator.platform).toLowerCase();
    if (ua.includes('x86_64') || ua.includes('x64') || ua.includes('amd64') || ua.includes('win64') || platform.includes('64')) {
      return '64';
    }
    if (ua.includes('i386') || ua.includes('i686') || ua.includes('x86') || ua.includes('win32') || platform.includes('32')) {
      return '32';
    }
    return '64';
  }

  let currentArch = detectArchitecture();

  function updateArchUI(arch) {
    currentArch = arch;
    if (arch === '64') {
      btnArch64?.classList.add('active');
      btnArch32?.classList.remove('active');
    } else {
      btnArch32?.classList.add('active');
      btnArch64?.classList.remove('active');
    }

    const data = archData[arch];
    if (data) {
      if (compatText) compatText.innerHTML = data.compat;
      if (exeMeta) {
        exeMeta.innerHTML = data.exeMeta;
      }
      if (msiMeta) {
        msiMeta.innerHTML = data.msiMeta;
      }

      const docsInstallUrl = '/docs/?page=installation';
      checkAndConfigureDownload(btnDownloadExe, docsInstallUrl, 'exe', arch);
      checkAndConfigureDownload(btnDownloadMsi, data.hasMsi ? docsInstallUrl : null, 'msi', arch);
    }
  }

  if (btnArch64) {
    btnArch64.addEventListener('click', () => updateArchUI('64'));
  }
  if (btnArch32) {
    btnArch32.addEventListener('click', () => updateArchUI('32'));
  }

  updateArchUI(currentArch);

  // Hardware Capacity Calculator Logic
  function runCalculator() {
    const cpu = cpuSelect.value;
    const ram = parseInt(ramSelect.value, 10);
    const gpu = gpuSelect.value;
    const vram = parseInt(vramSelect.value, 10);

    const smallStatus = estimateTierStatus(ram, vram, gpu, 3.8);
    const medStatus = estimateTierStatus(ram, vram, gpu, 8);
    const largeStatus = estimateTierStatus(ram, vram, gpu, 14);

    updateTierUI('small', smallStatus);
    updateTierUI('medium', medStatus);
    updateTierUI('large', largeStatus);

    let speed = '0 tokens/sec';
    let memoryOverhead = '0 GB';
    let contextSize = '0k';

    if (gpu === 'dedicated' && vram >= 8) {
      speed = '35 - 55 tokens/sec';
      memoryOverhead = `${vram + 4} GB`;
      contextSize = '32k';
    } else if (gpu === 'dedicated' && vram >= 4) {
      speed = '18 - 30 tokens/sec';
      memoryOverhead = `${vram + 2} GB`;
      contextSize = '16k';
    } else {
      speed = '4 - 10 tokens/sec (CPU limited)';
      memoryOverhead = '6 GB';
      contextSize = '8k';
    }

    document.getElementById('calc-speed').textContent = speed;
    document.getElementById('calc-memory').textContent = memoryOverhead;
    document.getElementById('calc-context').textContent = contextSize;
  }

  [cpuSelect, ramSelect, gpuSelect, vramSelect].forEach(select => {
    select.addEventListener('change', runCalculator);
  });

  runCalculator();
}

function estimateTierStatus(ram, vram, gpu, size) {
  // Minimum criteria
  if (size === 3.8) {
    if (ram < 8) return 'unusable';
    if (gpu === 'dedicated' && vram >= 4) return 'optimal';
    return 'slow';
  }
  if (size === 8) {
    if (ram < 8) return 'unusable';
    if (ram < 16 && vram < 6) return 'unusable';
    if (gpu === 'dedicated' && vram >= 8) return 'optimal';
    return 'slow';
  }
  if (size === 14) {
    if (ram < 16) return 'unusable';
    if (vram < 8) return 'unusable';
    if (gpu === 'dedicated' && vram >= 12) return 'optimal';
    return 'slow';
  }
  return 'unusable';
}

function updateTierUI(tier, status) {
  const row = document.getElementById(`tier-${tier}`);
  const badge = document.getElementById(`badge-${tier}`);
  if (!row || !badge) return;

  badge.className = `model-tier-status ${status}`;
  badge.textContent = status.toUpperCase();
}

/* --- 12. Interactive Architecture Blueprint Flowchart --- */
function initArchitecturePage() {
  const nodes = document.querySelectorAll('.blueprint-node');
  const infoTitle = document.getElementById('arch-info-title');
  const infoDesc = document.getElementById('arch-info-desc');
  const infoBadge = document.getElementById('arch-info-badge');

  if (nodes.length === 0 || !infoTitle || !infoDesc || !infoBadge) return;

  const technicalData = {
    'user': {
      title: 'User Interface / Workspace',
      badge: 'Frontend Shell',
      desc: 'The visual workspace built inside Tauri WebView2 where users prompt local or cloud AI models, open the Monaco editor canvas, inspect Mermaid/KaTeX/Chart blocks, and configure MCP tools.'
    },
    'runtime': {
      title: 'Rust Core Daemon',
      badge: 'Native Backend Bridge',
      desc: 'Megnix\'s Tauri v2 Rust backend. Manages local SQLite persistence, Win32 UI Automation, TOCTOU-safe workspace sandboxing, local Whisper/Piper voice pipelines, MCP stdio/HTTP servers, and optional Ed25519 license verification.'
    },
    'security': {
      title: 'SQLite & OS Keyring',
      badge: 'Local Persistence & Secrets',
      desc: 'Stores chat history, sessions, and tool audit logs locally in SQLite while saving API keys and OAuth tokens in the OS Credential Manager (via `keyring`) rather than plaintext database tables.'
    },
    'inference': {
      title: 'Ollama & Cloud Routing',
      badge: 'Hybrid Model Engine',
      desc: 'Connects locally to Ollama (127.0.0.1:11434) for offline open-weight models or routes directly from your desktop to your configured OpenAI, Anthropic, Gemini, Mistral, or OpenAI-compatible endpoints.'
    },
    'canvas': {
      title: 'Canvas & Connect Mesh',
      badge: 'Workspace & Mobile Relay',
      desc: 'Coordinates Monaco code editing, visual blocks, and the E2E encrypted `megnix_connect` Rust mesh relay (X25519 + AES-GCM + Ed25519) for pairing with the Flutter mobile app.'
    }
  };

  nodes.forEach(node => {
    node.addEventListener('click', () => {
      // Toggle active states
      nodes.forEach(n => n.classList.remove('active'));
      node.classList.add('active');

      // Update info panel
      const key = node.getAttribute('data-node');
      const data = technicalData[key];
      if (data) {
        infoTitle.textContent = data.title;
        infoBadge.textContent = data.badge;
        infoDesc.textContent = data.desc;
      }
    });
  });

  // Select first node by default
  nodes[0].click();
}

/* --- 13. Revisions Timeline (Changelog) Loader --- */
async function initChangelogPage() {
  const container = document.getElementById('changelog-timeline-container');
  if (!container) return;

  try {
    const response = await fetch('/content/en/changelog.json');
    const changelogData = await response.json();

    container.innerHTML = changelogData.map((item, idx) => `
      <div class="timeline-card ${idx === 0 ? 'active' : ''}">
        <div class="timeline-marker"></div>
        <div class="timeline-body">
          <div class="timeline-header">
            <span class="timeline-title">v${item.version} (Rev ${item.revision}) &mdash; ${item.title}</span>
            <span class="timeline-date">${item.date}</span>
          </div>
          <div class="timeline-content">
            ${item.features.length > 0 ? `<strong>New Features:</strong><ul>${item.features.map(f => `<li>${f}</li>`).join('')}</ul>` : ''}
            ${item.fixes.length > 0 ? `<strong>Bug Fixes:</strong><ul>${item.fixes.map(f => `<li>${f}</li>`).join('')}</ul>` : ''}
            ${item.security.length > 0 ? `<strong>Security:</strong><ul>${item.security.map(s => `<li>${s}</li>`).join('')}</ul>` : ''}
            ${item.legal.length > 0 ? `<strong>Policy & Legal:</strong><ul>${item.legal.map(l => `<li>${l}</li>`).join('')}</ul>` : ''}
          </div>
        </div>
      </div>
    `).join('');
  } catch (err) {
    container.innerHTML = `<p style="padding: 24px; color: var(--text-light);">Failed to load version changelogs. Please refresh the page.</p>`;
  }
}
