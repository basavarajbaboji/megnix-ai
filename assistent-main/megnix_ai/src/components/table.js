export function renderTable(block) {
    const wrap = document.createElement('div');
    wrap.className = 'block-table-wrapper';
    
    const table = document.createElement('table');
    table.className = 'block-table';
    
    const thead = document.createElement('thead');
    const trHead = document.createElement('tr');
    (block.columns || []).forEach(col => {
        const th = document.createElement('th');
        th.textContent = col;
        trHead.appendChild(th);
    });
    thead.appendChild(trHead);
    table.appendChild(thead);
    
    const tbody = document.createElement('tbody');
    (block.rows || []).forEach(row => {
        const tr = document.createElement('tr');
        row.forEach(cell => {
            const td = document.createElement('td');
            td.textContent = cell;
            tr.appendChild(td);
        });
        tbody.appendChild(tr);
    });
    table.appendChild(tbody);
    
    wrap.appendChild(table);
    return wrap;
}
