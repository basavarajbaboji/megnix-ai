// ============================================================
// LIVE CANVAS CONTROLLER (Monaco Editor & Sync)
// ============================================================

window.canvasHistory = [];
window.canvasHistoryIndex = -1;
window.monacoEditor = null;
let monacoBootstrapPromise = null;
let typingTimer = null;
let lastPushedContent = null;

function renderCanvasPreview(code) {
    const container = document.getElementById('sandbox-preview-container');
    if (!container) return;
    
    container.innerHTML = '';
    
    const iframe = document.createElement('iframe');
    iframe.style.width = '100%';
    iframe.style.height = '100%';
    iframe.style.border = 'none';
    iframe.style.backgroundColor = '#ffffff';
    iframe.style.display = 'block';
    iframe.sandbox = 'allow-scripts';

    const sanitizedMarkup = window.Security?.sanitizeHTML
        ? window.Security.sanitizeHTML(code)
        : code;

    const safeHtml = `
        <!DOCTYPE html>
        <html class="dark">
        <head>
            <meta charset="UTF-8">
            <meta name="viewport" content="width=device-width, initial-scale=1.0">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src https://cdn.tailwindcss.com; style-src 'unsafe-inline'; img-src data: blob: https: http:; font-src data: https:; connect-src 'none'; frame-src 'none'; media-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none';">
            <script src="https://cdn.tailwindcss.com"></script>
            <style>
                body { margin: 0; padding: 16px; font-family: ui-sans-serif, system-ui, sans-serif; }
                ::-webkit-scrollbar { width: 8px; height: 8px; }
                ::-webkit-scrollbar-track { background: transparent; }
                ::-webkit-scrollbar-thumb { background: #cbd5e1; border-radius: 4px; }
            </style>
        </head>
        <body class="bg-gray-900 text-white min-h-screen">
            ${sanitizedMarkup}
        </body>
        </html>
    `;
    iframe.srcdoc = safeHtml;
    container.appendChild(iframe);
}

