export function renderCode(block) {
    const lang = (block.language || 'text').toLowerCase();
    // Canvas Card strictly requires explicit "is_canvas" flag from LLM.
    const isVisual = block.is_canvas === true;
    
    if (isVisual) {
        // ------------------------------------------------------------------------
        // PATH A: CANVAS UI CARD (Html, CSS, specialized apps)
        // ------------------------------------------------------------------------
    
    const filename = isVisual ? `ui_component.${lang}` 
                   : (lang === 'python' || lang === 'py' ? 'script.py' : (lang === 'rust' || lang === 'rs' ? 'main.rs' : `source_code.${lang}`));
                   
    const subtitle = isVisual ? "Interactive layout ready for rendering." 
                   : "Source code ready for interactive sandbox editor.";

    // 1. Return the sleek Chat History Placeholder Card
    const card = document.createElement('div');
    card.className = 'file-card';
    card.style.margin = '16px 0';
    card.style.padding = '0';
    card.style.borderRadius = '12px';
    card.style.cursor = 'pointer';
    card.style.overflow = 'hidden';
    card.style.border = '1px solid var(--border)'; 
    card.style.backgroundColor = 'var(--bg-secondary)';
    card.style.display = 'flex';
    card.style.flexDirection = 'column';
    card.style.boxShadow = '0 4px 6px -1px rgba(0, 0, 0, 0.1)';
    card.style.transition = 'all 0.2s ease';

    card.onmouseover = () => {
        card.style.borderColor = 'var(--text-secondary)';
        card.style.transform = 'translateY(-1px)';
        card.style.boxShadow = '0 6px 12px rgba(0,0,0,0.15)';
    };
    card.onmouseout = () => {
        card.style.borderColor = 'var(--border)';
        card.style.transform = 'none';
        card.style.boxShadow = '0 4px 6px -1px rgba(0, 0, 0, 0.1)';
    };

    const canvasBadge = `
        <div style="display: flex; align-items: center; gap: 6px; padding: 4px 8px; border-radius: 4px; background: rgba(16, 163, 127, 0.1); border: 1px solid rgba(16, 163, 127, 0.2);">
            <span style="display: inline-block; width: 6px; height: 6px; background: var(--accent); border-radius: 50%; box-shadow: 0 0 6px var(--accent); animation: pulse 2s infinite;"></span>
            <span style="color: var(--accent); font-size: 0.65rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.5px;">Live Canvas</span>
        </div>
    `;

    card.innerHTML = `
        <div style="display: flex; align-items: center; justify-content: space-between; padding: 12px 16px; background: var(--bg-tertiary); border-bottom: 1px solid var(--border);">
            <div style="display: flex; align-items: center; gap: 10px;">
                <div style="display: flex; align-items: center; justify-content: center; color: var(--text-secondary);">
                    <svg style="width: 18px; height: 18px;" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M10 20l4-16m4 4l4 4-4 4M6 16l-4-4 4-4"></path></svg>
                </div>
                <span style="color: var(--text-primary); font-weight: 600; font-size: 0.9rem; font-family: var(--font-mono); letter-spacing: -0.2px;">${filename}</span>
            </div>
            ${canvasBadge}
        </div>
        <div style="display: flex; align-items: center; justify-content: space-between; padding: 12px 16px;">
            <span style="color: var(--text-secondary); font-size: 0.75rem; letter-spacing: 0.2px;">${subtitle}</span>
            <div style="display: flex; gap: 8px; align-items: center;">
                <button class="download-canvas-btn" style="display: flex; align-items: center; gap: 6px; padding: 6px 12px; font-size: 0.75rem; font-weight: 600; text-transform: uppercase; letter-spacing: 0.5px; background: transparent; color: var(--text-secondary); border: 1px solid var(--text-muted); border-radius: 6px; cursor: pointer; transition: all 0.2s;">
                   <svg style="width: 14px; height: 14px;" fill="none" stroke="currentColor" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 16v1a3 3 0 003 3h10a3 3 0 003-3v-1m-4-4l-4 4m0 0l-4-4m4 4V4"></path></svg> Save
                </button>
            </div>
        </div>
    `;

        // Click whole card to open
        card.addEventListener('click', (e) => {
            // Prevent if they clicked download
            if (e.target.closest('.download-canvas-btn')) return;
            
            // Send the visual layout request to the persistent Live Canvas Controller
            if (window.openLiveCanvas) {
                window.openLiveCanvas(block.content, block.language || 'html');
            }
        });

        // Hook up Download Button
        const downloadBtn = card.querySelector('.download-canvas-btn');
        downloadBtn.addEventListener('mouseenter', () => {
            downloadBtn.style.color = 'var(--text-primary)';
            downloadBtn.style.borderColor = 'var(--text-secondary)';
        });
        downloadBtn.addEventListener('mouseleave', () => {
            downloadBtn.style.color = 'var(--text-secondary)';
            downloadBtn.style.borderColor = 'var(--text-muted)';
        });
        downloadBtn.addEventListener('click', (e) => {
            e.stopPropagation();
            const blob = new Blob([block.content], { type: 'text/plain' });
            const url = window.URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = filename;
            document.body.appendChild(a);
            a.click();
            document.body.removeChild(a);
            window.URL.revokeObjectURL(url);
            
            // Visual feedback
            const originalText = downloadBtn.innerHTML;
            downloadBtn.innerHTML = '✅ Saved';
            setTimeout(() => downloadBtn.innerHTML = originalText, 2000);
        });

        return card;
    }

    const isOutput = lang.toLowerCase() === 'output' || lang.toLowerCase() === 'text';
    const displayLang = isOutput ? 'Output' : (lang || 'TEXT').toUpperCase();
    const blockClass = isOutput ? 'terminal-block output-block' : 'terminal-block';

    const wrapper = document.createElement('div');
    wrapper.className = blockClass;
    wrapper.setAttribute('data-lang', lang);

    const header = document.createElement('div');
    header.className = 'terminal-header';

    const langSpan = document.createElement('span');
    langSpan.className = 'terminal-lang';
    langSpan.textContent = displayLang;

    const btnCopy = document.createElement('button');
    btnCopy.className = 'terminal-copy-btn-header';
    btnCopy.title = 'Copy code';
    btnCopy.textContent = 'Copy';
    btnCopy.addEventListener('click', () => {
        navigator.clipboard.writeText(block.content);
        const orig = btnCopy.textContent;
        btnCopy.textContent = 'Copied!';
        btnCopy.classList.add('copied');
        setTimeout(() => {
            btnCopy.textContent = orig;
            btnCopy.classList.remove('copied');
        }, 2000);
    });

    header.appendChild(langSpan);
    header.appendChild(btnCopy);
    wrapper.appendChild(header);

    const codeContainer = document.createElement('code');
    codeContainer.className = `language-${lang}`;
    codeContainer.textContent = block.content;
    
    // Lazy-load highlight.js on first code block render
    (async () => {
        try {
            if (window._ensureHighlightJs) await window._ensureHighlightJs();
        } catch (e) { console.error('Failed to load highlight.js', e); }
        setTimeout(() => {
            if (typeof hljs !== 'undefined') {
                hljs.highlightElement(codeContainer);
            }
        }, 50);
    })();

    wrapper.appendChild(codeContainer);
    return wrapper;
}
