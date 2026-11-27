export function renderText(block) {
    const div = document.createElement('div');
    div.className = 'block-text';
    // Fallback to their existing window.renderMarkdown if available
    if (typeof window.renderMarkdown === 'function') {
        div.innerHTML = window.renderMarkdown(block.content);
    } else if (typeof marked !== 'undefined') {
        div.innerHTML = marked.parse(block.content);
    } else {
        div.textContent = block.content;
    }
    return div;
}
