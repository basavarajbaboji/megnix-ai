document.addEventListener('DOMContentLoaded', () => {
    const container = document.getElementById('suggestion-chips-container');
    const tauriEvent = window.__TAURI__?.event;
    const mainInput = document.getElementById('chat-input');

    if (!tauriEvent) return;

    // Listen for suggestions for main chat
    tauriEvent.listen('main-suggestions', (event) => {
        const suggestions = event.payload;
        if (container) {
            renderSuggestions(container, mainInput, 'send-btn', suggestions);
        }
    });

    function renderSuggestions(targetContainer, targetInput, sendBtnId, suggestions) {
        targetContainer.innerHTML = '';
        targetContainer.classList.remove('hidden');

        suggestions.forEach(text => {
            const chip = document.createElement('div');
            chip.className = 'suggestion-chip';
            chip.textContent = text;
            
            chip.onclick = () => {
                if (targetInput) {
                    targetInput.value = text;
                    targetInput.dispatchEvent(new Event('input', { bubbles: true }));
                    
                    setTimeout(() => {
                        const sendBtn = document.getElementById(sendBtnId);
                        if (sendBtn) {
                            sendBtn.click();
                        } else {
                            const enterEvent = new KeyboardEvent('keydown', {
                                key: 'Enter',
                                code: 'Enter',
                                keyCode: 13,
                                which: 13,
                                bubbles: true
                            });
                            targetInput.dispatchEvent(enterEvent);
                        }
                    }, 50);
                }
                targetContainer.classList.add('hidden');
            };

            targetContainer.appendChild(chip);
        });
    }

    // Hide suggestions when user starts typing in main chat
    const hideOnInput = (containerEl) => (e) => {
        if (containerEl && e.target.value.trim() !== '') {
            containerEl.classList.add('hidden');
        }
    };

    if (mainInput && container) {
        mainInput.addEventListener('input', hideOnInput(container));
    }
});