function initMonacoIfNeeded() {
    if (monacoBootstrapPromise) return monacoBootstrapPromise;

    monacoBootstrapPromise = new Promise(async (resolve, reject) => {
        if (window.monacoEditor) {
            resolve(window.monacoEditor);
            return;
        }

        // Lazy-load AMD loader if not already present (check local bundles first)
        if (typeof require === 'undefined') {
            const loaderCandidates = [
                '/libs/monaco/min/vs/loader.js',
                '/libs/loader.js',
                'https://cdn.jsdelivr.net/npm/monaco-editor@0.44.0/min/vs/loader.js'
            ];

            let loaded = false;
            for (const src of loaderCandidates) {
                try {
                    await new Promise((res, rej) => {
                        const s = document.createElement('script');
                        s.src = src;
                        s.onload = res;
                        s.onerror = rej;
                        document.head.appendChild(s);
                    });
                    if (typeof require !== 'undefined') {
                        loaded = true;
                        break;
                    }
                } catch (_) {
                    // Try next candidate
                }
            }

            if (!loaded && typeof require === 'undefined') {
                console.error("Failed to load AMD loader for Monaco from local and CDN candidates.");
                monacoBootstrapPromise = null;
                reject("AMD loader failed to load");
                return;
            }
        }

        if (typeof require === 'undefined') {
            console.error("RequireJS not loaded for Monaco after lazy-load attempt.");
            monacoBootstrapPromise = null;
            reject("RequireJS missing");
            return;
        }

        let vsPath = 'https://cdn.jsdelivr.net/npm/monaco-editor@0.44.0/min/vs';
        // Check if bundled local Monaco assets are available
        try {
            const localProbe = await fetch('/libs/monaco/min/vs/editor/editor.main.js', { method: 'HEAD' });
            if (localProbe.ok) {
                vsPath = '/libs/monaco/min/vs';
            }
        } catch (_) {
            // Local bundle not present, continue with CDN
        }

        require.config({ paths: { 'vs': vsPath } });
        
        window.MonacoEnvironment = {
            getWorkerUrl: function(workerId, label) {
                const baseUrl = vsPath.startsWith('http')
                    ? vsPath.replace(/\/vs$/, '')
                    : (window.location.origin + vsPath.replace(/\/vs$/, ''));
                return `data:text/javascript;charset=utf-8,${encodeURIComponent(`
                    self.MonacoEnvironment = {
                        baseUrl: '${baseUrl}'
                    };
                    importScripts('${vsPath}/base/worker/workerMain.js');
                `)}`;
            }
        };

        require(['vs/editor/editor.main'], function () {
            const container = document.getElementById('monaco-container');
            if (!container) {
                monacoBootstrapPromise = null;
                return reject("Monaco container missing");
            }
            
            window.monacoEditor = monaco.editor.create(container, {
                value: '',
                language: 'html',
                theme: 'vs-dark',
                automaticLayout: true,
                minimap: { enabled: false },
                fontSize: 14,
                fontFamily: 'Consolas, "Courier New", monospace',
                wordWrap: 'on',
                padding: { top: 16, bottom: 16 },
                scrollBeyondLastLine: false,
                lineHeight: 22
            });

            // ==========================================
            // "Highlight to Edit" AI Widget
            // ==========================================
            let aiWidgetNode = document.createElement('div');
            aiWidgetNode.innerHTML = `
                <div id="ai-widget-container" style="background: var(--bg-tertiary, #1e1e1e); border: 1px solid var(--accent, #3b82f6); border-radius: 6px; padding: 6px 10px; box-shadow: 0 4px 12px rgba(0,0,0,0.5); display: flex; align-items: center; gap: 8px; z-index: 50;">
                    <button id="monaco-ai-edit-btn" style="background: transparent; color: var(--text-primary, #fff); border: none; font-size: 12px; cursor: pointer; display: flex; align-items: center; gap: 4px; font-weight: 600;">
                        <span style="color: var(--accent, #3b82f6);">✨</span> Edit
                    </button>
                    <div id="monaco-ai-input-group" style="display: none; align-items: center; gap: 6px;">
                        <input id="monaco-ai-input" type="text" placeholder="What do you want to change?" style="background: var(--bg-secondary, #2d2d2d); color: white; border: 1px solid #444; border-radius: 4px; padding: 6px 10px; font-size: 13px; width: 250px; outline: none;">
                        <button id="monaco-ai-submit" style="background: var(--accent, #3b82f6); color: white; border: none; border-radius: 4px; padding: 6px 12px; font-size: 12px; cursor: pointer; font-weight: bold;">Send</button>
                    </div>
                </div>
            `;
            
            let aiWidget = {
                domNode: aiWidgetNode,
                editorPosition: null,
                getId: function() { return 'ai.edit.widget'; },
                getDomNode: function() { return this.domNode; },
                getPosition: function() {
                    if (!this.editorPosition) return null;
                    return {
                        position: this.editorPosition,
                        preference: [monaco.editor.ContentWidgetPositionPreference.BELOW, monaco.editor.ContentWidgetPositionPreference.ABOVE]
                    };
                }
            };

            window.monacoEditor.onDidChangeCursorSelection((e) => {
                const selection = e.selection;
                if (!selection.isEmpty()) {
                    // Show widget at the end of selection
                    aiWidget.editorPosition = { lineNumber: selection.endLineNumber, column: selection.endColumn };
                    window.monacoEditor.addContentWidget(aiWidget);
                    
                    // Reset UI
                    document.getElementById('monaco-ai-edit-btn').style.display = 'flex';
                    document.getElementById('monaco-ai-input-group').style.display = 'none';
                    document.getElementById('monaco-ai-input').value = '';
                } else {
                    window.monacoEditor.removeContentWidget(aiWidget);
                }
            });

            aiWidgetNode.querySelector('#monaco-ai-edit-btn').addEventListener('click', () => {
                document.getElementById('monaco-ai-edit-btn').style.display = 'none';
                document.getElementById('monaco-ai-input-group').style.display = 'flex';
                document.getElementById('monaco-ai-input').focus();
            });

            const submitAiEdit = async () => {
                const prompt = document.getElementById('monaco-ai-input').value;
                if (!prompt) return;
                
                const selection = window.monacoEditor.getSelection();
                const fullCode = window.monacoEditor.getValue();
                const startLine = selection.startLineNumber;
                const endLine = selection.endLineNumber;

                const submitBtn = document.getElementById('monaco-ai-submit');
                submitBtn.textContent = '...';
                submitBtn.disabled = true;

                try {
                    const { invoke } = window.__TAURI__.core;
                    // Attempt to extract global model state if available in main.js
                    const provider = window.currentProvider || "Ollama";
                    const model = window.currentModel || "";
                    
                    const result = await invoke('ask_canvas_edit', {
                        provider: provider,
                        model: model,
                        fullCode: fullCode,
                        startLine: startLine,
                        endLine: endLine,
                        userRequest: prompt
                    });

                    if (result.success && result.diff) {
                        const diff = result.diff;
                        const range = new monaco.Range(diff.start, 1, diff.end, window.monacoEditor.getModel().getLineMaxColumn(diff.end));
                        
                        // Execute Surgical Edit using Monaco standard API (preserves undo history natively in editor)
                        window.monacoEditor.executeEdits("ai-canvas", [{
                            range: range,
                            text: diff.new_code,
                            forceMoveMarkers: true
                        }]);
                        
                        window.monacoEditor.removeContentWidget(aiWidget);
                    } else if (result.fallback_triggered) {
                        console.warn("AI Diff failed (likely malformed JSON). Fallback invoked; document will rewrite via stream.");
                        window.monacoEditor.removeContentWidget(aiWidget);
                    } else {
                        throw new Error(result.error || "Unknown backend error");
                    }
                } catch (e) {
                    console.error("AI Edit System Error:", e);
                    submitBtn.textContent = 'Error';
                    setTimeout(() => { submitBtn.textContent = 'Send'; }, 2000);
                }
                
                submitBtn.disabled = false;
            };

            aiWidgetNode.querySelector('#monaco-ai-submit').addEventListener('click', submitAiEdit);
            aiWidgetNode.querySelector('#monaco-ai-input').addEventListener('keypress', (e) => {
                if (e.key === 'Enter') submitAiEdit();
            });

            // Handle user typing -> auto-sync to preview and save history state
            window.monacoEditor.onDidChangeModelContent((e) => {
                if (e.isFlush) return; // ignore programatic `setValue` floods
                
                clearTimeout(typingTimer);
                typingTimer = setTimeout(() => {
                    const currentCode = window.monacoEditor.getValue();
                    renderCanvasPreview(currentCode);
                    pushCanvasHistory(currentCode);
                }, 800);
            });

            resolve(window.monacoEditor);
        }, function(err) {
            console.error("Monaco editor.main failed to load:", err);
            monacoBootstrapPromise = null;
            reject(err);
        });
    }).catch(err => {
        monacoBootstrapPromise = null;
        throw err;
    });

    return monacoBootstrapPromise;
}

