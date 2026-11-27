/**
 * Tool Execution & Artifact UI Module
 * 
 * Manages tool result rendering, collapsible tool call blocks,
 * action confirmation cards for sensitive commands, industrial section mapping,
 * and generated document artifact cards (.docx, .xlsx, .pdf) with OS open handlers.
 */

import { escapeHtml } from './markdown_renderer.js';

export const ICONS = {
  speak: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path><path d="M19.07 4.93a10 10 0 0 1 0 14.14"></path></svg>`,
  copy: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"></rect><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path></svg>`,
  retry: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><polyline points="23 4 23 10 17 10"></polyline><polyline points="1 20 1 14 7 14"></polyline><path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10M1 14l4.64 4.36A9 9 0 0 0 20.49 15"></path></svg>`,
  fork: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><line x1="6" y1="3" x2="6" y2="15"></line><circle cx="18" cy="6" r="3"></circle><circle cx="6" cy="18" r="3"></circle><path d="M18 9a9 9 0 0 1-9 9"></path></svg>`,
  continue: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><polyline points="9 18 15 12 9 6"></polyline></svg>`,
  continuing: `<svg class="btn-icon spin" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><line x1="12" y1="2" x2="12" y2="6"></line><line x1="12" y1="18" x2="12" y2="22"></line><line x1="4.93" y1="4.93" x2="7.76" y2="7.76"></line><line x1="16.24" y1="16.24" x2="19.07" y2="19.07"></line><line x1="2" y1="12" x2="6" y2="12"></line><line x1="18" y1="12" x2="22" y2="12"></line><line x1="4.93" y1="19.07" x2="7.76" y2="16.24"></line><line x1="16.24" y1="7.76" x2="19.07" y2="4.93"></line></svg>`,
  export: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8"></path><polyline points="16 6 12 2 8 6"></polyline><line x1="12" y1="2" x2="12" y2="15"></line></svg>`,
  arrowDown: `<svg class="dropdown-arrow" viewBox="0 0 24 24" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-left: 4px; display: inline-block; vertical-align: middle;"><polyline points="6 9 12 15 18 9"></polyline></svg>`,
  txt: `<svg class="dropdown-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 8px; display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline></svg>`,
  docx: `<svg class="dropdown-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 8px; display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline><path d="M8 13h8M8 17h6M8 9h1"></path></svg>`,
  pptx: `<svg class="dropdown-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 8px; display: inline-block; vertical-align: middle;"><rect x="2" y="3" width="20" height="14" rx="2" ry="2"></rect><line x1="8" y1="21" x2="16" y2="21"></line><line x1="12" y1="17" x2="12" y2="21"></line></svg>`,
  xlsx: `<svg class="dropdown-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 8px; display: inline-block; vertical-align: middle;"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"></rect><line x1="3" y1="9" x2="21" y2="9"></line><line x1="3" y1="15" x2="21" y2="15"></line><line x1="9" y1="3" x2="9" y2="21"></line><line x1="15" y1="3" x2="15" y2="21"></line></svg>`,
  csv: `<svg class="dropdown-icon" viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 8px; display: inline-block; vertical-align: middle;"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"></rect><line x1="9" y1="3" x2="9" y2="21"></line><line x1="15" y1="3" x2="15" y2="21"></line><line x1="3" y1="12" x2="21" y2="12"></line></svg>`,
  edit: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"></path><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"></path></svg>`,
  undo: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><polyline points="1 4 1 10 7 10"></polyline><path d="M3.51 15a9 9 0 1 0 2.13-9.36L1 10"></path></svg>`,
  delete: `<svg class="btn-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="margin-right: 6px; display: inline-block; vertical-align: middle;"><polyline points="3 6 5 6 21 6"></polyline><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"></path></svg>`
};

