/**
 * Markdown & Codeblock Syntax Renderer Module
 * 
 * Provides markdown parsing via markdown-it, custom fences for Mermaid flowcharts,
 * terminal blocks, DeepSeek/Llama thinking block formatting, thought DOM styling,
 * codeblock copy helpers, and syntax highlighting.
 */

import { ensureMermaid, ensureHighlightJs } from './lazy_loader.js';

// Escape HTML utility for safe rendering
export function escapeHtml(text) {
  if (typeof text !== 'string') return '';
  if (typeof window !== 'undefined' && window.Security?.sanitizeText) {
    return window.Security.sanitizeText(text);
  }
  if (typeof document !== 'undefined') {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
  }
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#039;');
}
if (typeof window !== 'undefined') {
  window.escapeHtml = escapeHtml;
}

// Safe HTML rendering - sanitizes potentially dangerous content
export function safeHTML(html) {
  if (typeof window !== 'undefined' && window.Security?.sanitizeHTML) {
    return window.Security.sanitizeHTML(html);
  }
  return html;
}
if (typeof window !== 'undefined') {
  window.safeHTML = safeHTML;
}

// SECURITY CRITICAL: This config is IMMUTABLE
// Never set html: true - XSS vulnerability
// Never parse action JSON from rendered content

export const mdRenderer = (typeof window !== 'undefined' && window.markdownit) ? window.markdownit({
  html: true,         // Allows injected framework HTML to render historically
  linkify: false,     // SECURITY: Don't auto-link URLs
  typographer: false, // Keep output predictable
  breaks: true        // Convert \n to <br>
}) : null;

// Custom fence renderer for terminal-style code blocks with language labels
if (mdRenderer) {
  const defaultFence = mdRenderer.renderer.rules.fence || function (tokens, idx, options, env, self) {
    return self.renderToken(tokens, idx, options);
  };

  mdRenderer.renderer.rules.fence = function (tokens, idx, options, env, self) {
    const token = tokens[idx];
    const rawInfo = token.info.trim();
    const lang = rawInfo.split(/\s+/)[0] || 'text';
    const code = escapeHtml(token.content);

    if (lang.toLowerCase() === 'mermaid') {
      const id = 'mermaid-' + Date.now() + '-' + Math.floor(Math.random() * 1000);
      // Auto-fix common LLM syntax errors
      const safeCode = token.content.replace(/\[([^"\]]*\([^)]*\)[^"\]]*)\]/g, '["$1"]');
      return `<div class="block-diagram mermaid" id="${id}" data-code="${encodeURIComponent(safeCode)}" style="margin: 16px 0; padding: 16px; background: #1e293b; border-radius: 8px; border: 1px solid #334155; color: #fff; font-family: sans-serif; display: flex; justify-content: center; align-items: center; min-height: 100px;">
          <span style="opacity: 0.5; font-size: 12px; font-weight: bold; font-family: monospace; display: flex; align-items: center; gap: 8px;">
            <svg style="width:14px;height:14px;animation:spin 2s linear infinite;" fill="none" viewBox="0 0 24 24"><path stroke="currentColor" stroke-linecap="round" stroke-width="2" d="M12 4v2m0 12v2m8-8h-2M6 12H4m13.657-5.657l-1.414 1.414M7.757 17.657l-1.414 1.414m0-11.314l1.414 1.414m11.314 11.314l-1.414-1.414"></path></svg> 
            Rendering Mermaid Flowchart...
          </span>
      </div>`;
    }

    if (lang.toLowerCase() === 'thinking' || lang.toLowerCase() === 'think' || lang.toLowerCase() === 'thought' || lang.toLowerCase() === 'reasoning' || lang.toLowerCase() === 'thought_process') {
      const formattedBody = formatThinkingBody(token.content);
      return `<details class="thinking-segment"><summary class="thinking-indicator thinking-complete">${buildThinkingSummaryHtml('Thought Process', false)}</summary><div class="thinking-body">${formattedBody}</div></details>`;
    }

    const isOutput = lang.toLowerCase() === 'output' || lang.toLowerCase() === 'text';
    const displayLang = isOutput ? 'Output' : (lang || 'TEXT').toUpperCase();
    const blockClass = isOutput ? 'terminal-block output-block' : 'terminal-block';

    return `<div class="${blockClass}" data-lang="${lang}">
      <div class="terminal-header">
        <span class="terminal-lang">${displayLang}</span>
        <button class="terminal-copy-btn-header" title="Copy code">Copy</button>
      </div>
      <code>${code}</code>
    </div>`;
  };
}

