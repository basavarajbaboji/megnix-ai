/**
 * Skills & Commands Autocomplete UI Module
 * Handles slash-command autocomplete popup (/), dynamic dropdown styling,
 * keyboard navigation, skill selection, and scraper benchmarking.
 * Extracted from main.js into a modular component.
 */

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[SKILLS_UI] Tauri invoke is not available'));
};

let skillsDropdown = null;
let allSkills = [];
let filteredSkills = [];
let selectedSkillIndex = -1;

export function getAllSkills() {
  return allSkills;
}

// Fetch all available skills (bundled + user-created)
export async function refreshSkillsList() {
  try {
    allSkills = await ipcInvoke('list_skills');
  } catch (e) {
    console.error('[SKILLS] Failed to fetch skills list:', e);
  }
}

// Inject CSS styles for the skills dropdown into the document head
export function injectSkillsDropdownStyles() {
  if (document.getElementById('skills-dropdown-styles')) return;
  const style = document.createElement('style');
  style.id = 'skills-dropdown-styles';
  style.textContent = `
    .skills-autocomplete-dropdown {
      position: absolute;
      bottom: calc(100% + 8px);
      left: 16px;
      right: 16px;
      background: rgba(30, 30, 35, 0.95);
      backdrop-filter: blur(10px);
      border: 1px solid rgba(255, 255, 255, 0.1);
      border-radius: 12px;
      box-shadow: 0 8px 32px rgba(0, 0, 0, 0.5);
      max-height: 200px;
      overflow-y: auto;
      z-index: 10000;
      padding: 6px;
      display: flex;
      flex-direction: column;
      gap: 2px;
    }
    .skills-autocomplete-item {
      display: flex;
      flex-direction: column;
      padding: 8px 12px;
      border-radius: 8px;
      cursor: pointer;
      transition: background 0.2s ease;
    }
    .skills-autocomplete-item:hover,
    .skills-autocomplete-item.selected {
      background: rgba(255, 255, 255, 0.08);
    }
    .skills-autocomplete-name {
      font-weight: 600;
      color: #3b82f6;
      font-size: 14px;
    }
    .skills-autocomplete-desc {
      font-size: 12px;
      color: #9ca3af;
      margin-top: 2px;
      white-space: nowrap;
      overflow: hidden;
      text-overflow: ellipsis;
    }
  `;
  document.head.appendChild(style);
}

// Create and show the dropdown
export function showSkillsDropdown(inputEl, matches) {
  const container = inputEl.parentElement;
  if (!container) return;

  if (!skillsDropdown) {
    skillsDropdown = document.createElement('div');
    skillsDropdown.className = 'skills-autocomplete-dropdown';
    container.appendChild(skillsDropdown);
  }

  filteredSkills = matches;
  selectedSkillIndex = matches.length > 0 ? 0 : -1;
  renderSkillsDropdown();
}

// Render the items inside the dropdown
export function renderSkillsDropdown() {
  if (!skillsDropdown) return;
  skillsDropdown.innerHTML = '';

  if (filteredSkills.length === 0) {
    hideSkillsDropdown();
    return;
  }

  filteredSkills.forEach((skill, idx) => {
    const item = document.createElement('div');
    item.className = `skills-autocomplete-item ${idx === selectedSkillIndex ? 'selected' : ''}`;
    item.innerHTML = `
      <div class="skills-autocomplete-name">/${skill.name}</div>
      <div class="skills-autocomplete-desc">${skill.description || 'No description available'}</div>
    `;
    item.onclick = () => selectSkill(skill.name);
    skillsDropdown.appendChild(item);
  });
}

// Hide the dropdown
export function hideSkillsDropdown() {
  if (skillsDropdown) {
    skillsDropdown.remove();
    skillsDropdown = null;
  }
  filteredSkills = [];
  selectedSkillIndex = -1;
}

// Complete the input with the selected skill
export function selectSkill(skillName) {
  const inputEl = document.getElementById('chat-input');
  if (!inputEl) return;

  inputEl.value = `/${skillName} `;
  inputEl.focus();
  hideSkillsDropdown();
}