export const FILE_ICONS = {
  pdf: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline><line x1="16" y1="13" x2="8" y2="13"></line><line x1="16" y1="17" x2="8" y2="17"></line><polyline points="10 9 9 9 8 9"></polyline></svg>`,
  txt: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline><line x1="16" y1="13" x2="8" y2="13"></line><line x1="16" y1="17" x2="8" y2="17"></line></svg>`,
  md: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline><line x1="16" y1="13" x2="8" y2="13"></line><line x1="16" y1="17" x2="8" y2="17"></line></svg>`,
  js: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polyline points="16 18 22 12 16 6"></polyline><polyline points="8 6 2 12 8 18"></polyline></svg>`,
  ts: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polyline points="16 18 22 12 16 6"></polyline><polyline points="8 6 2 12 8 18"></polyline></svg>`,
  py: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polyline points="16 18 22 12 16 6"></polyline><polyline points="8 6 2 12 8 18"></polyline></svg>`,
  rs: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><circle cx="12" cy="12" r="9"></circle><path d="M12 2v20M17 5H9.5a3.5 3.5 0 0 0 0 7h5a3.5 3.5 0 0 0 0 7H6"></path></svg>`,
  json: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline><path d="M8 13h8M8 17h6M8 9h1"></path></svg>`,
  html: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><circle cx="12" cy="12" r="10"></circle><line x1="2" y1="12" x2="22" y2="12"></line><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"></path></svg>`,
  css: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M12 22C17.5228 22 22 17.5228 22 12C22 6.47715 17.5228 2 12 2C6.47715 2 2 6.47715 2 12C2 14.7255 3.09032 17.1962 4.85857 19C5.02705 19.1713 5.28181 19.2313 5.51343 19.1542C5.74506 19.0772 5.91898 18.8753 5.96045 18.6341C6.18243 17.3421 6.89279 16.2081 7.91572 15.5458C8.59972 15.103 9.42163 14.85 10.3 14.85H13.7C14.5784 14.85 15.4003 15.103 16.0843 15.5458C17.1072 16.2081 17.8176 17.3421 18.0396 18.6341C18.081 18.8753 18.2549 19.0772 18.4866 19.1542C18.7182 19.2313 18.973 19.1713 19.1414 19C20.9097 17.1962 22 14.7255 22 12C22 6.47715 17.5228 2 12 2C6.47715 2 2 6.47715 2 12C2 17.5228 6.47715 22 12 22Z"></path></svg>`,
  m4a: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  mp3: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  wav: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  flac: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  ogg: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  aac: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M9 18V5l12-2v13"></path><circle cx="6" cy="18" r="3"></circle><circle cx="18" cy="16" r="3"></circle></svg>`,
  mp4: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  mkv: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  avi: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  mov: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  wmv: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  webm: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  flv: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><polygon points="23 7 16 12 23 17 23 7"></polygon><rect x="1" y="5" width="15" height="14" rx="2" ry="2"></rect></svg>`,
  error: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle; color: #ef4444;"><path d="M10.29 3.86L1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z"></path><line x1="12" y1="9" x2="12" y2="13"></line><line x1="12" y1="17" x2="12.01" y2="17"></line></svg>`,
  default: `<svg class="file-icon-svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: inline-block; vertical-align: middle;"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path><polyline points="14 2 14 8 20 8"></polyline></svg>`
};

export const pendingCommands = new Map();

