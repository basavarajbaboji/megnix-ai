/**
 * File Attachments & Media Ingestion Module
 * Handles file dialogs, drag-and-drop media ingestion, attachment preview chips,
 * file reading utilities, and background upload progress tracking.
 * Extracted from main.js into a modular component.
 */

import { setSearchMode } from './web_search.js';

const ipcInvoke = (...args) => {
  const fn = window.ipcInvoke || window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
  if (typeof fn === 'function') return fn(...args);
  return Promise.reject(new Error('[ATTACH] Tauri invoke is not available'));
};

const listen = (...args) => {
  const fn = window.customListen || window.listen || window.__TAURI__?.event?.listen;
  if (typeof fn === 'function') return fn(...args);
  return Promise.resolve(() => {});
};

const showToast = (msg, type = 'info') => {
  if (typeof window.showToast === 'function') {
    window.showToast(msg, type);
  } else {
    console.log(`[TOAST ${type}] ${msg}`);
  }
};

// Global attachment state
export const attachedFiles = [];
export const activeIngests = new Map();
let pendingSend = null;
let attachmentPreview = null;
let currentDeps = {};

export function getAttachedFiles() {
  return attachedFiles;
}

export function clearAttachedFiles() {
  attachedFiles.length = 0;
  if (typeof window !== 'undefined' && Array.isArray(window.attachedFiles)) {
    window.attachedFiles.length = 0;
  }
  const preview = getAttachmentPreview();
  if (preview) {
    preview.innerHTML = '';
  }
}

function getAttachmentPreview() {
  if (!attachmentPreview || !attachmentPreview.isConnected) {
    attachmentPreview = document.getElementById('attachment-preview');
  }
  return attachmentPreview;
}

// Progress display
export function showRequestUploadProgress(percent) {
  let progressEl = document.getElementById('request-upload-progress');
  if (!progressEl) {
    progressEl = document.createElement('div');
    progressEl.id = 'request-upload-progress';
    progressEl.style.position = 'absolute';
    progressEl.style.bottom = '100%';
    progressEl.style.left = '16px';
    progressEl.style.right = '16px';
    progressEl.style.background = 'rgba(15, 23, 42, 0.9)';
    progressEl.style.border = '1px solid rgba(56, 189, 248, 0.2)';
    progressEl.style.borderRadius = '8px';
    progressEl.style.padding = '10px 16px';
    progressEl.style.marginBottom = '12px';
    progressEl.style.zIndex = '1000';
    progressEl.style.display = 'flex';
    progressEl.style.flexDirection = 'column';
    progressEl.style.gap = '8px';
    progressEl.style.backdropFilter = 'blur(8px)';
    progressEl.style.boxShadow = '0 4px 20px rgba(0, 0, 0, 0.4)';
    progressEl.style.transition = 'all 0.3s ease';

    progressEl.innerHTML = `
      <div style="display: flex; justify-content: space-between; font-size: 12px; color: #94a3b8;">
        <span>Uploading attachments to AI...</span>
        <span class="progress-percent" style="color: #38bdf8; font-weight: bold;">0%</span>
      </div>
      <div style="width: 100%; height: 6px; background: rgba(255, 255, 255, 0.05); border-radius: 3px; overflow: hidden;">
        <div class="progress-bar-fill" style="width: 0%; height: 100%; background: linear-gradient(90deg, #38bdf8, #818cf8); transition: width 0.1s ease; border-radius: 3px;"></div>
      </div>
    `;

    const chatInput = document.getElementById('chat-input');
    if (chatInput && chatInput.parentNode) {
      chatInput.parentNode.style.position = 'relative';
      chatInput.parentNode.appendChild(progressEl);
    }
  }

  const percentEl = progressEl.querySelector('.progress-percent');
  const fillEl = progressEl.querySelector('.progress-bar-fill');
  if (percentEl) percentEl.textContent = `${percent}%`;
  if (fillEl) fillEl.style.width = `${percent}%`;
}

export function hideRequestUploadProgress() {
  const progressEl = document.getElementById('request-upload-progress');
  if (progressEl) {
    progressEl.style.opacity = '0';
    progressEl.style.transform = 'translateY(10px)';
    setTimeout(() => progressEl.remove(), 300);
  }
}

