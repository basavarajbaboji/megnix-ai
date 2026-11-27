export function renderCard(block) {
    const card = document.createElement('div');
    card.className = `block-card color-${block.color || 'blue'}`;
    
    if (block.title) {
        const title = document.createElement('h4');
        title.className = 'card-title';
        title.textContent = block.title;
        card.appendChild(title);
    }
    
    if (block.subtitle) {
        const sub = document.createElement('h5');
        sub.className = 'card-subtitle';
        sub.textContent = block.subtitle;
        card.appendChild(sub);
    }
    
    if (block.body) {
        const body = document.createElement('div');
        body.className = 'card-body';
        body.textContent = block.body;
        card.appendChild(body);
    }
    
    return card;
}