export function formatToolResultOutput(rawResult) {
  if (rawResult === null || rawResult === undefined) {
    return "[No output produced by tool]";
  }

  let obj = rawResult;
  if (typeof rawResult === 'string') {
    const trimmed = rawResult.trim();
    if (!trimmed) return "[No output produced by tool]";
    if ((trimmed.startsWith('{') && trimmed.endsWith('}')) || (trimmed.startsWith('[') && trimmed.endsWith(']'))) {
      try {
        obj = JSON.parse(trimmed);
      } catch (e) {
        return trimmed;
      }
    } else {
      return trimmed;
    }
  }

  if (typeof obj !== 'object' || obj === null) {
    return String(obj);
  }

  let target = obj;
  let explicitError = obj.error || null;
  let explicitMessage = obj.message || null;

  if (obj.result !== undefined && obj.result !== null) {
    target = obj.result;
  } else if (obj.data !== undefined && obj.data !== null) {
    target = obj.data;
  }

  if (typeof target === 'string') {
    const trimmed = target.trim();
    if (trimmed) return trimmed;
  }

  if (typeof target === 'object' && target !== null) {
    if (Array.isArray(target)) {
      if (target.length === 0) return "[] (0 items returned)";
      return JSON.stringify(target, null, 2);
    }

    if (target.sources && Array.isArray(target.sources)) {
      if (target.sources.length === 0) {
        return target.query ? `No search results found for: "${target.query}"` : "No search results found.";
      }
      return target.sources.map((s, idx) => 
        `[${idx + 1}] ${s.title || 'Untitled'}\nURL: ${s.url || 'N/A'}${s.snippet ? '\nSnippet: ' + s.snippet : ''}`
      ).join('\n\n');
    }

    if (target.stdout !== undefined || target.stderr !== undefined) {
      let out = "";
      if (target.stdout) out += target.stdout;
      if (target.stderr) out += (out ? "\n[STDERR]\n" : "") + target.stderr;
      if (out.trim()) return out;
    }

    if (target.buffer !== undefined && String(target.buffer).trim()) return String(target.buffer);
    if (target.output !== undefined && String(target.output).trim()) return String(target.output);
    if (target.content !== undefined && String(target.content).trim()) return String(target.content);
    if (target.text !== undefined && String(target.text).trim()) return String(target.text);

    if (explicitError || target.error) {
      const errStr = explicitError || target.error;
      const msgStr = target.message || explicitMessage || '';
      return `Error: ${errStr}${msgStr && msgStr !== errStr ? '\nDetails: ' + msgStr : ''}`;
    }

    const keys = Object.keys(target);
    if (keys.length > 0) {
      if (keys.length === 1 && keys[0] === 'message' && typeof target.message === 'string') {
        return target.message;
      }
      return JSON.stringify(target, null, 2);
    }
  }

  if (explicitError) return `Error: ${explicitError}`;
  if (explicitMessage) return explicitMessage;
  return JSON.stringify(obj, null, 2);
}

export function renderToolsGroupBlock(tools, container) {
  if (!tools || tools.length === 0 || !container) return;

  const contentWrapper = container.querySelector(".message-content") || container;
  const toolElements = [];

  tools.forEach(tool => {
    let res = null;
    try {
      res = JSON.parse(tool.tool_result);
    } catch (e) {
      console.warn("Failed to parse tool result:", e);
    }

    const details = document.createElement('details');
    details.className = 'tool-call-block';

    let actionName = tool.tool_name;
    if (actionName) {
      actionName = actionName.charAt(0).toUpperCase() + actionName.slice(1);
    }

    const isSuccess = tool.status === "Success";
    const statusPrefix = isSuccess ? "[v]" : "[x]";

    details.innerHTML = `
      <summary>${statusPrefix} ${escapeHtml(actionName)}</summary>
      <pre><code></code></pre>
    `;

    const pre = details.querySelector('pre code');
    if (pre) {
      pre.textContent = formatToolResultOutput(res || tool.tool_result);
    }

    toolElements.push(details);
  });

  const firstChild = contentWrapper.firstChild;
  toolElements.forEach(el => {
    if (firstChild) {
      contentWrapper.insertBefore(el, firstChild);
    } else {
      contentWrapper.appendChild(el);
    }
  });
}

export function mapBlocksToIndustrialSections(blocks) {
  return (blocks || []).map((block, index) => {
    const section = {
      id: index + 1,
      importance: "optional"
    };

    if (block.type === 'text' || !block.type) {
      section.type = "text";
      section.content = {
        text: block.content || block.text || "",
        style: block.style || "body"
      };
    } else if (block.type === 'table') {
      section.type = "table";
      section.content = {
        headers: block.headers || [],
        rows: block.rows || []
      };
    } else {
      section.type = "text";
      section.content = {
        text: typeof block.content === 'string' ? block.content : JSON.stringify(block),
        style: "body"
      };
    }
    return section;
  });
}

export function showConfirmationCard(instruction, commands) {
  if (typeof document === 'undefined') return;
  const chatHistory = document.getElementById('chat-history');
  if (!chatHistory) return;

  const cardId = 'confirm-' + Date.now();
  pendingCommands.set(cardId, commands);

  const card = document.createElement('div');
  card.className = 'confirmation-card assistant-message';
  card.id = cardId;

  card.innerHTML = `
    <div class="confirmation-header">System Action Detected</div>
    <div class="confirmation-body">
      AI wants to: <strong>${escapeHtml(instruction)}</strong>
      <div class="cmd-preview">${commands.map(c => `<code>${c.name}</code>`).join(' ')}</div>
    </div>
    <div class="confirmation-actions">
      <button class="confirm-btn ca-approve-trigger" data-card-id="${cardId}">Approve</button>
      <button class="cancel-btn ca-reject-trigger" data-card-id="${cardId}">Cancel</button>
    </div>
  `;

  chatHistory.appendChild(card);
  if (typeof window !== 'undefined' && typeof window.scrollToBottom === 'function') {
    window.scrollToBottom();
  }

  const appState = typeof window !== 'undefined' ? window.AppState : null;
  const uiState = typeof window !== 'undefined' ? window.UI_STATE : null;
  if (appState && uiState && appState.state !== uiState.COMMAND_PENDING) {
    appState.transition(uiState.COMMAND_PENDING);
  }
}

