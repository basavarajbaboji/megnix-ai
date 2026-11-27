/**
 * Lazy Loading Utility Engine
 * Dynamically loads heavy third-party bundles (Mermaid, KaTeX, Highlight.js, Chart.js, Monaco/Canvas, Neural Particles)
 * on-demand to optimize cold startup time.
 * Extracted from main.js into a modular component.
 */

const _loadedScripts = new Set();
const _loadingScripts = new Map();

export function loadScriptOnce(src) {
  if (_loadedScripts.has(src)) return Promise.resolve();
  if (_loadingScripts.has(src)) return _loadingScripts.get(src);
  const p = new Promise((resolve, reject) => {
    const s = document.createElement('script');
    s.src = src;
    s.onload = () => { _loadedScripts.add(src); _loadingScripts.delete(src); resolve(); };
    s.onerror = (e) => { _loadingScripts.delete(src); reject(e); };
    document.head.appendChild(s);
  });
  _loadingScripts.set(src, p);
  return p;
}

export function loadStyleOnce(href) {
  if (document.querySelector(`link[href="${href}"]`)) return;
  const l = document.createElement('link');
  l.rel = 'stylesheet';
  l.href = href;
  document.head.appendChild(l);
}

export async function ensureMermaid() {
  if (typeof mermaid !== 'undefined') return;
  await loadScriptOnce('/libs/mermaid.min.js');
  if (typeof mermaid !== 'undefined') {
    mermaid.initialize({
      startOnLoad: false,
      theme: 'base',
      themeVariables: {
        background: 'transparent',
        primaryColor: '#1e293b',
        primaryBorderColor: '#3b82f6',
        primaryTextColor: '#f8fafc',
        lineColor: '#64748b',
        secondaryColor: '#334155',
        tertiaryColor: '#0f172a'
      }
    });
  }
}

export async function ensureHighlightJs() {
  if (window.hljs) return;
  loadStyleOnce('/libs/github-dark.min.css');
  await loadScriptOnce('/libs/highlight.min.js');
}

export async function ensureChartJs() {
  if (window.Chart) return;
  await loadScriptOnce('/libs/chart.umd.js');
}

export async function ensureKatex() {
  if (window.katex) return;
  loadStyleOnce('/libs/katex.min.css');
  await loadScriptOnce('/libs/katex.min.js');
}

export async function ensureCanvasController() {
  if (window.monacoEditor !== undefined || document.querySelector('script[src*="canvas_controller"]')) return;
  await loadScriptOnce('/libs/loader.js');
  await loadScriptOnce('/canvas_controller.js');
}

export async function ensureNeuralParticles() {
  if (typeof initNeuralParticles === 'function') return;
  await loadScriptOnce('/neural-particles.js');
}

let _personaModulePromise = null;

export async function ensurePersonaView(deps = {}) {
  loadStyleOnce('/persona.css');
  loadStyleOnce('./persona.css');
  const mountPoint = document.getElementById('persona-mount-point');
  let panel = document.getElementById('character-ai-panel');

  if (!panel && mountPoint) {
    try {
      let res = await fetch('./persona.html').catch(() => null);
      if (!res || !res.ok) {
        res = await fetch('/persona.html').catch(() => null);
      }
      if (res && res.ok) {
        const html = await res.text();
        mountPoint.innerHTML = html;
        panel = document.getElementById('character-ai-panel');
      }
    } catch (e) {
      console.error('[LazyLoader] Failed to load persona.html', e);
    }
  }

  if (!_personaModulePromise) {
    _personaModulePromise = import('./character_ai.js').then((mod) => {
      if (typeof mod.initCharacterAI === 'function') {
        mod.initCharacterAI(deps);
      }
      return mod;
    });
  }

  return _personaModulePromise;
}

export function initLazyLoader() {
  // Expose lazy loaders for component modules (chart.js, math.js, code.js, diagram.js)
  window._ensureMermaid = ensureMermaid;
  window._ensureHighlightJs = ensureHighlightJs;
  window._ensureChartJs = ensureChartJs;
  window._ensureKatex = ensureKatex;
  window._ensureCanvasController = ensureCanvasController;
  window._ensureNeuralParticles = ensureNeuralParticles;
  window._ensurePersonaView = ensurePersonaView;
}
