export function renderChart(block) {
    const wrap = document.createElement('div');
    wrap.className = 'block-chart';
    const canvas = document.createElement('canvas');
    wrap.appendChild(canvas);
    
    // Lazy-load Chart.js on first chart render
    (async () => {
        try {
            if (window._ensureChartJs) await window._ensureChartJs();
        } catch (e) { console.error('Failed to load Chart.js', e); }

        setTimeout(() => {
            if (typeof Chart !== 'undefined') {
                Chart.defaults.color = '#a0aec0';
                Chart.defaults.borderColor = 'rgba(255, 255, 255, 0.1)';
                // Beautiful modern color palette fallback
                const vibrantPalette = [
                    'rgba(16, 185, 129, 0.85)', // emerald
                    'rgba(245, 158, 11, 0.85)', // amber
                    'rgba(239, 68, 68, 0.85)',  // rose
                    'rgba(99, 102, 241, 0.85)', // indigo
                    'rgba(6, 182, 212, 0.85)',  // cyan
                    'rgba(139, 92, 246, 0.85)', // violet
                ];
                
                const vibrantBorders = [
                    'rgb(16, 185, 129)', 
                    'rgb(245, 158, 11)', 
                    'rgb(239, 68, 68)', 
                    'rgb(99, 102, 241)', 
                    'rgb(6, 182, 212)', 
                    'rgb(139, 92, 246)', 
                ];

                const safeDatasets = (block.datasets || []).map((ds, i) => {
                    // If it's a Line chart without colors, grab one color from the palette
                    if (!ds.backgroundColor && block.chart_type === 'line') {
                        ds.backgroundColor = vibrantPalette[i % vibrantPalette.length];
                        ds.borderColor = vibrantBorders[i % vibrantBorders.length];
                    } 
                    // If it's a Pie/Doughnut/Bar chart, it needs an array of colors
                    else if (!ds.backgroundColor) {
                        ds.backgroundColor = vibrantPalette;
                        ds.borderColor = '#1e293b'; // dark border between pie slices
                        ds.borderWidth = 2;
                    }
                    return ds;
                });

                new Chart(canvas, {
                    type: block.chart_type,
                    data: {
                        labels: block.labels || [],
                        datasets: safeDatasets
                    },
                    options: { 
                        responsive: true,
                        maintainAspectRatio: false,
                        plugins: { 
                            legend: { 
                                position: 'bottom',
                                labels: {
                                    padding: 20,
                                    font: { family: "'Inter', sans-serif", size: 12 }
                                }
                            } 
                        } 
                    }
                });
            } else {
                wrap.textContent = "[Chart.js library missing]";
            }
        }, 50);
    })();
    
    return wrap;
}