export function updateDeferredUploadProgress() {
  const progressEl = document.getElementById('request-upload-progress');
  if (!progressEl) return;

  const ingests = (typeof window !== 'undefined' && window.activeIngests) ? window.activeIngests : activeIngests;
  if (!ingests || ingests.size === 0) {
    return;
  }

  let isGeminiUpload = false;
  let isAudioSTT = false;
  let isDocPDF = false;
  let isImageOCR = false;
  let uploadPercent = 0;
  const activeCount = ingests.size;

  const currentModel = currentDeps.getCurrentModel ? currentDeps.getCurrentModel() : (typeof window !== 'undefined' ? window.currentModel : null);
  const modelProviderMap = currentDeps.getModelProviderMap ? currentDeps.getModelProviderMap() : (typeof window !== 'undefined' ? window.modelProviderMap : null);

  for (const entry of ingests.values()) {
    const ext = entry.file.name.split('.').pop().toLowerCase();
    const isGemini = modelProviderMap && modelProviderMap.get && (modelProviderMap.get(currentModel) === 'gemini');
    if (isGemini) {
      isGeminiUpload = true;
      const match = entry.badge && entry.badge.textContent ? entry.badge.textContent.match(/\d+/) : null;
      if (match) {
        uploadPercent += parseInt(match[0], 10);
      }
    } else {
      if (['mp3', 'wav', 'm4a', 'flac', 'ogg', 'aac'].includes(ext)) {
        isAudioSTT = true;
      } else if (['pdf', 'doc', 'docx', 'ppt', 'pptx', 'xls', 'xlsx', 'txt', 'csv'].includes(ext)) {
        isDocPDF = true;
      } else if (['png', 'jpg', 'jpeg', 'webp', 'gif'].includes(ext)) {
        isImageOCR = true;
      }
    }
  }

  const percentEl = progressEl.querySelector('.progress-percent');
  const fillEl = progressEl.querySelector('.progress-bar-fill');
  const labelEl = progressEl.querySelector('span');
  const barContainer = progressEl.querySelector('div:nth-child(2)');

  if (isGeminiUpload) {
    const avgPercent = Math.round(uploadPercent / activeCount);
    if (labelEl) labelEl.textContent = `Uploading attachments to Gemini...`;
    if (percentEl) percentEl.textContent = `${avgPercent}%`;
    if (fillEl) fillEl.style.width = `${avgPercent}%`;
    if (barContainer) barContainer.style.display = 'block';
  } else {
    let statusText = 'Processing attachments locally...';
    if (isAudioSTT) {
      statusText = 'Transcribing audio...';
    } else if (isDocPDF) {
      statusText = 'Extracting document text...';
    } else if (isImageOCR) {
      statusText = 'Analyzing image (OCR)...';
    }
    if (labelEl) labelEl.textContent = statusText;
    if (percentEl) percentEl.textContent = '';
    if (barContainer) barContainer.style.display = 'none';
  }
}

