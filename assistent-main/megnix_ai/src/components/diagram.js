export function renderDiagram(block) {
    const div = document.createElement('div');
    div.className = 'block-diagram mermaid';
    // Auto-fix common LLM syntax errors: Mermaid doesn't like unquoted parentheses inside brackets.
    // E.g., A[Java Source (.java)] -> A["Java Source (.java)"]
    let sanitizedContent = block.content.replace(/\[([^"\]]*\([^)]*\)[^"\]]*)\]/g, '["$1"]');
    div.textContent = sanitizedContent;
    div.id = 'mermaid-' + Date.now() + '-' + Math.floor(Math.random() * 1000);
    
    // Lazy-load mermaid on first diagram render
    (async () => {
        try {
            if (window._ensureMermaid) await window._ensureMermaid();
        } catch (e) { console.error('Failed to load mermaid', e); }

        setTimeout(() => {
            if (typeof mermaid !== 'undefined') {
                try {
                    // Force dark theme and legible text for AI-generated dark nodes
                    mermaid.initialize({
                        startOnLoad: false,
                        theme: 'dark',
                        themeVariables: {
                            nodeTextColor: '#ffffff',
                            mainBkg: '#1e293b',
                            lineColor: '#94a3b8'
                        }
                    });
                    
                    mermaid.run({ nodes: [div] }).catch(err => {
                        console.error('[Mermaid Promise Error]', err.message || err.str || JSON.stringify(err));
                        div.className = 'block-code';
                        div.textContent = `// Invalid Mermaid Syntax (${err.message || 'Parse Error'}):\n${block.content}`;
                        div.style.whiteSpace = 'pre-wrap';
                    });
                } catch(e) {
                    console.error('[Mermaid Sync Error]', e);
                }
            } else {
                div.textContent = `[Mermaid library missing]\n${block.content}`;
            }
        }, 100);
    })();
    
    return div;
}