export function approveCommands(cardId) {
  console.log('[APPROVE] Button clicked for:', cardId);

  const commands = pendingCommands.get(cardId);
  pendingCommands.delete(cardId);

  const card = document.getElementById(cardId);
  if (card) {
    card.innerHTML = `<div class="confirmation-body"><em>Execution Approved.</em></div>`;
    setTimeout(() => card.remove(), 2000);
  }

  const appState = typeof window !== 'undefined' ? window.AppState : null;
  const uiState = typeof window !== 'undefined' ? window.UI_STATE : null;

  if (!commands || commands.length === 0) {
    console.error('[APPROVE] No commands found for cardId:', cardId);
    if (typeof window !== 'undefined' && typeof window.showToast === 'function') {
      window.showToast('No commands to execute', 'error');
    }
    if (appState && uiState) {
      appState.forceState(uiState.IDLE);
    }
    return;
  }

  const instruction = commands.length === 1
    ? `Execute ${commands[0].name}`
    : `Execute ${commands.length} commands`;

  if (appState && uiState) {
    appState.setPendingJob(instruction, commands);
    console.log('[APPROVE] Transitioning to EXECUTING');
    appState.transition(uiState.EXECUTING);
  }
}

export function rejectCommands(cardId) {
  pendingCommands.delete(cardId);

  const card = document.getElementById(cardId);
  if (card) {
    card.innerHTML = `<div class="confirmation-body"><em>Execution Cancelled.</em></div>`;
    setTimeout(() => card.remove(), 2000);
  }
  const appState = typeof window !== 'undefined' ? window.AppState : null;
  const uiState = typeof window !== 'undefined' ? window.UI_STATE : null;
  if (appState && uiState) {
    appState.transition(uiState.IDLE);
  }
}

export function getGeneratedDocumentMeta(payload) {
  if (typeof payload === 'string') {
    const ext = payload.split('.').pop()?.toLowerCase() || 'docx';
    return { path: payload, format: ext, label: ext.toUpperCase() };
  }
  return {
    path: payload?.path || '',
    format: (payload?.format || 'docx').toLowerCase(),
    label: payload?.label || ((payload?.format || 'docx').toUpperCase()),
  };
}