// Ingest attachment in background
export async function ingestAttachment(file, itemElement) {
  file.status = 'processing';

  const progressBadge = document.createElement('span');
  progressBadge.className = 'attach-progress-badge';
  progressBadge.style.fontSize = '10px';
  progressBadge.style.marginLeft = '8px';
  progressBadge.style.color = '#38bdf8';

  const ext = (file.name || '').split('.').pop().toLowerCase();
  let initialText = '(Processing...)';
  if (['mp3', 'wav', 'm4a', 'flac', 'ogg', 'aac'].includes(ext)) {
    initialText = '(Transcribing...)';
  } else if (['pdf', 'doc', 'docx', 'ppt', 'pptx', 'xls', 'xlsx', 'txt', 'csv'].includes(ext)) {
    initialText = '(Extracting...)';
  } else if (['png', 'jpg', 'jpeg', 'webp', 'gif'].includes(ext)) {
    initialText = '(Analyzing...)';
  }
  progressBadge.textContent = initialText;
  itemElement.appendChild(progressBadge);

  activeIngests.set(file.path, { badge: progressBadge, file });
  if (typeof window !== 'undefined' && window.activeIngests) {
    window.activeIngests.set(file.path, { badge: progressBadge, file });
  }

  try {
    const activeSel = (typeof window !== 'undefined' && typeof window.getActiveModelSelection === 'function')
      ? window.getActiveModelSelection()
      : null;
    const selectedModel = activeSel ? activeSel.modelId : (currentDeps.resolveSelectedModelId
      ? currentDeps.resolveSelectedModelId()
      : (typeof window !== 'undefined' && typeof window.resolveSelectedModelId === 'function'
        ? window.resolveSelectedModelId()
        : null));

    const currentModel = currentDeps.getCurrentModel ? currentDeps.getCurrentModel() : (typeof window !== 'undefined' ? window.currentModel : null);
    const modelProviderMap = currentDeps.getModelProviderMap ? currentDeps.getModelProviderMap() : (typeof window !== 'undefined' ? window.modelProviderMap : null);
    const provider = activeSel ? activeSel.provider : ((modelProviderMap && modelProviderMap.get) ? (modelProviderMap.get(currentModel) || null) : null);

    console.log('[STT_DEBUG] Invoking process_attached_files for path:', file.originalPath || file.path);
    const result = await ipcInvoke('process_attached_files', {
      paths: [file.originalPath || file.path],
      model: selectedModel,
      provider: provider
    });
    console.log('[STT_DEBUG] Ingest result received:', result);

    if (result && (result.markdown || (result.images && result.images.length > 0))) {
      file.markdown = result.markdown || '';
      file.images = result.images || [];
      file.status = 'done';
      progressBadge.style.color = '#4ade80';
      progressBadge.textContent = '(Ready)';
    } else {
      console.warn('[STT_DEBUG] Ingest returned no context:', result);
      throw new Error('Empty processing result');
    }
  } catch (err) {
    console.error('[STT_DEBUG] Failed to ingest file:', file.path, err);
    file.status = 'error';
    file.error = err.message || String(err);
    progressBadge.style.color = '#f87171';
    progressBadge.textContent = '(Failed)';
    showToast(`Ingest failed for ${file.name}: ${err}`, 'error');
  } finally {
    activeIngests.delete(file.path);
    if (typeof window !== 'undefined' && window.activeIngests) {
      window.activeIngests.delete(file.path);
    }
    if (file.status === 'done') {
      setTimeout(() => {
        if (progressBadge.parentNode) {
          progressBadge.remove();
        }
      }, 3000);
    }
    const currentPendingSend = (typeof window !== 'undefined' && window.pendingSend) ? window.pendingSend : pendingSend;
    if (currentPendingSend) {
      updateDeferredUploadProgress();
      const currentActive = (typeof window !== 'undefined' && window.activeIngests) ? window.activeIngests : activeIngests;
      if (!currentActive || currentActive.size === 0) {
        const pending = currentPendingSend;
        pendingSend = null;
        if (typeof window !== 'undefined') window.pendingSend = null;
        hideRequestUploadProgress();
        const chatInput = document.getElementById('chat-input');
        const actionBtn = document.getElementById('action-btn');
        if (chatInput) chatInput.disabled = false;
        if (actionBtn) actionBtn.disabled = false;
        if (chatInput) chatInput.value = pending.content;
        if (typeof window.sendMessage === 'function') {
          window.sendMessage();
        } else if (currentDeps.sendMessage) {
          currentDeps.sendMessage();
        }
      }
    }
  }
}

// Add attachment item preview chip
export function addAttachmentPreview(file, isImage) {
  const preview = getAttachmentPreview();
  if (!preview) return;

  const item = document.createElement('div');
  item.className = 'attachment-item';

  if (isImage) {
    const img = document.createElement('img');
    if (file.path && window.__TAURI__?.core?.convertFileSrc) {
      img.src = window.__TAURI__.core.convertFileSrc(file.originalPath || file.path);
    } else if (file instanceof Blob || file instanceof File) {
      img.src = URL.createObjectURL(file);
    }
    item.appendChild(img);
  } else {
    const icon = document.createElement('span');
    let iconChar = '📄';
    const ext = (file.name || '').split('.').pop().toLowerCase();
    if ((file.type && file.type.startsWith('video/')) || ['mp4', 'mkv', 'avi', 'mov', 'wmv', 'webm', 'flv'].includes(ext)) {
      iconChar = '🎥';
    } else if ((file.type && file.type.startsWith('audio/')) || ['mp3', 'wav', 'm4a', 'flac', 'ogg', 'aac'].includes(ext)) {
      iconChar = '🎵';
    } else if (['pdf', 'doc', 'docx', 'ppt', 'pptx', 'xls', 'xlsx', 'txt', 'csv'].includes(ext)) {
      iconChar = '📑';
    }
    icon.textContent = iconChar;
    item.appendChild(icon);
  }

  const name = document.createElement('span');
  name.textContent = (file.name || '').length > 20 ? file.name.substring(0, 17) + '...' : (file.name || 'File');
  item.appendChild(name);

  const removeBtn = document.createElement('button');
  removeBtn.className = 'remove-attach';
  removeBtn.innerHTML = '×';
  removeBtn.onclick = () => {
    const index = attachedFiles.indexOf(file);
    if (index > -1) attachedFiles.splice(index, 1);
    if (typeof window !== 'undefined' && Array.isArray(window.attachedFiles)) {
      const gIndex = window.attachedFiles.indexOf(file);
      if (gIndex > -1) window.attachedFiles.splice(gIndex, 1);
    }
    item.remove();
  };
  item.appendChild(removeBtn);

  preview.appendChild(item);

  if (file.path) {
    ingestAttachment(file, item);
  }
}