// Listen for keydown/input events on chat-input
export function setupSkillsAutocomplete() {
  const inputEl = document.getElementById('chat-input');
  if (!inputEl) return;

  injectSkillsDropdownStyles();
  refreshSkillsList();

  inputEl.addEventListener('focus', refreshSkillsList);

  inputEl.addEventListener('input', () => {
    const val = inputEl.value;
    if (val.startsWith('/') && !val.includes(' ')) {
      const search = val.substring(1).toLowerCase();
      const matches = allSkills.filter((s) => s.name && s.name.toLowerCase().includes(search));
      showSkillsDropdown(inputEl, matches);
    } else {
      hideSkillsDropdown();
    }
  });

  inputEl.addEventListener('keydown', (e) => {
    if (!skillsDropdown || filteredSkills.length === 0) return;

    if (e.key === 'ArrowDown') {
      e.preventDefault();
      selectedSkillIndex = (selectedSkillIndex + 1) % filteredSkills.length;
      renderSkillsDropdown();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      selectedSkillIndex = (selectedSkillIndex - 1 + filteredSkills.length) % filteredSkills.length;
      renderSkillsDropdown();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      if (selectedSkillIndex >= 0 && selectedSkillIndex < filteredSkills.length) {
        selectSkill(filteredSkills[selectedSkillIndex].name);
      }
    } else if (e.key === 'Escape') {
      e.preventDefault();
      hideSkillsDropdown();
    }
  });

  document.addEventListener('click', (e) => {
    if (skillsDropdown && !skillsDropdown.contains(e.target) && e.target !== inputEl) {
      hideSkillsDropdown();
    }
  });
}

// Scraper Benchmark Utility
export async function runScraperBenchmark() {
  const testUrls = [
    'https://en.wikipedia.org/wiki/Web_scraping',
    'https://github.com',
    'https://news.ycombinator.com',
    'https://react.dev',
    'https://nextjs.org/docs'
  ];

  console.log('%c[BENCHMARK] Starting WebView2 Scraper Benchmark...', 'color: #4CAF50; font-weight: bold; font-size: 1.2em;');

  const results = [];

  for (const url of testUrls) {
    console.log(`%c[TESTING] URL: ${url}`, 'color: #2196F3; font-weight: bold;');
    const startTime = performance.now();
    try {
      const res = await ipcInvoke('run_scraper_benchmark', { url });
      const duration = performance.now() - startTime;

      console.log(`%c[SUCCESS] Telemetry for ${url}:`, 'color: #4CAF50; font-weight: bold;');
      console.log(`  - Fetch Latency: ${res.fetch_latency.secs}s ${Math.round(res.fetch_latency.nanos / 1000000)}ms`);
      if (res.render_latency) {
        console.log(`  - Render Latency: ${res.render_latency.secs}s ${Math.round(res.render_latency.nanos / 1000000)}ms`);
      }
      console.log(`  - Extraction Latency: ${res.extraction_latency.secs}s ${Math.round(res.extraction_latency.nanos / 1000000)}ms`);
      console.log(`  - Text Size: ${(res.text.length / 1024).toFixed(2)} KB`);
      console.log(`  - Title: "${res.title}"`);

      results.push({
        url,
        success: true,
        totalDurationMs: Math.round(duration),
        textSizeKb: Math.round(res.text.length / 10.24) / 100,
        title: res.title
      });
    } catch (err) {
      console.error(`%c[FAILED] URL: ${url}. Error: ${err}`, 'color: #F44336; font-weight: bold;');
      results.push({
        url,
        success: false,
        error: String(err)
      });
    }
  }

  console.log('%c[BENCHMARK REPORT]', 'color: #9C27B0; font-weight: bold; font-size: 1.2em;');
  console.table(results);
}

export function initSkillsUI() {
  if (typeof window !== 'undefined') {
    window.refreshSkillsList = refreshSkillsList;
    window.injectSkillsDropdownStyles = injectSkillsDropdownStyles;
    window.showSkillsDropdown = showSkillsDropdown;
    window.renderSkillsDropdown = renderSkillsDropdown;
    window.hideSkillsDropdown = hideSkillsDropdown;
    window.selectSkill = selectSkill;
    window.setupSkillsAutocomplete = setupSkillsAutocomplete;
    window.runScraperBenchmark = runScraperBenchmark;
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', setupSkillsAutocomplete);
  } else {
    setupSkillsAutocomplete();
  }
}
