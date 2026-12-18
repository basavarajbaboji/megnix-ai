// Megnix AI text-only DOM snapshot & action executor (no vision model required)
(() => {
  if (globalThis.__megnixContentLoaded) return;
  globalThis.__megnixContentLoaded = true;

  const api = globalThis.browser || globalThis.chrome;
  const MAX_ELEMENTS = 80;
  const MAX_TEXT_CHARS = 2500;

  function isVisible(el) {
    const rect = el.getBoundingClientRect();
    if (rect.width < 2 || rect.height < 2) return false;
    const style = window.getComputedStyle(el);
    return style.visibility !== 'hidden' && style.display !== 'none' && Number(style.opacity) !== 0;
  }

  function getLabel(el) {
    const text = (
      el.getAttribute('aria-label') ||
      el.getAttribute('placeholder') ||
      el.getAttribute('title') ||
      el.innerText ||
      el.textContent ||
      ''
    ).replace(/\s+/g, ' ').trim();
    return text.slice(0, 80);
  }

  function getRole(el) {
    const explicit = el.getAttribute('role');
    if (explicit) return explicit;
    const tag = el.tagName.toLowerCase();
    if (tag === 'a') return 'link';
    if (tag === 'input') return `input[${el.type || 'text'}]`;
    if (el.isContentEditable) return 'textbox';
    return tag;
  }

  function buildSnapshot() {
    document.querySelectorAll('[data-megnix-id]').forEach(el => el.removeAttribute('data-megnix-id'));
    const selector = [
      'a[href]', 'button', 'input:not([type="hidden"])', 'textarea', 'select',
      '[role="button"]', '[role="link"]', '[role="textbox"]', '[role="menuitem"]',
      '[contenteditable="true"]'
    ].join(',');

    const elements = [];
    let counter = 1;
    for (const el of document.querySelectorAll(selector)) {
      if (counter > MAX_ELEMENTS) break;
      if (!isVisible(el)) continue;
      const label = getLabel(el);
      const val = ('value' in el && typeof el.value === 'string') ? el.value.slice(0, 80) : '';
      if (!label && !val && el.tagName.toLowerCase() !== 'input' && !el.isContentEditable) continue;
      const id = `e${counter++}`;
      el.setAttribute('data-megnix-id', id);
      elements.push({ id, role: getRole(el), label, value: val });
    }

    const visibleText = (document.body?.innerText || '')
      .replace(/[ \t]+/g, ' ')
      .replace(/\n{3,}/g, '\n\n')
      .trim()
      .slice(0, MAX_TEXT_CHARS);

    return {
      title: document.title || '',
      url: location.href,
      selectedText: String(window.getSelection?.() || ''),
      elements,
      visibleText,
    };
  }

  function findTarget(selector, value) {
    const ref = String(selector || '').trim();
    if (ref) {
      const normalized = /^\d+$/.test(ref) ? `e${ref}` : ref;
      const byRef = document.querySelector(`[data-megnix-id="${normalized}"]`);
      if (byRef) return byRef;
      try {
        const byCss = document.querySelector(ref);
        if (byCss) return byCss;
      } catch (_) {}
    }
    const needle = String(value || selector || '').trim().toLowerCase();
    if (!needle) return null;
    for (const el of document.querySelectorAll('[data-megnix-id], a, button, [role="button"], input, textarea')) {
      if (!isVisible(el)) continue;
      if (getLabel(el).toLowerCase().includes(needle)) return el;
    }
    return null;
  }

  function setNativeValue(el, text) {
    if (el.isContentEditable) {
      el.textContent = text;
    } else {
      const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
      if (setter) setter.call(el, text);
      else el.value = text;
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  api.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg || msg.type !== 'megnix_browser_cmd') return false;
    try {
      const { cmd, selector, value, params } = msg;
      const p = params || {};

      if (cmd === 'snapshot') {
        sendResponse(buildSnapshot());
        return false;
      }

      if (cmd === 'get_selection') {
        const text = String(window.getSelection?.() || '');
        sendResponse({ selectedText: text, message: text ? `Selected text: ${text}` : 'No text is currently selected.' });
        return false;
      }

      if (cmd === 'select_text') {
        const query = String(value || p.text || selector || '').trim();
        if (!query) throw new Error('Missing text to select.');
        const found = window.find(query, false, false, true, false, true, false);
        if (!found) throw new Error(`Could not find text '${query}' on this page.`);
        const sel = window.getSelection();
        if (sel && sel.rangeCount > 0) {
          sel.getRangeAt(0).startContainer.parentElement?.scrollIntoView({ behavior: 'smooth', block: 'center' });
        }
        sendResponse({ selectedText: String(sel || ''), message: `Selected '${String(sel || query)}' on page.` });
        return false;
      }

      if (cmd === 'click') {
        const el = findTarget(selector || p.ref || p.id, value || p.text);
        if (!el) throw new Error(`Could not find element '${selector || value}'. Call snapshot first to get element IDs like e1.`);
        el.scrollIntoView({ behavior: 'instant', block: 'center' });
        el.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true }));
        el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, cancelable: true }));
        el.click();
        sendResponse({ clicked: getLabel(el) || el.tagName, message: `Clicked "${getLabel(el) || el.tagName}".` });
        return false;
      }

      if (cmd === 'type') {
        const targetRef = selector || p.ref || p.id;
        const text = value !== undefined && value !== null ? String(value) : String(p.text || '');
        const el = findTarget(targetRef, '');
        if (!el) throw new Error(`Could not find input element '${targetRef}'. Call snapshot first.`);
        el.scrollIntoView({ behavior: 'instant', block: 'center' });
        el.focus();
        setNativeValue(el, text);
        if (p.submit === true) {
          el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', bubbles: true }));
          el.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', code: 'Enter', bubbles: true }));
          el.form?.requestSubmit?.();
        }
        sendResponse({ typed: text, submitted: Boolean(p.submit), message: `Typed into ${getLabel(el) || el.tagName}.` });
        return false;
      }

      if (cmd === 'scroll') {
        const dir = String(value || p.direction || 'down').toLowerCase();
        if (dir === 'top') window.scrollTo(0, 0);
        else if (dir === 'bottom') window.scrollTo(0, document.body.scrollHeight);
        else if (dir === 'up') window.scrollBy(0, -Math.round(window.innerHeight * 0.8));
        else window.scrollBy(0, Math.round(window.innerHeight * 0.8));
        sendResponse({ direction: dir, scrollY: window.scrollY, message: `Scrolled ${dir}.` });
        return false;
      }

      throw new Error(`Unknown page command '${cmd}'.`);
    } catch (err) {
      sendResponse({ error: String(err?.message || err), message: `Error: ${err?.message || err}` });
      return false;
    }
  });
})();