// Handle file paths from native Tauri file dialogs
export async function handleFilePaths(paths, isImage = false) {
  if (!paths) return;
  const pathArray = Array.isArray(paths) ? paths : [paths];

  for (const path of pathArray) {
    try {
      const fileInfo = await ipcInvoke('get_file_metadata', { path });
      const ext = fileInfo.name.split('.').pop().toLowerCase();
      const uniquePath = `${fileInfo.path}?nocache=${Date.now()}`;

      const dummyFile = {
        path: uniquePath,
        originalPath: fileInfo.path,
        name: fileInfo.name,
        size: fileInfo.size,
        type: isImage ? `image/${ext}` : (ext === 'pdf' ? 'application/pdf' : `application/${ext}`),
        slice: () => {}
      };

      attachedFiles.push(dummyFile);
      if (typeof window !== 'undefined' && Array.isArray(window.attachedFiles) && !window.attachedFiles.includes(dummyFile)) {
        window.attachedFiles.push(dummyFile);
      }

      addAttachmentPreview(dummyFile, isImage);
    } catch (e) {
      console.error('Failed to get metadata for path:', path, e);
      showToast(`Failed to attach file: ${path}`, 'error');
    }
  }
}

// Handle file selections from DOM input elements
export function handleFiles(files, isImage = false) {
  Array.from(files).forEach((file) => {
    attachedFiles.push(file);
    if (typeof window !== 'undefined' && Array.isArray(window.attachedFiles) && !window.attachedFiles.includes(file)) {
      window.attachedFiles.push(file);
    }
    addAttachmentPreview(file, isImage);
  });
}

// Generate file tree representation
export function generateFileTree(files) {
  const tree = {};

  files.forEach((file) => {
    const path = file.webkitRelativePath || file.name || 'file';
    const parts = path.split('/');
    let current = tree;

    parts.forEach((part, i) => {
      if (i === parts.length - 1) {
        if (!current._files) current._files = [];
        current._files.push({ name: part, size: file.size });
      } else {
        if (!current[part]) current[part] = {};
        current = current[part];
      }
    });
  });

  return treeToString(tree);
}

export function treeToString(node, indent = '') {
  let result = '';
  const dirs = Object.keys(node).filter((k) => k !== '_files').sort();
  const fileList = node._files || [];

  dirs.forEach((dir) => {
    result += `${indent}📁 ${dir}/\n`;
    result += treeToString(node[dir], indent + '  ');
  });

  fileList.slice(0, 10).forEach((f) => {
    result += `${indent}📄 ${f.name}\n`;
  });
  if (fileList.length > 10) {
    result += `${indent}... and ${fileList.length - 10} more files\n`;
  }

  return result;
}

export function readFileAsText(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => resolve(e.target.result);
    reader.onerror = (e) => reject(e);
    reader.readAsText(file);
  });
}

export function readFileAsBase64(file) {
  if (file.originalPath) {
    return ipcInvoke('read_file_base64', { path: file.originalPath });
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => {
      const base64 = e.target.result.split(',')[1];
      resolve(base64);
    };
    reader.onerror = (e) => reject(e);
    reader.readAsDataURL(file);
  });
}