export function appendGeneratedDocumentCard(path, format, label) {
  if (typeof document === 'undefined') return;
  const chatHistory = document.getElementById('chat-history');
  if (!chatHistory || !path) return;

  const fileName = path.split(/[\\/]/).pop() || path;
  const title = fileName
    .replace(new RegExp(`\\.${format}$`, 'i'), '')
    .replace(/_[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/i, '')
    .replace(/_[a-f0-9]{32}$/i, '')
    .replace(/_/g, ' ');

  const wrapper = document.createElement('div');
  wrapper.className = 'message assistant';

  const content = document.createElement('div');
  content.className = 'message-content';
  content.style.background = 'transparent';
  content.style.border = 'none';
  content.style.padding = '0';

  const card = document.createElement('div');
  card.className = 'pdf-card';
  card.style.background = 'var(--bg-secondary, #2a2b32)';
  card.style.border = '1px solid rgba(255, 255, 255, 0.08)';
  card.style.borderRadius = '12px';
  card.style.padding = '16px';
  card.style.marginTop = '10px';
  card.style.cursor = 'pointer';
  card.style.width = 'fit-content';
  card.style.minWidth = '300px';
  card.style.maxWidth = '100%';
  card.style.display = 'flex';
  card.style.alignItems = 'center';
  card.style.justifyContent = 'space-between';
  card.style.gap = '20px';
  card.style.transition = 'all 0.2s ease';

  const doOpen = () => {
    if (typeof window !== 'undefined' && typeof window.openDocument === 'function') {
      window.openDocument(path);
    }
  };

  card.addEventListener('click', doOpen);
  card.addEventListener('mouseenter', () => {
    card.style.background = 'var(--bg-tertiary, #35363e)';
  });
  card.addEventListener('mouseleave', () => {
    card.style.background = 'var(--bg-secondary, #2a2b32)';
  });

  const left = document.createElement('div');
  left.style.display = 'flex';
  left.style.alignItems = 'center';
  left.style.gap = '15px';
  left.style.overflow = 'hidden';

  const iconWrap = document.createElement('div');
  iconWrap.style.background = 'rgba(0, 212, 255, 0.1)';
  iconWrap.style.padding = '12px';
  iconWrap.style.borderRadius = '10px';
  iconWrap.style.flexShrink = '0';
  iconWrap.style.display = 'flex';
  iconWrap.style.alignItems = 'center';
  iconWrap.style.justifyContent = 'center';
  iconWrap.innerHTML = format === 'docx' ? ICONS.docx : format === 'xlsx' ? ICONS.xlsx : '<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2" style="display:inline-block;vertical-align:middle;"><rect x="2" y="2" width="20" height="20" rx="2.18" ry="2.18"></rect><line x1="7" y1="2" x2="7" y2="22"></line><line x1="17" y1="2" x2="17" y2="22"></line><line x1="2" y1="12" x2="22" y2="12"></line><line x1="2" y1="7" x2="7" y2="7"></line><line x1="2" y1="17" x2="7" y2="17"></line><line x1="17" y1="17" x2="22" y2="17"></line><line x1="17" y1="7" x2="22" y2="7"></line></svg>';

  const meta = document.createElement('div');
  meta.style.overflow = 'hidden';

  const heading = document.createElement('h4');
  heading.style.margin = '0';
  heading.style.color = '#fff';
  heading.style.fontSize = '0.95rem';
  heading.style.fontWeight = '500';
  heading.style.whiteSpace = 'nowrap';
  heading.style.overflow = 'hidden';
  heading.style.textOverflow = 'ellipsis';
  heading.title = title;
  heading.textContent = title;

  const sub = document.createElement('p');
  sub.style.margin = '4px 0 0 0';
  sub.style.color = '#888';
  sub.style.fontSize = '0.8rem';
  sub.textContent = `${label} Document`;

  meta.appendChild(heading);
  meta.appendChild(sub);
  left.appendChild(iconWrap);
  left.appendChild(meta);

  const openBtn = document.createElement('button');
  openBtn.style.background = 'rgba(0, 212, 255, 0.15)';
  openBtn.style.border = 'none';
  openBtn.style.color = '#00d4ff';
  openBtn.style.padding = '6px 14px';
  openBtn.style.borderRadius = '6px';
  openBtn.style.cursor = 'pointer';
  openBtn.style.fontSize = '0.85rem';
  openBtn.style.fontWeight = '500';
  openBtn.style.flexShrink = '0';
  openBtn.textContent = 'Open';
  openBtn.addEventListener('click', (event) => {
    event.stopPropagation();
    doOpen();
  });

  card.appendChild(left);
  card.appendChild(openBtn);
  content.appendChild(card);
  wrapper.appendChild(content);
  chatHistory.appendChild(wrapper);
  if (typeof window !== 'undefined' && typeof window.scrollToBottom === 'function') {
    window.scrollToBottom();
  }
}

// Global exposure
if (typeof window !== 'undefined') {
  window.formatToolResultOutput = formatToolResultOutput;
  window.renderToolsGroupBlock = renderToolsGroupBlock;
  window.mapBlocksToIndustrialSections = mapBlocksToIndustrialSections;
  window.showConfirmationCard = showConfirmationCard;
  window.approveCommands = approveCommands;
  window.rejectCommands = rejectCommands;
  window.getGeneratedDocumentMeta = getGeneratedDocumentMeta;
  window.appendGeneratedDocumentCard = appendGeneratedDocumentCard;
  window.ICONS = ICONS;
  window.FILE_ICONS = FILE_ICONS;
  window.pendingCommands = pendingCommands;
}