function updateUndoRedoButtons() {
    const undoBtn = document.getElementById('sandbox-undo-btn');
    const redoBtn = document.getElementById('sandbox-redo-btn');
    if (!undoBtn || !redoBtn) return;
    
    if (window.canvasHistoryIndex > 0) {
        undoBtn.disabled = false;
        undoBtn.style.cursor = 'pointer';
        undoBtn.style.color = 'var(--text-primary)';
    } else {
        undoBtn.disabled = true;
        undoBtn.style.cursor = 'not-allowed';
        undoBtn.style.color = 'var(--text-muted)';
    }
    
    if (window.canvasHistoryIndex < window.canvasHistory.length - 1) {
        redoBtn.disabled = false;
        redoBtn.style.cursor = 'pointer';
        redoBtn.style.color = 'var(--text-primary)';
    } else {
        redoBtn.disabled = true;
        redoBtn.style.cursor = 'not-allowed';
        redoBtn.style.color = 'var(--text-muted)';
    }
}

function pushCanvasHistory(code) {
    if (lastPushedContent === code) return; // No change
    lastPushedContent = code;
    
    // If we're not at the end of history, truncate the future (classic redo cutoff)
    if (window.canvasHistoryIndex < window.canvasHistory.length - 1) {
        window.canvasHistory = window.canvasHistory.slice(0, window.canvasHistoryIndex + 1);
    }
    
    window.canvasHistory.push(code);
    window.canvasHistoryIndex = window.canvasHistory.length - 1;
    updateUndoRedoButtons();
}

/**
 * Main entry point for the frontend renderer to pipe visual blocks into the Editor.
 */