// Initialize File Attachments Subsystem
export function initFileAttachments(deps = {}) {
  currentDeps = deps;

  // Sync window global for seamless interoperability
  if (typeof window !== 'undefined') {
    if (!window.attachedFiles) window.attachedFiles = attachedFiles;
    if (!window.activeIngests) window.activeIngests = activeIngests;
    window.handleFilePaths = handleFilePaths;
    window.handleFiles = handleFiles;
    window.addAttachmentPreview = addAttachmentPreview;
    window.showRequestUploadProgress = showRequestUploadProgress;
    window.hideRequestUploadProgress = hideRequestUploadProgress;
    window.updateDeferredUploadProgress = updateDeferredUploadProgress;
    window.ingestAttachment = ingestAttachment;
    window.generateFileTree = generateFileTree;
    window.readFileAsText = readFileAsText;
    window.readFileAsBase64 = readFileAsBase64;
    window.clearAttachedFiles = clearAttachedFiles;
  }

  // Listen to media-progress events from backend extraction pipeline
  listen('media-progress', (event) => {
    const { source, stage, percent } = event.payload || {};
    const ingests = (typeof window !== 'undefined' && window.activeIngests) ? window.activeIngests : activeIngests;
    if (ingests) {
      for (const [, entry] of ingests.entries()) {
        if (entry.file.name === source) {
          if (stage === 'Uploading to Gemini') {
            entry.badge.textContent = `(Uploading ${percent}%)`;
          } else {
            entry.badge.textContent = '(Processing...)';
          }
          entry.badge.title = `${stage} (${percent}%)`;
        }
      }
    }
  });

  // Listen to request upload progress events
  listen('upload-progress', (event) => {
    const { querySessionId, percent } = event.payload || {};
    const currentQuerySessionId = currentDeps.getCurrentQuerySessionId
      ? currentDeps.getCurrentQuerySessionId()
      : (typeof window !== 'undefined' ? window.currentQuerySessionId : null);
    if (querySessionId === currentQuerySessionId) {
      showRequestUploadProgress(percent);
    }
  });

  function bindAttachMenu() {
    const attachBtn = document.getElementById('attach-btn');
    const attachMenu = document.getElementById('attach-menu');
    const attachOptions = document.querySelectorAll('.attach-option');

    if (attachBtn && attachMenu) {
      attachBtn.onclick = (e) => {
        e.stopPropagation();
        attachMenu.classList.toggle('show');
      };

      document.addEventListener('click', () => {
        attachMenu.classList.remove('show');
      });

      attachOptions.forEach((option) => {
        option.onclick = async (e) => {
          e.stopPropagation();
          const type = option.dataset.type;
          attachMenu.classList.remove('show');

          try {
            if (type === 'web-search-mode') {
              setSearchMode('web');
              return;
            } else if (type === 'deep-search-mode') {
              setSearchMode('deep');
              return;
            } else if (type === 'research-mode') {
              setSearchMode('research');
              return;
            }

            const dialog = window.__TAURI__?.dialog;
            if (!dialog?.open) return;

            if (type === 'image') {
              const paths = await dialog.open({
                filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
                multiple: true,
                title: 'Select Image(s)'
              });
              if (paths) await handleFilePaths(paths, true);
            } else if (type === 'document') {
              const paths = await dialog.open({
                filters: [{ name: 'Documents', extensions: ['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'txt'] }],
                multiple: true,
                title: 'Select Document(s)'
              });
              if (paths) await handleFilePaths(paths);
            } else if (type === 'audio') {
              const paths = await dialog.open({
                filters: [{ name: 'Audio Files', extensions: ['mp3', 'wav', 'm4a', 'flac', 'ogg', 'aac'] }],
                multiple: true,
                title: 'Select Audio(s)'
              });
              if (paths) await handleFilePaths(paths);
            } else if (type === 'video') {
              const paths = await dialog.open({
                filters: [{ name: 'Video Files', extensions: ['mp4', 'mkv', 'avi', 'mov', 'wmv', 'webm', 'flv'] }],
                multiple: true,
                title: 'Select Video(s)'
              });
              if (paths) await handleFilePaths(paths);
            } else if (type === 'file') {
              const paths = await dialog.open({
                multiple: true,
                title: 'Select File(s)'
              });
              if (paths) await handleFilePaths(paths);
            } else if (type === 'folder') {
              const paths = await dialog.open({
                directory: true,
                multiple: true,
                title: 'Select Folder(s)'
              });
              if (paths) await handleFilePaths(paths);
            }
          } catch (dialogErr) {
            console.error('Failed to open Tauri file dialog:', dialogErr);
          }
        };
      });
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', bindAttachMenu);
  } else {
    bindAttachMenu();
  }
}
