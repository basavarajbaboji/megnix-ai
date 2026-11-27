import { renderText }    from './components/text.js';
import { renderChart }   from './components/chart.js';
import { renderTable }   from './components/table.js';
import { renderDiagram } from './components/diagram.js';
import { renderCode }    from './components/code.js';
import { renderMath }    from './components/math.js';
import { renderImage }   from './components/image.js';
import { renderCard }    from './components/card.js';
import { renderAction }  from './components/action.js';
import { renderCommand } from './components/command.js';

export function renderBlocks(blocks, container) {
    container.innerHTML = '';
    for (const block of blocks) {
        const el = renderBlock(block);
        if (el) container.appendChild(el);
    }
}

export function renderBlock(block) {
    // Auto-intercept LLM misclassifications where it returns Mermaid as a generic code block
    if ((block.type === 'code' || block.type === 'text') && block.language && block.language.toLowerCase() === 'mermaid') {
        block.type = 'diagram';
    }
    // Handle edge case where LLM omits language but specifies block.type = 'mermaid' directly
    if (block.type === 'mermaid') {
        block.type = 'diagram';
        block.language = 'mermaid';
    }

    switch (block.type) {
        case 'text':    return renderText(block);
        case 'chart':   return renderChart(block);
        case 'table':   return renderTable(block);
        case 'diagram': return renderDiagram(block);
        case 'code':    return renderCode(block);
        case 'math':    return renderMath(block);
        case 'image':   return renderImage(block);
        case 'card':    return renderCard(block);
        case 'action':  return renderAction(block);
        case 'command': return renderCommand(block);
        default:
            console.warn('Unknown block type:', block.type);
            return null;
    }
}
