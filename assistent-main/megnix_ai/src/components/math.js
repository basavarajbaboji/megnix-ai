export function renderMath(block) {
    const div = document.createElement('div');
    div.className = 'block-math';
    
    // Lazy-load KaTeX on first math render
    (async () => {
        try {
            if (window._ensureKatex) await window._ensureKatex();
        } catch (e) { console.error('Failed to load KaTeX', e); }

        setTimeout(() => {
            if (typeof katex !== 'undefined') {
                try {
                    katex.render(block.content, div, { throwOnError: false, displayMode: true });
                } catch (err) {
                    div.textContent = block.content;
                }
            } else {
                div.textContent = block.content;
            }
        }, 50);
    })();
    
    return div;
}