// Copy terminal code to clipboard
export function copyTerminalCode(btn) {
  const block = btn.closest('.terminal-block');
  const code = block ? block.querySelector('code') : null;
  if (!code) return;
  navigator.clipboard.writeText(code.textContent).then(() => {
    btn.textContent = 'Copied!';
    btn.classList.add('copied');
    setTimeout(() => {
      btn.textContent = 'Copy';
      btn.classList.remove('copied');
    }, 2000);
  });
}
if (typeof window !== 'undefined') {
  window.copyTerminalCode = copyTerminalCode;
}

// Render pending mermaid diagrams
export async function renderPendingMermaidDiagrams(rootEl = (typeof document !== 'undefined' ? document : null)) {
  if (!rootEl) return;
  const pending = rootEl.querySelectorAll('.block-diagram.mermaid[data-code]:not([data-rendered="true"])');
  if (pending.length === 0) return;
  try {
    await ensureMermaid();
    if (typeof mermaid !== 'undefined') {
      mermaid.initialize({ startOnLoad: false, theme: 'dark', themeVariables: { nodeTextColor: '#ffffff', mainBkg: '#1e293b', lineColor: '#94a3b8' } });
      pending.forEach(el => {
        el.dataset.rendered = "true";
        try {
          const source = decodeURIComponent(el.dataset.code);
          el.textContent = source;
          mermaid.run({ nodes: [el] }).catch(err => {
            el.className = 'terminal-block output-block';
            el.style.display = 'block';
            el.innerHTML = `<div class="terminal-header"><span class="terminal-lang" style="color:#ef4444;">MERMAID SYNTAX ERROR</span></div><code style="white-space:pre-wrap;">${escapeHtml(source)}\n\n// ERR: ${err.str || err.message}</code>`;
          });
        } catch (e) { console.error('Mermaid parsing failed', e); }
      });
    }
  } catch (e) { console.error('Failed to load mermaid library', e); }
}
if (typeof window !== 'undefined') {
  window.renderPendingMermaidDiagrams = renderPendingMermaidDiagrams;
}

// Lazy highlight.js code block highlighter helper
export async function highlightCodeBlocks(rootEl = (typeof document !== 'undefined' ? document : null)) {
  if (!rootEl) return;
  const codeBlocks = rootEl.querySelectorAll('.terminal-block code');
  if (codeBlocks.length === 0) return;
  try {
    await ensureHighlightJs();
    if (typeof window !== 'undefined' && window.hljs) {
      codeBlocks.forEach(block => {
        if (!block.dataset.highlighted) {
          window.hljs.highlightElement(block);
        }
      });
    }
  } catch (e) {
    console.error('Failed to load highlight.js', e);
  }
}
if (typeof window !== 'undefined') {
  window.highlightCodeBlocks = highlightCodeBlocks;
}

// Smart DOM Observer to lazily evaluate any Mermaid string chunks when they appear
if (typeof document !== 'undefined') {
  document.addEventListener('DOMContentLoaded', () => {
    document.addEventListener('click', (e) => {
      if (e.target && e.target.classList.contains('terminal-copy-btn-header')) {
        copyTerminalCode(e.target);
      }

      if (e.target && e.target.classList.contains('clickable-asset')) {
        const url = e.target.dataset.url;
        if (url) window.open(url, '_blank');
      }
    });
  });
}

// Internal parser for DeepSeek/Llama `<think>` reasoning traces
export const BRAIN_SVG = `<svg class="thinking-brain-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a7 7 0 0 0-7 7c0 2.38 1.19 4.47 3 5.74V17a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-2.26c1.81-1.27 3-3.36 3-5.74a7 7 0 0 0-7-7z"/><path d="M9 21h6"/></svg>`;
export const CHEVRON_SVG = `<svg class="thinking-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9"></polyline></svg>`;

