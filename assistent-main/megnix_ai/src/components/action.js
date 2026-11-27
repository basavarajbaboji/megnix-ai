export function renderAction(block) {
    const container = document.createElement('div');
    container.className = 'action-block';
    container.style = 'margin: 12px 0; padding: 12px; background: #1e293b; border-left: 4px solid #3b82f6; border-radius: 4px; display: flex; align-items: center; gap: 12px; color: #e2e8f0; font-family: monospace; font-size: 13px;';
    
    // Icon
    const icon = document.createElement('div');
    icon.innerHTML = `<svg style="width:16px;height:16px;color:#3b82f6;" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 15l-2 5L9 9l11 4-5 2zm0 0l5 5M7.188 2.239l.777 2.897M5.136 7.965l-2.898-.777M13.95 4.05l-2.122 2.122m-5.657 5.656l-2.12 2.122"/></svg>`;
    
    // Text
    const cmdName = block.command || block.action_type || 'unknown_action';
    const paramsStr = block.params ? JSON.stringify(block.params) : (block.target ? `"${block.target}"` : '');

    const text = document.createElement('span');
    text.innerHTML = `Action request: <strong style="color:#60a5fa;">${cmdName}</strong> <span style="background:#0f172a;padding:2px 6px;border-radius:4px;border:1px solid #334155;">${paramsStr}</span>`;
    
    container.appendChild(icon);
    container.appendChild(text);

    if (block.content || (block.params && block.params.content)) {
        const editLink = document.createElement('button');
        editLink.className = 'action-canvas-btn';
        editLink.style = 'margin-left: auto; background: rgba(59,130,246,0.15); border: 1px solid rgba(59,130,246,0.4); color: #60a5fa; font-size: 11px; padding: 2px 8px; border-radius: 4px; cursor: pointer;';
        editLink.textContent = 'Edit in Canvas';
        editLink.onclick = (e) => {
            e.stopPropagation();
            const code = block.content || block.params.content;
            if (typeof window.openCanvasWithContent === 'function') {
                window.openCanvasWithContent(code, 'javascript');
            } else if (typeof window.openLiveCanvas === 'function') {
                window.openLiveCanvas(code, 'javascript');
            }
        };
        container.appendChild(editLink);
    }

    // A response can be rendered incrementally and then rendered again when the
    // stream completes. This component is therefore intentionally display-only.
    // The native Rust agent loop owns dispatch, result collection, and permission
    // prompts; invoking from a renderer created a second, unsynchronized executor.
    
    return container;
}