window.openLiveCanvas = async function(content, lang="html") {
    const panel = document.getElementById('sandbox-panel');
    if (panel) panel.classList.add('active');
    
    const monacoLangs = {
        'js': 'javascript', 'ts': 'typescript', 'py': 'python', 'rs': 'rust',
        'c': 'cpp', 'c++': 'cpp', 'cpp': 'cpp', 'cs': 'csharp', 'c#': 'csharp',
        'md': 'markdown', 'sh': 'shell', 'bash': 'shell', 'jsx': 'javascript', 'txt': 'plaintext',
        'html': 'html', 'xml': 'xml', 'svg': 'xml', 'css': 'css', 'json': 'json'
    };
    const mappedLang = monacoLangs[lang.toLowerCase()] || lang.toLowerCase();
    
    const title = document.getElementById('sandbox-title');
    if (title) title.textContent = mappedLang;

    // Reset Tabs visually based on language
    const pContainer = document.getElementById('sandbox-preview-container');
    const mContainer = document.getElementById('monaco-container');
    const pTab = document.getElementById('sandbox-tab-preview');
    const cTab = document.getElementById('sandbox-tab-code');
    
    const isVisual = ['html', 'xml', 'svg', 'css'].includes(mappedLang);
    
    if (pContainer && mContainer && pTab && cTab) {
        if (isVisual) {
            pContainer.style.display = 'block';
            mContainer.style.display = 'none';
            pTab.style.backgroundColor = 'var(--bg-tertiary)';
            pTab.style.color = 'var(--text-primary)';
            cTab.style.backgroundColor = 'transparent';
            cTab.style.color = 'var(--text-secondary)';
            renderCanvasPreview(content);
        } else {
            pContainer.style.display = 'none';
            mContainer.style.display = 'block';
            pTab.style.backgroundColor = 'transparent';
            pTab.style.color = 'var(--text-secondary)';
            cTab.style.backgroundColor = 'var(--bg-tertiary)';
            cTab.style.color = 'var(--text-primary)';
            // Non-visual languages fallback to rendering the raw text securely in the iframe just in case user clicks preview
            renderCanvasPreview(`<pre style="font-family: monospace; white-space: pre-wrap; word-wrap: break-word;">${content.replace(/</g, '&lt;').replace(/>/g, '&gt;')}</pre>`);
        }
    }

    // Boot editor silently, update its value model
    try {
        const editor = await initMonacoIfNeeded();
        if (editor.getModel()) {
            monaco.editor.setModelLanguage(editor.getModel(), mappedLang);
        }
        if (editor.getValue() !== content) {
            editor.setValue(content);
        }
        
        if (!isVisual) {
            // Re-trigger layout immediately if the Code tab is made visible so Monaco resizes correctly
            setTimeout(() => editor.layout(), 10);
        }
        
        // Debounce history push sequentially if the AI is actively streaming
        clearTimeout(typingTimer);
        typingTimer = setTimeout(() => {
            pushCanvasHistory(content);
        }, window.isStreaming ? 2000 : 200); // Wait longer if streaming
        
    } catch(e) {
        console.error("Monaco Editor failed to initialize via controller:", e);
    }
};

window.openCanvasWithContent = window.openLiveCanvas;

// ============================================================
// UI BINDINGS
// ============================================================
document.addEventListener('DOMContentLoaded', () => {
    const undoBtn = document.getElementById('sandbox-undo-btn');
    const redoBtn = document.getElementById('sandbox-redo-btn');
    const closeBtn = document.getElementById('sandbox-close-btn');
    const previewTab = document.getElementById('sandbox-tab-preview');
    const codeTab = document.getElementById('sandbox-tab-code');

    if (undoBtn) undoBtn.addEventListener('click', () => {
        if (window.canvasHistoryIndex > 0) {
            window.canvasHistoryIndex--;
            const content = window.canvasHistory[window.canvasHistoryIndex];
            lastPushedContent = content; // prevent re-push looping
            if (window.monacoEditor) window.monacoEditor.setValue(content);
            renderCanvasPreview(content);
            updateUndoRedoButtons();
        }
    });

    if (redoBtn) redoBtn.addEventListener('click', () => {
        if (window.canvasHistoryIndex < window.canvasHistory.length - 1) {
            window.canvasHistoryIndex++;
            const content = window.canvasHistory[window.canvasHistoryIndex];
            lastPushedContent = content; // prevent re-push looping
            if (window.monacoEditor) window.monacoEditor.setValue(content);
            renderCanvasPreview(content);
            updateUndoRedoButtons();
        }
    });

    if (closeBtn) closeBtn.addEventListener('click', () => {
        document.getElementById('sandbox-panel').classList.remove('active');
    });

    if (previewTab && codeTab) {
        previewTab.addEventListener('click', () => {
            document.getElementById('sandbox-preview-container').style.display = 'block';
            document.getElementById('monaco-container').style.display = 'none';
            previewTab.style.backgroundColor = 'var(--bg-tertiary)';
            previewTab.style.color = 'var(--text-primary)';
            codeTab.style.backgroundColor = 'transparent';
            codeTab.style.color = 'var(--text-secondary)';
            
            // Sync any missing changes back from Editor
            if (window.monacoEditor) {
                renderCanvasPreview(window.monacoEditor.getValue());
            }
        });

        codeTab.addEventListener('click', () => {
            document.getElementById('sandbox-preview-container').style.display = 'none';
            document.getElementById('monaco-container').style.display = 'block';
            codeTab.style.backgroundColor = 'var(--bg-tertiary)';
            codeTab.style.color = 'var(--text-primary)';
            previewTab.style.backgroundColor = 'transparent';
            previewTab.style.color = 'var(--text-secondary)';
            
            // Trigger Monaco resize sequence now that it is visible
            initMonacoIfNeeded().then(ed => {
                setTimeout(() => ed.layout(), 10);
            });
        });
    }
});
