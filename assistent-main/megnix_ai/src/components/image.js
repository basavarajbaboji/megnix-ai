export function renderImage(block) {
    const wrap = document.createElement('figure');
    wrap.className = 'block-image';
    
    const img = document.createElement('img');
    img.src = block.url;
    img.alt = block.caption || 'Image block';
    img.style.maxWidth = '100%';
    img.style.borderRadius = '8px';
    
    wrap.appendChild(img);
    
    if (block.caption) {
        const cap = document.createElement('figcaption');
        cap.textContent = block.caption;
        cap.style.textAlign = 'center';
        cap.style.fontStyle = 'italic';
        cap.style.color = '#888';
        cap.style.marginTop = '8px';
        cap.style.fontSize = '0.9em';
        wrap.appendChild(cap);
    }
    
    return wrap;
}