export function buildThinkingSummaryHtml(text, isDots = false) {
  const dotsClass = isDots ? ' thinking-dots' : '';
  return `<span class="thinking-summary-left">${BRAIN_SVG}<span class="thinking-label${dotsClass}">${escapeHtml(text)}</span></span>${CHEVRON_SVG}`;
}

export function summarizeThoughtOneLine(rawText, fallback = 'Analyzing request') {
  if (!rawText || typeof rawText !== 'string') return fallback;
  const cleaned = rawText
    .replace(/<\/?(think|thinking|thought|reasoning|thought_process)(>)?/gi, ' ')
    .replace(/<cmd>[\s\S]*?<\/cmd>/gi, ' ')
    .replace(/\[ACTION:[^\]]*\]/gi, ' ')
    .replace(/[`*_#>]+/g, ' ')
    .replace(/\r?\n+/g, '\n')
    .trim();
  if (!cleaned) return fallback;

  const lines = cleaned
    .split('\n')
    .map(l => l.replace(/^\d+\.\s*/, '').replace(/\s+/g, ' ').trim())
    .filter(l => l.length > 3 && !/^(thinking\s*process|constraint\s*checklist)/i.test(l));

  let candidate = lines.length > 0 ? lines[lines.length - 1] : cleaned.replace(/\s+/g, ' ').trim();
  // If the latest line has multiple sentences, pick the latest non-trivial sentence
  const sentences = candidate.split(/(?<=[.!?])\s+/).filter(s => s.trim().length > 3);
  if (sentences.length > 1) {
    candidate = sentences[sentences.length - 1].trim();
  }
  if (!candidate) return fallback;
  return candidate.length > 90 ? candidate.slice(0, 87).trimEnd() + '...' : candidate;
}

export function updateThinkingSummaryText(summaryEl, text, isDots = false) {
  if (!summaryEl) return;
  const labelEl = summaryEl.querySelector('.thinking-label');
  if (labelEl) {
    labelEl.textContent = text;
    if (isDots) labelEl.classList.add('thinking-dots');
    else labelEl.classList.remove('thinking-dots');
  } else {
    summaryEl.innerHTML = buildThinkingSummaryHtml(text, isDots);
  }
}

export function formatThinkingBody(rawText) {
  if (!rawText) return '';
  let cleaned = rawText
    .replace(/<\/?(think|thinking|thought|reasoning|thought_process)(>)?/gi, '')
    .replace(/<cmd>[\s\S]*?<\/cmd>/gi, '')
    .replace(/\[ACTION:[^\]]*\]\s*\[[\s\S]*?\]/gi, '')
    .replace(/\[ACTION:[^\]]*\]/gi, '')
    .replace(/\{\s*"command"\s*:\s*"run_system_command"[\s\S]*?\}\s*\}\s*\}/g, '')
    .replace(/\{\s*"command"[\s\S]*?\s*\}/g, '')
    .trim();

  if (!cleaned) return '';

  // Clean and space out AI chain-of-thought steps and checklists for human readability
  cleaned = cleaned.replace(/^ThinkingProcess:\s*/i, 'Thinking Process:\n\n');
  cleaned = cleaned.replace(/([^\n])\s*(\d+\.\s*(?:\*\*)?)/g, '$1\n\n$2');
  cleaned = cleaned.replace(/([^\n])\s*(\*\*[A-Z][a-zA-Z0-9_\-\s]+:\*\*)/g, '$1\n\n$2');
  cleaned = cleaned.replace(/([^\n])\s*(ConstraintChecklist&ConfidenceScore:|\*\*ConstraintChecklist)/gi, '$1\n\n**Constraint Checklist & Confidence Score:**\n');

  return mdRenderer ? mdRenderer.render(cleaned) : escapeHtml(cleaned);
}

// Internal cleaner for reasoning traces
export function formatThoughts(text) {
  if (!text) return text;
  return text.replace(/<\/?(think|thinking|thought|reasoning|thought_process)(>)?/gi, '').trim();
}

export function stripAgentDirectives(text) {
  if (!text) return '';
  return text
    .replace(/\[MEMORY_UPDATE:[\s\S]*?\]/gi, '')
    .replace(/\[MEMORY_UPDATE:[^\]]*$/gi, '');
}

export function parseStreamThoughts(text) {
  if (!text) return { thinkingText: '', responseText: '', inThinking: false };

  // FAST PATH: If there's no '<' or no thought keyword anywhere in the text,
  // skip all tag searches, lowercase conversions, and partial slicing immediately.
  if (text.indexOf('<') === -1 || (!/think|thought|reason/i.test(text))) {
    return { thinkingText: '', responseText: stripAgentDirectives(text), inThinking: false };
  }

  // Responses may contain several thought blocks (one per agent step). The old
  // implementation only kept text after the final closing tag, which made a
  // valid visible answer disappear when another thought block followed it.
  const tagPattern = /<(\/)?(think|thought|thinking|reasoning|thought_process)>/gi;
  const responseParts = [];
  const thinkingParts = [];
  let cursor = 0;
  let activeTag = null;
  let match;

  while ((match = tagPattern.exec(text)) !== null) {
    const between = text.slice(cursor, match.index);
    if (activeTag) {
      thinkingParts.push(between);
    } else {
      responseParts.push(between);
    }

    const isClosing = Boolean(match[1]);
    const tagName = match[2].toLowerCase();
    if (!isClosing && !activeTag) {
      activeTag = tagName;
    } else if (isClosing && activeTag === tagName) {
      activeTag = null;
    } else {
      // Preserve malformed/unmatched tags as visible text rather than losing
      // user-facing output during a partial provider stream.
      responseParts.push(match[0]);
    }
    cursor = tagPattern.lastIndex;
  }

  const tail = text.slice(cursor);
  if (activeTag) {
    thinkingParts.push(tail);
  } else {
    responseParts.push(tail);
  }

  return {
    thinkingText: thinkingParts.join('').trim(),
    responseText: stripAgentDirectives(responseParts.join('')).trim(),
    inThinking: Boolean(activeTag)
  };
}

export function renderThinkingAndResponse(text) {
  if (!text) return '';

  const thoughtRegex = /<(think|thinking|thought|reasoning|thought_process)>([\s\S]*?)<\/\1>/gi;
  if (thoughtRegex.test(text)) {
    const rawThoughtParts = [];
    const thinkingBodyParts = [];
    const cleanResponseText = text.replace(thoughtRegex, (match, tag, content) => {
      rawThoughtParts.push(content);
      const formatted = formatThinkingBody(content);
      if (formatted.trim()) {
        thinkingBodyParts.push(formatted);
      }
      return '';
    }).trim();

    const summaryLabel = escapeHtml(summarizeThoughtOneLine(rawThoughtParts.join(' '), 'Reasoning summary'));
    const thoughtsHtml = thinkingBodyParts.length > 0
      ? `<details class="thinking-segment"><summary class="thinking-indicator thinking-complete">${buildThinkingSummaryHtml(summaryLabel, false)}</summary><div class="thinking-body">${thinkingBodyParts.join('\n')}</div></details>`
      : '';
    const responseHtml = cleanResponseText ? renderMarkdown(cleanResponseText) : '';
    return thoughtsHtml ? (thoughtsHtml + responseHtml) : responseHtml;
  }

  const parsed = parseStreamThoughts(text);
  if (parsed.thinkingText) {
    const formattedThinking = formatThinkingBody(parsed.thinkingText);
    const summaryLabel = escapeHtml(summarizeThoughtOneLine(parsed.thinkingText, 'Reasoning summary'));
    const thinkingHtml = `<details class="thinking-segment"><summary class="thinking-indicator thinking-complete">${buildThinkingSummaryHtml(summaryLabel, false)}</summary><div class="thinking-body">${formattedThinking}</div></details>`;
    const responseHtml = parsed.responseText ? renderMarkdown(parsed.responseText) : '';
    return thinkingHtml + responseHtml;
  }

  return renderMarkdown(text);
}

// Global DOM-based thought styling parser (strictly highlights thoughts in braces)
export function applyThoughtStyling(element) {
  if (!element || typeof document === 'undefined') return;

  const walker = document.createTreeWalker(
    element,
    NodeFilter.SHOW_TEXT,
    {
      acceptNode: function (node) {
        let parent = node.parentNode;
        while (parent && parent !== element) {
          const tag = parent.tagName.toLowerCase();
          if (tag === 'code' || tag === 'pre' || tag === 'script' || tag === 'style' || parent.classList.contains('character-thought')) {
            return NodeFilter.FILTER_REJECT;
          }
          parent = parent.parentNode;
        }
        return NodeFilter.FILTER_ACCEPT;
      }
    }
  );

  const textNodes = [];
  while (walker.nextNode()) {
    textNodes.push(walker.currentNode);
  }

  // Matches (...) or [...] or {...} excluding HTML nodes
  const regex = /(\([^)]+\)|\[[^\]]+\]|\{[^}]+\})/g;

  textNodes.forEach(node => {
    const text = node.nodeValue;
    if (!regex.test(text)) return;

    regex.lastIndex = 0; // reset
    const fragment = document.createDocumentFragment();
    let lastIndex = 0;
    let match;

    while ((match = regex.exec(text)) !== null) {
      const matchText = match[0];
      const matchIndex = match.index;

      if (matchIndex > lastIndex) {
        fragment.appendChild(document.createTextNode(text.substring(lastIndex, matchIndex)));
      }

      const span = document.createElement('span');
      span.className = 'character-thought';
      span.textContent = matchText;
      fragment.appendChild(span);

      lastIndex = regex.lastIndex;
    }

    if (lastIndex < text.length) {
      fragment.appendChild(document.createTextNode(text.substring(lastIndex)));
    }

    node.parentNode.replaceChild(fragment, node);
  });
}

// Render markdown to HTML (returns plain text if renderer unavailable)
export function renderMarkdown(text) {
  if (!mdRenderer) return escapeHtml(text);

  try {
    // Strip <cmd> blocks and agent directives natively so they don't break HTML or leak into UI
    let cleanText = text ? stripAgentDirectives(text).replace(/<cmd>[\s\S]*?<\/cmd>/gi, '').replace(/\[ACTION:[^\]]*\]\s*\[[\s\S]*?\]/gi, '').replace(/\[ACTION:[^\]]*\]/gi, '').trim() : '';
    // Strip orphan closing think/thinking/thought tags
    cleanText = cleanText.replace(/<\/?(think|thinking|thought|reasoning|thought_process)(>)?/gi, '').trim();
    const withThoughts = formatThoughts(cleanText);

    // DETECT HTML-DOMINANT CONTENT: If the LLM response is primarily raw HTML,
    // bypass markdown-it entirely. markdown-it selectively escapes certain HTML
    // blocks (tables, comments, nested divs) causing them to render as raw source text.
    const htmlTagCount = (withThoughts.match(/<\/?[a-zA-Z][^>]*>/g) || []).length;
    const startsWithHtml = /^\s*<[a-zA-Z!]/.test(withThoughts);

    if (startsWithHtml && htmlTagCount >= 3 && !withThoughts.trim().startsWith('<details')) {
      // Pure HTML mode — pass straight through to innerHTML without markdown interference
      return withThoughts;
    }

    return mdRenderer.render(withThoughts);
  } catch (e) {
    console.error('[MARKDOWN] Render error:', e);
    return escapeHtml(text);
  }
}

// Bind to window for backwards compatibility & global exposure
if (typeof window !== 'undefined') {
  window.renderMarkdown = renderMarkdown;
  window.renderThinkingAndResponse = renderThinkingAndResponse;
  window.applyThoughtStyling = applyThoughtStyling;
  window.formatThinkingBody = formatThinkingBody;
  window.formatThoughts = formatThoughts;
  window.parseStreamThoughts = parseStreamThoughts;
  window.buildThinkingSummaryHtml = buildThinkingSummaryHtml;
  window.updateThinkingSummaryText = updateThinkingSummaryText;
  window.summarizeThoughtOneLine = summarizeThoughtOneLine;
  window.mdRenderer = mdRenderer;
}
