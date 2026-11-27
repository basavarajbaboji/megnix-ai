export function renderCommand(block) {
    const container = document.createElement('div');
    container.className = 'command-block';
    container.style = 'margin: 12px 0; padding: 12px; background: #1e293b; border-left: 4px solid #f59e0b; border-radius: 4px; display: flex; align-items: center; gap: 12px; color: #e2e8f0; font-family: monospace; font-size: 13px;';
    
    // Icon
    const icon = document.createElement('div');
    icon.innerHTML = `<svg style="width:16px;height:16px;color:#f59e0b;" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 9l3 3-3 3m5 0h3M5 20h14a2 2 0 002-2V6a2 2 0 00-2-2H5a2 2 0 00-2 2v12a2 2 0 002 2z"/></svg>`;
    
    // Format descriptive execution payload
    const text = document.createElement('span');
    let summaryText = `<strong style="color:#fbbf24;">${block.command}</strong>`;
    if (block.args) {
        summaryText += ` <span style="background:#0f172a;padding:2px 6px;border-radius:4px;border:1px solid #334155;">${JSON.stringify(block.args).replace(/"/g, '')}</span>`;
    }
    
    text.innerHTML = `Command request: ${summaryText}`;
    
    container.appendChild(icon);
    container.appendChild(text);

    // Rendering must never execute a command. Streamed blocks are rendered once
    // incrementally and again when the final response is reconciled; executing here
    // would replay every command. The native agent loop is the single execution and
    // permission authority, and reports its verified result through command events.
    
    return container;
}
