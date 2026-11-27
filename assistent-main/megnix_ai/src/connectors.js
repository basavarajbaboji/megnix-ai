/**
 * Connectors management for Google OAuth in the native desktop app.
 * The user selects desired services first, then completes the Google consent flow.
 */

let connectors = [];
let googleState = createDefaultGoogleState();
let googleStatusPollTimer = null;
let microsoftState = createDefaultMicrosoftState();
let microsoftStatusPollTimer = null;

let telegramState = {
    connected: false,
    configured: false,
    status: { status: 'Disconnected' },
    firstName: null,
    username: null,
    phone: null
};
let telegramStatusPollTimer = null;
let selectedCountryCode = "+1";

let whatsappState = {
    connected: false,
    status: { status: 'Disconnected' },
    name: null,
    phone: null,
    qr: null,
    pairingCode: null
};
let whatsappStatusPollTimer = null;
let selectedWhatsAppCountryCode = "+1";

let instagramState = {
    connected: false,
    status: { status: 'Disconnected' },
    username: null,
    fullName: null,
    pk: null
};
let instagramStatusPollTimer = null;

let discordState = {
    connected: false,
    status: { status: 'Disconnected' },
    botUsername: null,
    botId: null
};

let slackState = {
    connected: false,
    status: { status: 'Disconnected' },
    botUsername: null,
    teamName: null
};


const WA_COUNTRY_LIST = [
    { name: "United States", code: "+1", flag: "🇺🇸" },
    { name: "India", code: "+91", flag: "🇮🇳" },
    { name: "United Kingdom", code: "+44", flag: "🇬🇧" },
    { name: "Canada", code: "+1", flag: "🇨🇦" },
    { name: "Australia", code: "+61", flag: "🇦🇺" },
    { name: "Germany", code: "+49", flag: "🇩🇪" },
    { name: "France", code: "+33", flag: "🇫🇷" },
    { name: "Brazil", code: "+55", flag: "🇧🇷" },
    { name: "United Arab Emirates", code: "+971", flag: "🇦🇪" },
    { name: "Saudi Arabia", code: "+966", flag: "🇸🇦" },
    { name: "Nigeria", code: "+234", flag: "🇳🇬" },
    { name: "Pakistan", code: "+92", flag: "🇵🇰" },
    { name: "Bangladesh", code: "+880", flag: "🇧🇩" },
    { name: "Indonesia", code: "+62", flag: "🇮🇩" },
    { name: "South Africa", code: "+27", flag: "🇿🇦" },
    { name: "Mexico", code: "+52", flag: "🇲🇽" },
    { name: "Spain", code: "+34", flag: "🇪🇸" },
    { name: "Italy", code: "+39", flag: "🇮🇹" },
    { name: "Russia", code: "+7", flag: "🇷🇺" },
    { name: "China", code: "+86", flag: "🇨🇳" },
    { name: "Japan", code: "+81", flag: "🇯🇵" },
    { name: "South Korea", code: "+82", flag: "🇰🇷" },
    { name: "Singapore", code: "+65", flag: "🇸🇬" },
    { name: "Malaysia", code: "+60", flag: "🇲🇾" },
    { name: "Philippines", code: "+63", flag: "🇵🇭" },
    { name: "Egypt", code: "+20", flag: "🇪🇬" },
    { name: "Turkey", code: "+90", flag: "🇹🇷" },
    { name: "Argentina", code: "+54", flag: "🇦🇷" },
    { name: "Colombia", code: "+57", flag: "🇨🇴" },
    { name: "Netherlands", code: "+31", flag: "🇳🇱" },
    { name: "Switzerland", code: "+41", flag: "🇨🇭" },
    { name: "Sweden", code: "+46", flag: "🇸🇪" },
    { name: "Poland", code: "+48", flag: "🇵🇱" },
    { name: "Ukraine", code: "+380", flag: "🇺🇦" },
    { name: "Vietnam", code: "+84", flag: "🇻🇳" },
    { name: "Thailand", code: "+66", flag: "🇹🇭" },
    { name: "Kenya", code: "+254", flag: "🇰🇪" },
    { name: "Ghana", code: "+233", flag: "🇬🇭" },
    { name: "New Zealand", code: "+64", flag: "🇳🇿" },
    { name: "Israel", code: "+972", flag: "🇮🇱" }
];

function createDefaultMicrosoftState() {
    return {
        connected: false,
        email: null,
        authConfigured: false,
        needsReconnect: false,
        status: { status: 'Disconnected' },
        selectedServices: {
            onedrive: true,
            outlook: false,
            teams: false,
            onenote: false,
            excel: false,
            word: false,
            powerpoint: false
        },
        grantedServices: {
            onedrive: false,
            outlook: false,
            teams: false,
            onenote: false,
            excel: false,
            word: false,
            powerpoint: false
        },
        grantedScopes: []
    };
}


function createDefaultGoogleState() {
    return {
        connected: false,
        email: null,
        authConfigured: false,
        needsReconnect: false,
        status: { status: 'Disconnected' },
        selectedServices: {
            gmail: true,
            calendar: true,
            drive: true,
            youtube: true,
            keep: true,
            maps: false,
            contacts: true,
            tasks: true,
            docs: true,
            sheets: true,
            slides: true
        },
        grantedServices: {
            gmail: false,
            calendar: false,
            drive: false,
            youtube: false,
            keep: false,
            maps: false,
            contacts: false,
            tasks: false,
            docs: false,
            sheets: false,
            slides: false
        },
        grantedScopes: []
    };
}

function getInvoke() {
    return (
        window.Security?.secureInvokeV2 ||
        window.Security?.secureInvoke ||
        window.__TAURI__?.core?.invoke ||
        window.__TAURI__?.invoke
    );
}

function notify(message) {
    if (typeof window.showToast === 'function') {
        window.showToast(message);
        return;
    }
    console.warn('[Connectors]', message);
}

async function initConnectors() {
    console.log('[Connectors] Initializing Google connector UI...');

    const connectBtn = document.getElementById('connect-google-btn');
    if (connectBtn) {
        connectBtn.addEventListener('click', connectGoogleAccount);
    }

    const disconnectBtn = document.getElementById('disconnect-google-btn');
    if (disconnectBtn) {
        disconnectBtn.addEventListener('click', disconnectGoogleAccount);
    }

    const welcomeConnectBtn = document.getElementById('welcome-connect-google-btn');
    if (welcomeConnectBtn) {
        welcomeConnectBtn.addEventListener('click', openGoogleSetup);
    }

    wireServiceToggle('gmail-toggle', 'gmail');
    wireServiceToggle('calendar-toggle', 'calendar');
    wireServiceToggle('drive-toggle', 'drive');
    wireServiceToggle('youtube-toggle', 'youtube');
    wireServiceToggle('keep-toggle', 'keep');
    wireServiceToggle('maps-toggle', 'maps');
    wireServiceToggle('contacts-toggle', 'contacts');
    wireServiceToggle('tasks-toggle', 'tasks');
    wireServiceToggle('docs-toggle', 'docs');
    wireServiceToggle('sheets-toggle', 'sheets');
    wireServiceToggle('slides-toggle', 'slides');

    const connectMsBtn = document.getElementById('connect-microsoft-btn');
    if (connectMsBtn) {
        connectMsBtn.addEventListener('click', connectMicrosoftAccount);
    }

    const disconnectMsBtn = document.getElementById('disconnect-microsoft-btn');
    if (disconnectMsBtn) {
        disconnectMsBtn.addEventListener('click', disconnectMicrosoftAccount);
    }

    wireMicrosoftServiceToggle('onedrive-toggle', 'onedrive');
    wireMicrosoftServiceToggle('outlook-toggle', 'outlook');
    wireMicrosoftServiceToggle('teams-toggle', 'teams');
    wireMicrosoftServiceToggle('onenote-toggle', 'onenote');
    wireMicrosoftServiceToggle('excel-toggle', 'excel');
    wireMicrosoftServiceToggle('word-toggle', 'word');
    wireMicrosoftServiceToggle('powerpoint-toggle', 'powerpoint');

    // Telegram Services Accordion Logic
    const tgTrigger = document.getElementById('telegram-accordion-trigger');
    if (tgTrigger) {
        tgTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('input')) return;

            const panel = document.getElementById('telegram-state-panel');
            const indicator = tgTrigger.querySelector('.expand-indicator');

            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    // Initialize Country Code dropdown
    const countryList = [
        { name: "United States", code: "+1", flag: "🇺🇸" },
        { name: "India", code: "+91", flag: "🇮🇳" },
        { name: "United Kingdom", code: "+44", flag: "🇬🇧" },
        { name: "Canada", code: "+1", flag: "🇨🇦" },
        { name: "Australia", code: "+61", flag: "🇦🇺" },
        { name: "Germany", code: "+49", flag: "🇩🇪" },
        { name: "France", code: "+33", flag: "🇫🇷" },
        { name: "Italy", code: "+39", flag: "🇮🇹" },
        { name: "Spain", code: "+34", flag: "🇪🇸" },
        { name: "Brazil", code: "+55", flag: "🇧🇷" },
        { name: "Russia", code: "+7", flag: "🇷🇺" },
        { name: "China", code: "+86", flag: "🇨🇳" },
        { name: "Japan", code: "+81", flag: "🇯🇵" },
        { name: "South Korea", code: "+82", flag: "🇰🇷" },
        { name: "South Africa", code: "+27", flag: "🇿🇦" },
        { name: "Mexico", code: "+52", flag: "🇲🇽" },
        { name: "Netherlands", code: "+31", flag: "🇳🇱" },
        { name: "Sweden", code: "+46", flag: "🇸🇪" },
        { name: "Switzerland", code: "+41", flag: "🇨🇭" },
        { name: "Singapore", code: "+65", flag: "🇸🇬" },
        { name: "Turkey", code: "+90", flag: "🇹🇷" },
        { name: "Saudi Arabia", code: "+966", flag: "🇸🇦" },
        { name: "UAE", code: "+971", flag: "🇦🇪" },
        { name: "Argentina", code: "+54", flag: "🇦🇷" },
        { name: "New Zealand", code: "+64", flag: "🇳🇿" },
        { name: "Ukraine", code: "+380", flag: "🇺🇦" },
        { name: "Poland", code: "+48", flag: "🇵🇱" },
        { name: "Indonesia", code: "+62", flag: "🇮🇩" },
        { name: "Malaysia", code: "+60", flag: "🇲🇾" },
        { name: "Pakistan", code: "+92", flag: "🇵🇰" },
        { name: "Bangladesh", code: "+880", flag: "🇧🇩" },
        { name: "Philippines", code: "+63", flag: "🇵🇭" },
        { name: "Nigeria", code: "+234", flag: "🇳🇬" },
        { name: "Egypt", code: "+20", flag: "🇪🇬" },
        { name: "Vietnam", code: "+84", flag: "🇻🇳" },
        { name: "Thailand", code: "+66", flag: "🇹🇭" },
        { name: "Colombia", code: "+57", flag: "🇨🇴" },
        { name: "Peru", code: "+51", flag: "🇵🇪" },
        { name: "Chile", code: "+56", flag: "🇨🇱" },
        { name: "Portugal", code: "+351", flag: "🇵🇹" },
        { name: "Greece", code: "+30", flag: "🇬🇷" },
        { name: "Belgium", code: "+32", flag: "🇧🇪" },
        { name: "Austria", code: "+43", flag: "🇦🇹" },
        { name: "Norway", code: "+47", flag: "🇳🇴" },
        { name: "Denmark", code: "+45", flag: "🇩🇰" },
        { name: "Finland", code: "+358", flag: "🇫🇮" },
        { name: "Ireland", code: "+353", flag: "🇮🇪" }
    ];

    const tgCountryBtn = document.getElementById('telegram-country-btn');
    const tgCountryDropdown = document.getElementById('telegram-country-dropdown');
    const tgCountrySearch = document.getElementById('telegram-country-search');
    const tgCountryList = document.getElementById('telegram-country-list');

    function populateCountries(filter = '') {
        if (!tgCountryList) return;
        tgCountryList.innerHTML = '';
        const searchVal = filter.toLowerCase();
        
        const filtered = countryList.filter(c => 
            c.name.toLowerCase().includes(searchVal) || 
            c.code.includes(searchVal)
        );

        filtered.forEach(c => {
            const item = document.createElement('div');
            item.className = 'country-item';
            item.innerHTML = `
                <div class="country-name-part">${c.flag} ${c.name}</div>
                <div class="country-code-part">${c.code}</div>
            `;
            item.onclick = () => {
                selectedCountryCode = c.code;
                if (tgCountryBtn) {
                    tgCountryBtn.innerHTML = `${c.flag} ${c.code}`;
                }
                if (tgCountryDropdown) {
                    tgCountryDropdown.style.display = 'none';
                }
            };
            tgCountryList.appendChild(item);
        });
    }

    if (tgCountryBtn) {
        tgCountryBtn.onclick = (e) => {
            e.stopPropagation();
            if (tgCountryDropdown) {
                const isHidden = tgCountryDropdown.style.display === 'none';
                tgCountryDropdown.style.display = isHidden ? 'flex' : 'none';
                if (isHidden) {
                    populateCountries();
                    if (tgCountrySearch) {
                        tgCountrySearch.value = '';
                        tgCountrySearch.focus();
                    }
                }
            }
        };
    }

    if (tgCountrySearch) {
        tgCountrySearch.oninput = (e) => {
            populateCountries(e.target.value);
        };
    }

    // Close dropdown on click outside
    document.addEventListener('click', (e) => {
        if (tgCountryDropdown && !e.target.closest('.country-code-selector')) {
            tgCountryDropdown.style.display = 'none';
        }
    });

    // Telegram Auth Button Listeners
    const tgSendCodeBtn = document.getElementById('telegram-send-code-btn');
    if (tgSendCodeBtn) {
        tgSendCodeBtn.onclick = async () => {
            const phoneInput = document.getElementById('telegram-phone-input');
            if (!phoneInput || !phoneInput.value.trim()) {
                notify('Please enter a valid phone number.');
                return;
            }

            let rawPhone = phoneInput.value.trim();
            let finalPhone = rawPhone;
            if (!rawPhone.startsWith('+')) {
                let cleanedPhone = rawPhone.replace(/[\s\-\(\)]/g, '');
                finalPhone = selectedCountryCode + cleanedPhone;
            } else {
                finalPhone = rawPhone.replace(/[\s\-\(\)]/g, '');
            }

            try {
                tgSendCodeBtn.disabled = true;
                tgSendCodeBtn.textContent = 'Sending...';
                const secureInvoke = getInvoke();
                await secureInvoke('request_telegram_code', { phone: finalPhone });
                notify('Verification code requested.');
                await refreshAll();
            } catch (err) {
                notify(`Error requesting code: ${err}`);
                console.error('[Telegram] Failed to request code:', err);
                await refreshAll();
            } finally {
                tgSendCodeBtn.disabled = false;
                tgSendCodeBtn.textContent = 'Send Code';
            }
        };
    }

    const tgVerifyCodeBtn = document.getElementById('telegram-verify-code-btn');
    if (tgVerifyCodeBtn) {
        tgVerifyCodeBtn.onclick = async () => {
            const codeInput = document.getElementById('telegram-code-input');
            if (!codeInput || !codeInput.value.trim()) {
                notify('Please enter the verification code.');
                return;
            }
            try {
                tgVerifyCodeBtn.disabled = true;
                tgVerifyCodeBtn.textContent = 'Verifying...';
                const secureInvoke = getInvoke();
                await secureInvoke('submit_telegram_code', { code: codeInput.value.trim() });
                notify('Verification code submitted.');
                await refreshAll();
            } catch (err) {
                notify(`Verification failed: ${err}`);
                console.error('[Telegram] Failed to verify code:', err);
                await refreshAll();
            } finally {
                tgVerifyCodeBtn.disabled = false;
                tgVerifyCodeBtn.textContent = 'Verify Code';
            }
        };
    }

    const tgVerifyPwdBtn = document.getElementById('telegram-verify-password-btn');
    if (tgVerifyPwdBtn) {
        tgVerifyPwdBtn.onclick = async () => {
            const pwdInput = document.getElementById('telegram-password-input');
            if (!pwdInput || !pwdInput.value) {
                notify('Please enter your 2FA password.');
                return;
            }
            try {
                tgVerifyPwdBtn.disabled = true;
                tgVerifyPwdBtn.textContent = 'Submitting...';
                const secureInvoke = getInvoke();
                await secureInvoke('submit_telegram_password', { password: pwdInput.value });
                notify('Password submitted.');
                await refreshAll();
            } catch (err) {
                notify(`Password incorrect: ${err}`);
                console.error('[Telegram] Failed to submit password:', err);
                await refreshAll();
            } finally {
                tgVerifyPwdBtn.disabled = false;
                tgVerifyPwdBtn.textContent = 'Submit Password';
            }
        };
    }

    // Telegram Disconnect & Reconnect Buttons
    const tgDisconnectBtn = document.getElementById('disconnect-telegram-btn');
    const tgDisconnectHeaderBtn = document.getElementById('disconnect-telegram-header-btn');
    const tgReconnectHeaderBtn = document.getElementById('reconnect-telegram-header-btn');
    const tgReconnectBodyBtn = document.getElementById('reconnect-telegram-body-btn');

    const disconnectTelegramAccount = async () => {
        try {
            if (tgDisconnectBtn) tgDisconnectBtn.disabled = true;
            if (tgDisconnectHeaderBtn) tgDisconnectHeaderBtn.disabled = true;
            const secureInvoke = getInvoke();
            await secureInvoke('disconnect_telegram_account');
            telegramState.connected = false;
            telegramState.status = { status: 'Disconnected' };
            notify('Telegram account disconnected.');
            await refreshAll();
        } catch (err) {
            notify(`Disconnect failed: ${err.message || String(err)}`);
            console.error('[Telegram] Disconnect error:', err);
            await refreshAll();
        } finally {
            if (tgDisconnectBtn) tgDisconnectBtn.disabled = false;
            if (tgDisconnectHeaderBtn) tgDisconnectHeaderBtn.disabled = false;
        }
    };

    const reconnectTelegramAccount = async () => {
        await disconnectTelegramAccount();
        const panel = document.getElementById('telegram-state-panel');
        const trigger = document.getElementById('telegram-accordion-trigger');
        if (panel) panel.style.display = 'block';
        if (trigger) trigger.classList.add('expanded');
    };

    if (tgDisconnectBtn) tgDisconnectBtn.onclick = disconnectTelegramAccount;
    if (tgDisconnectHeaderBtn) tgDisconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); disconnectTelegramAccount(); };
    if (tgReconnectHeaderBtn) tgReconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); reconnectTelegramAccount(); };
    if (tgReconnectBodyBtn) tgReconnectBodyBtn.onclick = reconnectTelegramAccount;

    // WhatsApp Services Accordion & Button Logic
    const waTrigger = document.getElementById('whatsapp-accordion-trigger');
    if (waTrigger) {
        waTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('input')) return;

            const panel = document.getElementById('whatsapp-state-panel');
            const indicator = waTrigger.querySelector('.expand-indicator');

            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    // Attach real-time event listeners for WhatsApp QR stream and status transitions
    const getListen = () => {
        if (window.__TAURI__?.event?.listen) {
            return window.__TAURI__.event.listen;
        }
        return null;
    };
    const tauriListen = getListen();
    if (tauriListen) {
        tauriListen('whatsapp://qr_received', (event) => {
            const qrUrl = event.payload?.qr;
            if (qrUrl) {
                whatsappState.qr = qrUrl;
                whatsappState.status = { status: 'AwaitingScan', data: { qr_data_url: qrUrl } };
                updateWhatsAppCard();
            }
        });

        tauriListen('whatsapp://pairing_code_received', (event) => {
            const code = event.payload?.code;
            const phone = event.payload?.phone;
            if (code) {
                whatsappState.pairingCode = code;
                whatsappState.phone = phone;
                whatsappState.status = { status: 'AwaitingPairingCode', data: { code, phone } };
                updateWhatsAppCard();
            }
        });

        tauriListen('whatsapp://status_changed', (event) => {
            const p = event.payload;
            if (p) {
                if (p.status === 'Connected') {
                    whatsappState.connected = true;
                    whatsappState.name = p.data?.name || whatsappState.name;
                    whatsappState.phone = p.data?.phone || whatsappState.phone;
                } else if (p.status === 'Disconnected') {
                    whatsappState.connected = false;
                    whatsappState.qr = null;
                    whatsappState.pairingCode = null;
                } else if (p.status === 'AwaitingScan' && p.data?.qr_data_url) {
                    whatsappState.qr = p.data.qr_data_url;
                } else if (p.status === 'AwaitingPairingCode' && p.data?.code) {
                    whatsappState.pairingCode = p.data.code;
                    whatsappState.phone = p.data.phone;
                }
                whatsappState.status = p;
                updateWhatsAppCard();
            }
        });

        tauriListen('instagram://status_changed', (event) => {
            const p = event.payload;
            if (p) {
                if (p.status === 'Connected') {
                    instagramState.connected = true;
                    instagramState.username = p.data?.username || instagramState.username;
                    instagramState.fullName = p.data?.full_name || instagramState.fullName;
                    instagramState.pk = p.data?.pk || instagramState.pk;
                } else if (p.status === 'Disconnected') {
                    instagramState.connected = false;
                }
                instagramState.status = p;
                updateInstagramCard();
            }
        });
    }

    // WhatsApp Auth Tabs: Phone Number vs QR Code
    const waTabPhoneBtn = document.getElementById('whatsapp-tab-phone-btn');
    const waTabQrBtn = document.getElementById('whatsapp-tab-qr-btn');
    const waPhoneContainer = document.getElementById('whatsapp-phone-auth-container');
    const waQrContainer = document.getElementById('whatsapp-qr-container');

    if (waTabPhoneBtn && waTabQrBtn && waPhoneContainer && waQrContainer) {
        waTabPhoneBtn.onclick = () => {
            waTabPhoneBtn.classList.add('active');
            waTabPhoneBtn.style.background = '#25D366';
            waTabPhoneBtn.style.color = '#000';
            waTabQrBtn.classList.remove('active');
            waTabQrBtn.style.background = 'rgba(255,255,255,0.06)';
            waTabQrBtn.style.color = 'var(--text-primary)';
            waPhoneContainer.style.display = 'block';
            waQrContainer.style.display = 'none';
        };

        waTabQrBtn.onclick = () => {
            waTabQrBtn.classList.add('active');
            waTabQrBtn.style.background = '#25D366';
            waTabQrBtn.style.color = '#000';
            waTabPhoneBtn.classList.remove('active');
            waTabPhoneBtn.style.background = 'rgba(255,255,255,0.06)';
            waTabPhoneBtn.style.color = 'var(--text-primary)';
            waQrContainer.style.display = 'flex';
            waPhoneContainer.style.display = 'none';
        };
    }

    // Setup WhatsApp Country Code Dropdown
    setupWhatsAppCountrySelector();

    // Phone Pairing Code Request Button
    const waGetCodeBtn = document.getElementById('whatsapp-get-code-btn');
    const waPhoneInput = document.getElementById('whatsapp-phone-input');
    if (waGetCodeBtn && waPhoneInput) {
        waGetCodeBtn.onclick = async () => {
            const raw = waPhoneInput.value.trim();
            if (!raw) {
                notify('Please enter your phone number.');
                return;
            }

            const cleanPhone = selectedWhatsAppCountryCode + raw.replace(/[^0-9]/g, '');
            try {
                waGetCodeBtn.disabled = true;
                waGetCodeBtn.textContent = 'Requesting...';
                whatsappState.status = { status: 'Connecting' };
                updateWhatsAppCard();

                const secureInvoke = getInvoke();
                const res = await secureInvoke('request_whatsapp_pairing_code', { phone: cleanPhone });
                const code = res?.code || res?.data?.code || res?.pairing_code;
                if (code) {
                    whatsappState.pairingCode = code;
                    whatsappState.phone = cleanPhone;
                    whatsappState.status = { status: 'AwaitingPairingCode', data: { code, phone: cleanPhone } };
                    notify(`Pairing code: ${code}`);
                    updateWhatsAppCard();
                }
                await refreshAll();
            } catch (err) {
                notify(`Pairing code error: ${err}`);
                console.error('[WhatsApp] Pairing code error:', err);
                await refreshAll();
            } finally {
                waGetCodeBtn.disabled = false;
                waGetCodeBtn.textContent = 'Get Code';
            }
        };
    }

    // Copy Pairing Code Button
    const waCopyCodeBtn = document.getElementById('whatsapp-copy-code-btn');
    const waCodeDisplay = document.getElementById('whatsapp-pairing-code-display');
    if (waCopyCodeBtn && waCodeDisplay) {
        waCopyCodeBtn.onclick = async () => {
            const code = waCodeDisplay.textContent.trim().replace(/-/g, '');
            if (code && code !== '----') {
                try {
                    await navigator.clipboard.writeText(code);
                    waCopyCodeBtn.textContent = 'Copied!';
                    setTimeout(() => { waCopyCodeBtn.textContent = 'Copy Code'; }, 2000);
                } catch (_) {}
            }
        };
    }

    const waConnectBtn = document.getElementById('whatsapp-connect-btn');
    if (waConnectBtn) {
        waConnectBtn.onclick = async () => {
            try {
                waConnectBtn.disabled = true;
                waConnectBtn.textContent = 'Generating QR...';
                whatsappState.status = { status: 'GeneratingQR' };
                updateWhatsAppCard();
                const secureInvoke = getInvoke();
                await secureInvoke('start_whatsapp_auth');
                notify('Generating WhatsApp QR Code...');
                await refreshAll();
            } catch (err) {
                notify(`Failed to start WhatsApp: ${err}`);
                console.error('[WhatsApp] Auth start error:', err);
                await refreshAll();
            } finally {
                waConnectBtn.disabled = false;
                waConnectBtn.textContent = 'Refresh QR Code';
            }
        };
    }

    // WhatsApp Disconnect & Reconnect Buttons
    const waDisconnectBtn = document.getElementById('disconnect-whatsapp-btn');
    const waDisconnectHeaderBtn = document.getElementById('disconnect-whatsapp-header-btn');
    const waReconnectHeaderBtn = document.getElementById('reconnect-whatsapp-header-btn');
    const waReconnectBodyBtn = document.getElementById('reconnect-whatsapp-body-btn');

    const disconnectWhatsAppAccount = async () => {
        try {
            if (waDisconnectBtn) waDisconnectBtn.disabled = true;
            if (waDisconnectHeaderBtn) waDisconnectHeaderBtn.disabled = true;
            const secureInvoke = getInvoke();
            await secureInvoke('disconnect_whatsapp_account');
            whatsappState.connected = false;
            whatsappState.status = { status: 'Disconnected' };
            whatsappState.pairingCode = null;
            notify('WhatsApp account disconnected.');
            await refreshAll();
        } catch (err) {
            notify(`Disconnect failed: ${err.message || String(err)}`);
            console.error('[WhatsApp] Disconnect error:', err);
            await refreshAll();
        } finally {
            if (waDisconnectBtn) waDisconnectBtn.disabled = false;
            if (waDisconnectHeaderBtn) waDisconnectHeaderBtn.disabled = false;
        }
    };

    const reconnectWhatsAppAccount = async () => {
        await disconnectWhatsAppAccount();
        const panel = document.getElementById('whatsapp-state-panel');
        const trigger = document.getElementById('whatsapp-accordion-trigger');
        if (panel) panel.style.display = 'block';
        if (trigger) trigger.classList.add('expanded');
    };

    if (waDisconnectBtn) waDisconnectBtn.onclick = disconnectWhatsAppAccount;
    if (waDisconnectHeaderBtn) waDisconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); disconnectWhatsAppAccount(); };
    if (waReconnectHeaderBtn) waReconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); reconnectWhatsAppAccount(); };
    if (waReconnectBodyBtn) waReconnectBodyBtn.onclick = reconnectWhatsAppAccount;

    // Instagram Accordion & Button Logic
    const igTrigger = document.getElementById('instagram-accordion-trigger');
    if (igTrigger) {
        igTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('input')) return;

            const panel = document.getElementById('instagram-state-panel');
            const indicator = igTrigger.querySelector('.connector-expand-icon');

            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(90deg)' : 'rotate(0deg)';
            }
        };
    }

    // Instagram Auth Tabs Logic (Password vs Session Cookie)
    const igTabPwdBtn = document.getElementById('instagram-tab-password-btn');
    const igTabCookieBtn = document.getElementById('instagram-tab-cookie-btn');
    const igLoginForm = document.getElementById('instagram-login-form');
    const igCookieForm = document.getElementById('instagram-cookie-form');

    if (igTabPwdBtn && igTabCookieBtn && igLoginForm && igCookieForm) {
        igTabPwdBtn.onclick = () => {
            igTabPwdBtn.classList.add('active');
            igTabPwdBtn.style.background = 'linear-gradient(45deg, #f09433, #dc2743, #bc1888)';
            igTabPwdBtn.style.color = '#fff';
            igTabPwdBtn.style.border = 'none';

            igTabCookieBtn.classList.remove('active');
            igTabCookieBtn.style.background = 'rgba(255,255,255,0.06)';
            igTabCookieBtn.style.color = 'var(--text-primary)';
            igTabCookieBtn.style.border = '1px solid var(--border)';

            igLoginForm.style.display = 'block';
            igCookieForm.style.display = 'none';
        };

        igTabCookieBtn.onclick = () => {
            igTabCookieBtn.classList.add('active');
            igTabCookieBtn.style.background = 'linear-gradient(45deg, #f09433, #dc2743, #bc1888)';
            igTabCookieBtn.style.color = '#fff';
            igTabCookieBtn.style.border = 'none';

            igTabPwdBtn.classList.remove('active');
            igTabPwdBtn.style.background = 'rgba(255,255,255,0.06)';
            igTabPwdBtn.style.color = 'var(--text-primary)';
            igTabPwdBtn.style.border = '1px solid var(--border)';

            igLoginForm.style.display = 'none';
            igCookieForm.style.display = 'block';
        };
    }

    // Instagram Password Login Button
    const igLoginBtn = document.getElementById('instagram-login-btn');
    const igUserInput = document.getElementById('instagram-username-input');
    const igPassInput = document.getElementById('instagram-password-input');
    if (igLoginBtn && igUserInput && igPassInput) {
        igLoginBtn.onclick = async () => {
            const username = igUserInput.value.trim();
            const password = igPassInput.value.trim();
            if (!username || !password) {
                notify('Please enter both Instagram username and password.');
                return;
            }

            try {
                igLoginBtn.disabled = true;
                igLoginBtn.textContent = 'Logging in...';
                instagramState.status = { status: 'Authenticating' };
                updateInstagramCard();

                const secureInvoke = getInvoke();
                const res = await secureInvoke('login_instagram', { username, password });
                if (res?.status === 'connected') {
                    notify(`Logged in as @${res.user?.username || username}`);
                } else if (res?.status === 'awaiting_2fa') {
                    notify('2FA security code required. Enter code below.');
                } else if (res?.status === 'awaiting_checkpoint') {
                    notify('Checkpoint verification code sent to your email/phone.');
                }
                await refreshAll();
            } catch (err) {
                notify(`Instagram login error: ${err}`);
                console.error('[Instagram] Login error:', err);
                await refreshAll();
            } finally {
                igLoginBtn.disabled = false;
                igLoginBtn.textContent = 'Log In to Instagram';
            }
        };
    }

    // Instagram Session Cookie Login Button
    const igLoginSessionBtn = document.getElementById('instagram-login-session-btn');
    const igSessionInput = document.getElementById('instagram-sessionid-input');
    if (igLoginSessionBtn && igSessionInput) {
        igLoginSessionBtn.onclick = async () => {
            const sessionId = igSessionInput.value.trim();
            if (!sessionId) {
                notify('Please enter a valid Instagram sessionid cookie.');
                return;
            }

            try {
                igLoginSessionBtn.disabled = true;
                igLoginSessionBtn.textContent = 'Connecting...';
                instagramState.status = { status: 'Authenticating' };
                updateInstagramCard();

                const secureInvoke = getInvoke();
                const res = await secureInvoke('login_instagram_session', { sessionId });
                if (res?.status === 'connected') {
                    notify(`Connected as @${res.user?.username || 'Instagram user'}`);
                }
                await refreshAll();
            } catch (err) {
                notify(`Session connection failed: ${err}`);
                console.error('[Instagram] Session cookie login error:', err);
                await refreshAll();
            } finally {
                igLoginSessionBtn.disabled = false;
                igLoginSessionBtn.textContent = 'Connect with Session Cookie';
            }
        };
    }

    // Instagram 2FA Submit Button
    const igSubmit2faBtn = document.getElementById('instagram-submit-2fa-btn');
    const ig2faInput = document.getElementById('instagram-2fa-input');
    if (igSubmit2faBtn && ig2faInput) {
        igSubmit2faBtn.onclick = async () => {
            const code = ig2faInput.value.trim();
            if (!code) {
                notify('Please enter the 2FA security code.');
                return;
            }

            try {
                igSubmit2faBtn.disabled = true;
                igSubmit2faBtn.textContent = 'Verifying...';
                const tfi = typeof instagramState.status?.data === 'object' ? instagramState.status?.data?.two_factor_identifier : '';

                const secureInvoke = getInvoke();
                await secureInvoke('submit_instagram_2fa', { code, twoFactorIdentifier: tfi || '' });
                notify('2FA code verified. Connected!');
                await refreshAll();
            } catch (err) {
                notify(`2FA verification failed: ${err}`);
                console.error('[Instagram] 2FA error:', err);
                await refreshAll();
            } finally {
                igSubmit2faBtn.disabled = false;
                igSubmit2faBtn.textContent = 'Verify Code';
            }
        };
    }

    // Instagram Checkpoint Submit Button
    const igSubmitCheckpointBtn = document.getElementById('instagram-submit-checkpoint-btn');
    const igCheckpointInput = document.getElementById('instagram-checkpoint-input');
    if (igSubmitCheckpointBtn && igCheckpointInput) {
        igSubmitCheckpointBtn.onclick = async () => {
            const code = igCheckpointInput.value.trim();
            if (!code) {
                notify('Please enter the verification code.');
                return;
            }

            try {
                igSubmitCheckpointBtn.disabled = true;
                igSubmitCheckpointBtn.textContent = 'Confirming...';

                const secureInvoke = getInvoke();
                await secureInvoke('submit_instagram_checkpoint', { code });
                notify('Checkpoint verified. Connected!');
                await refreshAll();
            } catch (err) {
                notify(`Verification failed: ${err}`);
                console.error('[Instagram] Checkpoint error:', err);
                await refreshAll();
            } finally {
                igSubmitCheckpointBtn.disabled = false;
                igSubmitCheckpointBtn.textContent = 'Confirm';
            }
        };
    }

    // Instagram Disconnect & Reconnect Buttons
    const igDisconnectBtn = document.getElementById('disconnect-instagram-btn');
    const igDisconnectHeaderBtn = document.getElementById('disconnect-instagram-header-btn');
    const igReconnectHeaderBtn = document.getElementById('reconnect-instagram-header-btn');
    const igReconnectBodyBtn = document.getElementById('reconnect-instagram-body-btn');

    const disconnectInstagramAccount = async () => {
        try {
            if (igDisconnectBtn) igDisconnectBtn.disabled = true;
            if (igDisconnectHeaderBtn) igDisconnectHeaderBtn.disabled = true;
            const secureInvoke = getInvoke();
            await secureInvoke('disconnect_instagram_account');
            instagramState.connected = false;
            instagramState.status = { status: 'Disconnected' };
            notify('Instagram account disconnected.');
            await refreshAll();
        } catch (err) {
            notify(`Disconnect failed: ${err.message || String(err)}`);
            console.error('[Instagram] Disconnect error:', err);
            await refreshAll();
        } finally {
            if (igDisconnectBtn) igDisconnectBtn.disabled = false;
            if (igDisconnectHeaderBtn) igDisconnectHeaderBtn.disabled = false;
        }
    };

    const reconnectInstagramAccount = async () => {
        await disconnectInstagramAccount();
        const panel = document.getElementById('instagram-state-panel');
        const trigger = document.getElementById('instagram-accordion-trigger');
        if (panel) panel.style.display = 'block';
        if (trigger) trigger.classList.add('expanded');
    };

    if (igDisconnectBtn) igDisconnectBtn.onclick = disconnectInstagramAccount;
    if (igDisconnectHeaderBtn) igDisconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); disconnectInstagramAccount(); };
    if (igReconnectHeaderBtn) igReconnectHeaderBtn.onclick = (e) => { e.stopPropagation(); reconnectInstagramAccount(); };
    if (igReconnectBodyBtn) igReconnectBodyBtn.onclick = reconnectInstagramAccount;

    // Discord Accordion & Button Logic
    const discordTrigger = document.getElementById('discord-accordion-trigger');
    if (discordTrigger) {
        discordTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('input')) return;
            const panel = document.getElementById('discord-state-panel');
            const indicator = discordTrigger.querySelector('.expand-indicator');
            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    const discordConnectBtn = document.getElementById('discord-connect-btn');
    const discordTokenInput = document.getElementById('discord-token-input');
    if (discordConnectBtn) {
        discordConnectBtn.onclick = async () => {
            const token = discordTokenInput ? discordTokenInput.value.trim() : '';
            try {
                discordConnectBtn.disabled = true;
                discordConnectBtn.textContent = 'Connecting...';
                const secureInvoke = getInvoke();
                const res = await secureInvoke('connect_discord_bot', { token });
                if (res?.status === 'connected') {
                    discordState.connected = true;
                    discordState.botUsername = res.bot_username;
                    notify(`Discord connected: @${res.bot_username}`);
                    updateDiscordCard();
                }
            } catch (err) {
                notify(`Discord connection failed: ${err}`);
            } finally {
                discordConnectBtn.disabled = false;
                discordConnectBtn.textContent = 'Log In with Discord';
            }
        };
    }

    const disconnectDiscordBtn = document.getElementById('disconnect-discord-btn');
    if (disconnectDiscordBtn) {
        disconnectDiscordBtn.onclick = async () => {
            try {
                const secureInvoke = getInvoke();
                await secureInvoke('disconnect_discord_account');
                discordState.connected = false;
                notify('Discord disconnected.');
                updateDiscordCard();
            } catch (err) {
                notify(`Disconnect failed: ${err}`);
            }
        };
    }

    // Slack Accordion & Button Logic
    const slackTrigger = document.getElementById('slack-accordion-trigger');
    if (slackTrigger) {
        slackTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('input')) return;
            const panel = document.getElementById('slack-state-panel');
            const indicator = slackTrigger.querySelector('.expand-indicator');
            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    const slackConnectBtn = document.getElementById('slack-connect-btn');
    const slackTokenInput = document.getElementById('slack-token-input');
    if (slackConnectBtn) {
        slackConnectBtn.onclick = async () => {
            const token = slackTokenInput ? slackTokenInput.value.trim() : '';
            try {
                slackConnectBtn.disabled = true;
                slackConnectBtn.textContent = 'Connecting...';
                const secureInvoke = getInvoke();
                const res = await secureInvoke('connect_slack_account', { token });
                if (res?.status === 'connected') {
                    slackState.connected = true;
                    slackState.botUsername = res.bot_username;
                    slackState.teamName = res.team_name;
                    notify(`Slack connected: @${res.bot_username} in ${res.team_name}`);
                    updateSlackCard();
                }
            } catch (err) {
                notify(`Slack connection failed: ${err}`);
            } finally {
                slackConnectBtn.disabled = false;
                slackConnectBtn.textContent = 'Log In with Slack';
            }
        };
    }

    const disconnectSlackBtn = document.getElementById('disconnect-slack-btn');
    if (disconnectSlackBtn) {
        disconnectSlackBtn.onclick = async () => {
            try {
                const secureInvoke = getInvoke();
                await secureInvoke('disconnect_slack_account');
                slackState.connected = false;
                notify('Slack disconnected.');
                updateSlackCard();
            } catch (err) {
                notify(`Disconnect failed: ${err}`);
            }
        };
    }

    const disconnectDiscordHeaderBtn = document.getElementById('disconnect-discord-header-btn');
    if (disconnectDiscordHeaderBtn) {
        disconnectDiscordHeaderBtn.onclick = async () => {
            try {
                const secureInvoke = getInvoke();
                await secureInvoke('disconnect_discord_account');
                discordState.connected = false;
                notify('Discord Bot disconnected.');
                updateDiscordCard();
            } catch (err) {
                notify(`Disconnect failed: ${err}`);
            }
        };
    }

    const disconnectSlackHeaderBtn = document.getElementById('disconnect-slack-header-btn');
    if (disconnectSlackHeaderBtn) {
        disconnectSlackHeaderBtn.onclick = async () => {
            try {
                const secureInvoke = getInvoke();
                await secureInvoke('disconnect_slack_account');
                slackState.connected = false;
                notify('Slack disconnected.');
                updateSlackCard();
            } catch (err) {
                notify(`Disconnect failed: ${err}`);
            }
        };
    }




    // Microsoft Services Accordion Logic
    const msTrigger = document.getElementById('microsoft-accordion-trigger');
    if (msTrigger) {
        msTrigger.onclick = (e) => {
            // Don't toggle if clicking a button inside the card
            if (e.target.closest('button') || e.target.closest('.toggle-switch')) return;

            const panel = document.getElementById('microsoft-state-panel');
            const list = document.getElementById('microsoft-services-list');
            const indicator = msTrigger.querySelector('.expand-indicator');

            if (panel && list) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                list.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    // Google Services Accordion Logic
    const googleTrigger = document.getElementById('google-accordion-trigger');
    if (googleTrigger) {
        googleTrigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('.toggle-switch')) return;

            const panel = document.getElementById('google-state-panel');
            const list = document.getElementById('google-services-list');
            const indicator = googleTrigger.querySelector('.expand-indicator');

            if (panel && list) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                list.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    // Generic helper for app accordions
    function wireAccordion(triggerId, panelId, listId) {
        const trigger = document.getElementById(triggerId);
        if (!trigger) return;
        trigger.onclick = (e) => {
            if (e.target.closest('button') || e.target.closest('.toggle-switch') || e.target.closest('input')) return;

            const panel = document.getElementById(panelId);
            const list = listId ? document.getElementById(listId) : null;
            const indicator = trigger.querySelector('.expand-indicator');

            if (panel) {
                const isHidden = panel.style.display === 'none';
                panel.style.display = isHidden ? 'block' : 'none';
                if (list) list.style.display = isHidden ? 'block' : 'none';
                if (indicator) indicator.style.transform = isHidden ? 'rotate(180deg)' : 'rotate(0deg)';
            }
        };
    }

    wireAccordion('github-accordion-trigger', 'github-state-panel');
    wireAccordion('discord-accordion-trigger', 'discord-state-panel');
    wireAccordion('slack-accordion-trigger', 'slack-state-panel');
    wireAccordion('notion-accordion-trigger', 'notion-state-panel');
    wireAccordion('whatsapp-accordion-trigger', 'whatsapp-state-panel');

    function wireAccountConnector(btnId, inputId, pillId, accountId, statusTextId, appName) {
        const btn = document.getElementById(btnId);
        if (!btn) return;
        btn.onclick = async () => {
            const inputVal = document.getElementById(inputId)?.value?.trim();
            if (!inputVal) {
                notify(`Please enter your ${appName} account or identifier.`);
                return;
            }

            const pill = document.getElementById(pillId);
            const account = document.getElementById(accountId);
            const statusText = document.getElementById(statusTextId);

            btn.textContent = 'Connecting...';
            btn.disabled = true;

            try {
                const secureInvoke = getInvoke();
                if (secureInvoke) {
                    await secureInvoke('connect_connector', {
                        connectorId: `${appName.toLowerCase()}-default`
                    }).catch(() => {});
                }

                if (pill) {
                    pill.textContent = 'Connected';
                    pill.className = 'google-state-pill active';
                }
                if (account) account.textContent = `Connected as ${inputVal}`;
                if (statusText) statusText.textContent = `${appName} connected and ready for AI actions.`;
                btn.textContent = 'Connected';
                btn.style.background = 'rgba(16, 163, 127, 0.2)';
                btn.style.borderColor = 'rgba(16, 163, 127, 0.4)';
                btn.style.color = '#10a37f';
                notify(`${appName} connected for ${inputVal}`);
            } catch (err) {
                console.error(`[Connectors] ${appName} connection error:`, err);
                btn.textContent = `Connect ${appName}`;
                btn.disabled = false;
            }
            await refreshAll();
        };
    }    function wireDisconnectBtn(btnId, connectorId, appName) {
        const btn = document.getElementById(btnId);
        if (!btn) return;
        btn.onclick = async () => {
            btn.disabled = true;
            btn.textContent = 'Disconnecting...';
            try {
                const secureInvoke = getInvoke();
                await secureInvoke('disconnect_connector', { connectorId });
                notify(`${appName} disconnected.`);
                await refreshAll();
            } catch (err) {
                notify(`Failed to disconnect ${appName}: ${err}`);
            } finally {
                btn.disabled = false;
                btn.textContent = 'Disconnect';
            }
        };
    }

    wireDisconnectBtn('github-disconnect-btn', 'github-default', 'GitHub');
    wireDisconnectBtn('discord-disconnect-btn', 'discord-default', 'Discord');
    wireDisconnectBtn('slack-disconnect-btn', 'slack-default', 'Slack');
    wireDisconnectBtn('notion-disconnect-btn', 'notion-default', 'Notion');
    wireDisconnectBtn('whatsapp-disconnect-btn', 'whatsapp-default', 'WhatsApp');

    await refreshAll();
}

function wireServiceToggle(elementId, service) {
    const toggle = document.getElementById(elementId);
    if (!toggle || toggle.dataset.listener === 'true') return;

    toggle.addEventListener('change', (event) => {
        toggleService(service, event.target.checked);
    });
    toggle.dataset.listener = 'true';
}

let isRefreshing = false;

async function refreshAll() {
    if (isRefreshing) return;
    isRefreshing = true;
    try {
        const secureInvoke = getInvoke();
        connectors = await secureInvoke('list_connectors');
        const status = await secureInvoke('get_google_status');
        googleState = normalizeGoogleState(status);
        const msStatus = await secureInvoke('get_microsoft_status');
        microsoftState = normalizeMicrosoftState(msStatus);

        // Fetch Telegram status
        try {
            const tgStatus = await secureInvoke('get_telegram_status');
            telegramState = {
                connected: tgStatus.connected,
                configured: tgStatus.configured,
                status: tgStatus.status,
                firstName: tgStatus.firstName,
                username: tgStatus.username,
                phone: tgStatus.phone
            };
        } catch (tgErr) {
            console.error('[Connectors] Failed to fetch Telegram status:', tgErr);
        }

        // Fetch WhatsApp status
        try {
            const waStatus = await secureInvoke('get_whatsapp_status');
            if (waStatus) {
                const codeFromStatus = waStatus.pairing_code || waStatus.pairingCode || (waStatus.status?.status === 'AwaitingPairingCode' ? waStatus.status?.data?.code : null);
                whatsappState = {
                    connected: waStatus.connected,
                    status: waStatus.status,
                    name: waStatus.name,
                    phone: waStatus.phone || whatsappState.phone,
                    qr: waStatus.qr,
                    pairingCode: codeFromStatus || whatsappState.pairingCode
                };
            }
        } catch (waErr) {
            console.warn('[Connectors] Failed to fetch WhatsApp status:', waErr);
        }

        // Fetch Instagram status
        try {
            const igStatus = await secureInvoke('get_instagram_status');
            if (igStatus) {
                instagramState = {
                    connected: igStatus.connected,
                    status: igStatus.status,
                    username: igStatus.username,
                    fullName: igStatus.full_name,
                    pk: igStatus.pk
                };
            }
        } catch (igErr) {
            console.warn('[Connectors] Failed to fetch Instagram status:', igErr);
        }

        // Fetch Discord status
        try {
            const dcStatus = await secureInvoke('get_discord_status');
            if (dcStatus?.status === 'Connected' || dcStatus?.status?.Connected) {
                const data = dcStatus.data || dcStatus.status?.Connected || {};
                discordState = {
                    connected: true,
                    botUsername: data.bot_username || 'Bot',
                    botId: data.bot_id || ''
                };
            } else {
                discordState = { connected: false, botUsername: '', botId: '' };
            }
            updateDiscordCard();
        } catch (dcErr) {
            console.warn('[Connectors] Failed to fetch Discord status:', dcErr);
        }

        // Fetch Slack status
        try {
            const slStatus = await secureInvoke('get_slack_status');
            if (slStatus?.status === 'Connected' || slStatus?.status?.Connected) {
                const data = slStatus.data || slStatus.status?.Connected || {};
                slackState = {
                    connected: true,
                    botUsername: data.bot_username || 'Bot',
                    teamName: data.team_name || 'Workspace'
                };
            } else {
                slackState = { connected: false, botUsername: '', teamName: '' };
            }
            updateSlackCard();
        } catch (slErr) {
            console.warn('[Connectors] Failed to fetch Slack status:', slErr);
        }

        renderConnectorsUI();
    } catch (err) {
        console.error('[Connectors] Failed to refresh state:', err);
    } finally {
        isRefreshing = false;
    }
}

function normalizeGoogleState(status) {
    return {
        ...createDefaultGoogleState(),
        ...status,
        selectedServices: {
            ...createDefaultGoogleState().selectedServices,
            ...(status?.selectedServices || {})
        },
        grantedServices: {
            ...createDefaultGoogleState().grantedServices,
            ...(status?.grantedServices || {})
        },
        grantedScopes: Array.isArray(status?.grantedScopes) ? status.grantedScopes : []
    };
}

function renderConnectorsUI() {
    syncGooglePolling();
    updateGoogleCard();
    syncMicrosoftPolling();
    updateMicrosoftCard();
    syncTelegramPolling();
    updateTelegramCard();
    syncWhatsAppPolling();
    updateWhatsAppCard();
    syncInstagramPolling();
    updateInstagramCard();
    updateGenericConnectorsUI();

    // Dynamically show/hide Connected Services in footer strip based on actual connection state
    const googleStatusItem = document.getElementById('service-status-google');
    if (googleStatusItem) {
        googleStatusItem.style.display = googleState.connected ? 'inline-flex' : 'none';
        const dot = document.getElementById('google-service-dot');
        if (dot) {
            dot.className = 'service-dot success';
        }
    }

    const microsoftStatusItem = document.getElementById('service-status-microsoft');
    if (microsoftStatusItem) {
        microsoftStatusItem.style.display = microsoftState.connected ? 'inline-flex' : 'none';
        const dot = document.getElementById('microsoft-service-dot');
        if (dot) {
            dot.className = 'service-dot success';
        }
    }

    let telegramStatusItem = document.getElementById('service-status-telegram');
    if (!telegramStatusItem) {
        const footerContainer = document.querySelector('.services-list-inline');
        if (footerContainer) {
            telegramStatusItem = document.createElement('div');
            telegramStatusItem.className = 'service-status-item';
            telegramStatusItem.id = 'service-status-telegram';
            telegramStatusItem.innerHTML = `
                <span class="service-dot success" id="telegram-service-dot"></span>
                <span>Telegram Messenger</span>
            `;
            footerContainer.appendChild(telegramStatusItem);
        }
    }
    if (telegramStatusItem) {
        telegramStatusItem.style.display = telegramState.connected ? 'inline-flex' : 'none';
    }
}

function updateGoogleCard() {
    const card = document.querySelector('.google-card');
    const statusText = document.getElementById('google-status-text');
    const connectBtn = document.getElementById('connect-google-btn');
    const disconnectBtn = document.getElementById('disconnect-google-btn');
    const statePill = document.getElementById('google-state-pill');
    const stateAccount = document.getElementById('google-state-account');
    const stateDetail = document.getElementById('google-state-detail');

    if (!card || !statusText || !connectBtn || !disconnectBtn || !statePill || !stateAccount || !stateDetail) return;

    const selected = googleState.selectedServices || {};
    const granted = googleState.grantedServices || {};
    const connected = Boolean(googleState.connected);
    const authConfigured = Boolean(googleState.authConfigured);
    const hasSelection = Object.values(selected).some(Boolean);
    const statusKind = getGoogleStatusKind();
    const isPending = statusKind === 'AwaitingBrowser' || statusKind === 'Connecting';

    card.classList.toggle('connected', connected);

    setToggleState('gmail-toggle', Boolean(selected.gmail));
    setToggleState('calendar-toggle', Boolean(selected.calendar));
    setToggleState('drive-toggle', Boolean(selected.drive));
    setToggleState('youtube-toggle', Boolean(selected.youtube));
    setToggleState('keep-toggle', Boolean(selected.keep));
    setToggleState('maps-toggle', Boolean(selected.maps));
    setToggleState('contacts-toggle', Boolean(selected.contacts));
    setToggleState('tasks-toggle', Boolean(selected.tasks));
    setToggleState('docs-toggle', Boolean(selected.docs));
    setToggleState('sheets-toggle', Boolean(selected.sheets));
    setToggleState('slides-toggle', Boolean(selected.slides));

    updateServiceBadge('gmail', Boolean(selected.gmail), Boolean(granted.gmail), connected, googleState.needsReconnect);
    updateServiceBadge('calendar', Boolean(selected.calendar), Boolean(granted.calendar), connected, googleState.needsReconnect);
    updateServiceBadge('drive', Boolean(selected.drive), Boolean(granted.drive), connected, googleState.needsReconnect);
    updateServiceBadge('youtube', Boolean(selected.youtube), Boolean(granted.youtube), connected, googleState.needsReconnect);
    updateServiceBadge('keep', Boolean(selected.keep), Boolean(granted.keep), connected, googleState.needsReconnect);
    updateServiceBadge('maps', Boolean(selected.maps), Boolean(granted.maps), connected, googleState.needsReconnect);
    updateServiceBadge('contacts', Boolean(selected.contacts), Boolean(granted.contacts), connected, googleState.needsReconnect);
    updateServiceBadge('tasks', Boolean(selected.tasks), Boolean(granted.tasks), connected, googleState.needsReconnect);
    updateServiceBadge('docs', Boolean(selected.docs), Boolean(granted.docs), connected, googleState.needsReconnect);
    updateServiceBadge('sheets', Boolean(selected.sheets), Boolean(granted.sheets), connected, googleState.needsReconnect);
    updateServiceBadge('slides', Boolean(selected.slides), Boolean(granted.slides), connected, googleState.needsReconnect);

    connectBtn.disabled = !hasSelection;
    connectBtn.textContent = isPending
        ? 'Cancel Sign-In'
        : connected
        ? (googleState.needsReconnect ? 'Update Access' : 'Reconnect Google')
        : 'Connect Google';

    disconnectBtn.style.display = connected && !isPending ? 'inline-flex' : 'none';

    statusText.textContent = buildStatusText();
    const summary = buildStatusSummary();
    statePill.className = `google-state-pill ${summary.tone}`;
    statePill.textContent = summary.label;
    stateAccount.textContent = summary.account;
    stateDetail.textContent = summary.detail;
}

function buildStatusText() {
    if (!googleState.authConfigured) {
        return 'Google login is not configured for this build yet.';
    }

    if (googleState.connected) {
        return `Connected as ${googleState.email || 'Google account'}`;
    }

    const kind = getGoogleStatusKind();
    if (kind === 'AwaitingBrowser') {
        return 'Complete Google sign-in in the system browser.';
    }
    if (kind === 'Connecting') {
        return 'Preparing secure OAuth flow.';
    }
    if (kind === 'Refreshing') {
        return 'Refreshing Google access token.';
    }
    if (kind === 'Error') {
        return getGoogleStatusData()?.message || 'Google connection failed.';
    }

    return 'Select apps and press Connect Google.';
}

function buildStatusSummary() {
    const kind = getGoogleStatusKind();
    const data = getGoogleStatusData();
    const selected = googleState.selectedServices || {};
    const selectedList = [];
    if (selected.gmail) selectedList.push('Gmail');
    if (selected.calendar) selectedList.push('Calendar');
    if (selected.drive) selectedList.push('Drive');
    if (selected.youtube) selectedList.push('YouTube');
    if (selected.keep) selectedList.push('Keep');
    if (selected.maps) selectedList.push('Maps');
    if (selected.contacts) selectedList.push('Contacts');
    if (selected.tasks) selectedList.push('Tasks');
    if (selected.docs) selectedList.push('Docs');
    if (selected.sheets) selectedList.push('Sheets');
    if (selected.slides) selectedList.push('Slides');
    const selectedText = selectedList.length > 0 ? selectedList.join(', ') : 'nothing';

    if (!googleState.authConfigured) {
        return {
            tone: 'warning',
            label: 'Setup required',
            account: 'Google OAuth client is missing',
            detail: 'This build still needs Google OAuth credentials before users can connect an account.'
        };
    }

    if (kind === 'AwaitingBrowser') {
        return {
            tone: 'pending',
            label: 'Waiting for approval',
            account: 'Browser sign-in in progress',
            detail: 'Finish the Google confirmation in the browser, or press Cancel Sign-In in the app.'
        };
    }

    if (kind === 'Connecting') {
        return {
            tone: 'pending',
            label: 'Starting sign-in',
            account: 'Preparing secure Google login',
            detail: `Requested access: ${selectedText}.`
        };
    }

    if (kind === 'Refreshing') {
        return {
            tone: 'pending',
            label: 'Refreshing',
            account: googleState.email || 'Google account',
            detail: 'Refreshing Google access in the background.'
        };
    }

    if (kind === 'Connected') {
        return {
            tone: 'success',
            label: googleState.needsReconnect ? 'Needs update' : 'Connected',
            account: googleState.email || 'Google account',
            detail: googleState.needsReconnect
                ? `Connection succeeded, but selected apps changed. Press Update Access to refresh permissions for ${selectedText}.`
                : `Connected successfully. The AI can now use ${selectedText}.`
        };
    }

    if (kind === 'Error') {
        const message = data?.message || 'Google connection failed.';
        const lowered = String(message).toLowerCase();
        const detail = lowered.includes('access_denied')
            ? 'Google denied access. Add this account as a test user in Google Auth Platform, then try again.'
            : message;
        return {
            tone: 'error',
            label: 'Connection failed',
            account: googleState.email || 'No account connected',
            detail,
        };
    }

    return {
        tone: 'idle',
        label: 'Not connected',
        account: 'No Google account connected',
        detail: `Choose which apps the AI can use (${selectedText}), then press Connect Google.`
    };
}

function updateServiceBadge(service, selected, granted, connected, needsReconnect) {
    const badge = document.getElementById(`${service}-status-badge`);
    if (!badge) return;

    badge.className = 'service-badge';

    if (!selected) {
        badge.classList.add('off');
        badge.textContent = 'Off';
        return;
    }

    if (granted) {
        badge.classList.add('connected');
        badge.textContent = 'Connected';
        return;
    }

    if (connected && needsReconnect) {
        badge.classList.add('reconnect');
        badge.textContent = 'Reconnect';
        return;
    }

    badge.classList.add('pending');
    badge.textContent = connected ? 'Not Granted' : 'Selected';
}

function setToggleState(elementId, checked) {
    const toggle = document.getElementById(elementId);
    if (toggle) {
        toggle.checked = checked;
    }
}

function getGoogleStatusKind() {
    return googleState?.status?.status || 'Disconnected';
}

function getGoogleStatusData() {
    return googleState?.status?.data || null;
}

async function connectGoogleAccount() {
    const btn = document.getElementById('connect-google-btn');
    if (!btn) return;

    const statusKind = getGoogleStatusKind();
    if (statusKind === 'AwaitingBrowser' || statusKind === 'Connecting') {
        try {
            const secureInvoke = getInvoke();
            await secureInvoke('cancel_google_connect');
            await refreshAll();
            notify('Google sign-in cancelled.');
        } catch (err) {
            console.error('[Connectors] Failed to cancel Google sign-in:', err);
        }
        return;
    }

    if (!googleState.authConfigured) {
        googleState.status = {
            status: 'Error',
            data: { message: 'Google client setup is missing in this build.' }
        };
        renderConnectorsUI();
        notify('Google login is not configured. Add GOOGLE_CLIENT_ID to src-tauri/.env and restart the app.');
        return;
    }

    const originalText = btn.textContent;
    try {
        googleState.status = { status: 'Connecting' };
        renderConnectorsUI();
        const secureInvoke = getInvoke();
        await secureInvoke('connect_google_account');
        setTimeout(refreshAll, 300);
    } catch (err) {
        console.error('[Connectors] Google connection failed:', err);
        btn.textContent = 'Retry Connect';
    } finally {
        if (btn.textContent === 'Connect Google') {
            btn.textContent = originalText;
        }
    }
}

async function disconnectGoogleAccount() {
    try {
        const secureInvoke = getInvoke();
        await secureInvoke('disconnect_google_account');
        await refreshAll();
    } catch (err) {
        console.error('[Connectors] Disconnect failed:', err);
    }
}

async function toggleService(service, enabled) {
    try {
        const secureInvoke = getInvoke();
        await secureInvoke('toggle_google_service', { service, enabled });
        googleState.selectedServices[service] = enabled;
        renderConnectorsUI();
    } catch (err) {
        console.error(`[Connectors] Failed to toggle ${service}:`, err);
        refreshAll();
    }
}

function showAppsSubmenu() {
    // Rely on classes instead of direct style.display to avoid overriding CSS and breaking navigation
    document.querySelectorAll('.settings-submenu').forEach((menu) => {
        menu.classList.remove('active');
    });

    const menu = document.getElementById('apps-submenu');
    if (menu) {
        menu.classList.add('active');
        // Defer refreshAll until AFTER the slide-in CSS transition (200ms) completes to eliminate click lag
        setTimeout(() => {
            refreshAll();
        }, 220);
    }
}

function openGoogleSetup() {
    const settingsModal = document.getElementById('settings-modal');
    if (settingsModal) {
        settingsModal.style.display = 'block';
    }
    showAppsSubmenu();
}

function syncGooglePolling() {
    const statusKind = getGoogleStatusKind();
    const shouldPoll = statusKind === 'AwaitingBrowser' || statusKind === 'Connecting' || statusKind === 'Refreshing';

    if (shouldPoll && !googleStatusPollTimer) {
        googleStatusPollTimer = setInterval(() => {
            refreshAll();
        }, 1500);
        return;
    }

    if (!shouldPoll && googleStatusPollTimer) {
        clearInterval(googleStatusPollTimer);
        googleStatusPollTimer = null;
    }
}



function wireMicrosoftServiceToggle(elementId, service) {
    const toggle = document.getElementById(elementId);
    if (!toggle || toggle.dataset.listener === 'true') return;

    toggle.addEventListener('change', (event) => {
        toggleMicrosoftService(service, event.target.checked);
    });
    toggle.dataset.listener = 'true';
}

function normalizeMicrosoftState(status) {
    return {
        ...createDefaultMicrosoftState(),
        ...status,
        selectedServices: {
            ...createDefaultMicrosoftState().selectedServices,
            ...(status?.selectedServices || {})
        },
        grantedServices: {
            ...createDefaultMicrosoftState().grantedServices,
            ...(status?.grantedServices || {})
        },
        grantedScopes: Array.isArray(status?.grantedScopes) ? status.grantedScopes : []
    };
}

function updateMicrosoftCard() {
    const card = document.querySelector('.microsoft-card');
    const statusText = document.getElementById('microsoft-status-text');
    const connectBtn = document.getElementById('connect-microsoft-btn');
    const disconnectBtn = document.getElementById('disconnect-microsoft-btn');
    const statePill = document.getElementById('microsoft-state-pill');
    const stateAccount = document.getElementById('microsoft-state-account');
    const stateDetail = document.getElementById('microsoft-state-detail');

    if (!card || !statusText || !connectBtn || !disconnectBtn || !statePill || !stateAccount || !stateDetail) return;

    const selected = microsoftState.selectedServices || {};
    const granted = microsoftState.grantedServices || {};
    const connected = Boolean(microsoftState.connected);
    const authConfigured = Boolean(microsoftState.authConfigured);
    const hasSelection = Object.values(selected).some(Boolean);
    const statusKind = getMicrosoftStatusKind();
    const isPending = statusKind === 'AwaitingBrowser' || statusKind === 'Connecting';

    card.classList.toggle('connected', connected);

    setToggleState('onedrive-toggle', Boolean(selected.onedrive));
    setToggleState('outlook-toggle', Boolean(selected.outlook));
    setToggleState('teams-toggle', Boolean(selected.teams));
    setToggleState('onenote-toggle', Boolean(selected.onenote));
    setToggleState('excel-toggle', Boolean(selected.excel));
    setToggleState('word-toggle', Boolean(selected.word));
    setToggleState('powerpoint-toggle', Boolean(selected.powerpoint));

    updateServiceBadge('onedrive', Boolean(selected.onedrive), Boolean(granted.onedrive), connected, microsoftState.needsReconnect);
    updateServiceBadge('outlook', Boolean(selected.outlook), Boolean(granted.outlook), connected, microsoftState.needsReconnect);
    updateServiceBadge('teams', Boolean(selected.teams), Boolean(granted.teams), connected, microsoftState.needsReconnect);
    updateServiceBadge('onenote', Boolean(selected.onenote), Boolean(granted.onenote), connected, microsoftState.needsReconnect);
    updateServiceBadge('excel', Boolean(selected.excel), Boolean(granted.excel), connected, microsoftState.needsReconnect);
    updateServiceBadge('word', Boolean(selected.word), Boolean(granted.word), connected, microsoftState.needsReconnect);
    updateServiceBadge('powerpoint', Boolean(selected.powerpoint), Boolean(granted.powerpoint), connected, microsoftState.needsReconnect);

    connectBtn.disabled = !hasSelection;
    connectBtn.textContent = isPending
        ? 'Cancel Sign-In'
        : connected
        ? (microsoftState.needsReconnect ? 'Update Access' : 'Reconnect Microsoft')
        : 'Connect Microsoft';

    disconnectBtn.style.display = connected && !isPending ? 'inline-flex' : 'none';

    statusText.textContent = buildMicrosoftStatusText();
    const summary = buildMicrosoftStatusSummary();
    statePill.className = `google-state-pill ${summary.tone}`;
    statePill.textContent = summary.label;
    stateAccount.textContent = summary.account;
    stateDetail.textContent = summary.detail;
}

function buildMicrosoftStatusText() {
    if (!microsoftState.authConfigured) {
        return 'Microsoft login is not configured for this build yet.';
    }

    if (microsoftState.connected) {
        return `Connected as ${microsoftState.email || 'Microsoft account'}`;
    }

    const kind = getMicrosoftStatusKind();
    if (kind === 'AwaitingBrowser') {
        return 'Complete Microsoft sign-in in the system browser.';
    }
    if (kind === 'Connecting') {
        return 'Preparing secure OAuth flow.';
    }
    if (kind === 'Refreshing') {
        return 'Refreshing Microsoft access token.';
    }
    if (kind === 'Error') {
        return getMicrosoftStatusData()?.message || 'Microsoft connection failed.';
    }

    return 'Select apps and press Connect Microsoft.';
}

function buildMicrosoftStatusSummary() {
    const kind = getMicrosoftStatusKind();
    const data = getMicrosoftStatusData();
    const selected = microsoftState.selectedServices || {};
    const selectedList = [];
    if (selected.onedrive) selectedList.push('OneDrive');
    if (selected.outlook) selectedList.push('Outlook');
    if (selected.teams) selectedList.push('Teams');
    if (selected.onenote) selectedList.push('OneNote');
    if (selected.excel) selectedList.push('Excel');
    if (selected.word) selectedList.push('Word');
    if (selected.powerpoint) selectedList.push('PowerPoint');
    
    const selectedText = selectedList.length > 0 ? selectedList.join(', ') : 'nothing';

    if (!microsoftState.authConfigured) {
        return {
            tone: 'warning',
            label: 'Setup required',
            account: 'Microsoft OAuth client is missing',
            detail: 'This build still needs Microsoft OAuth credentials before users can connect an account.'
        };
    }

    if (kind === 'AwaitingBrowser') {
        return {
            tone: 'pending',
            label: 'Waiting for approval',
            account: 'Browser sign-in in progress',
            detail: 'Finish the Microsoft confirmation in the browser, or press Cancel Sign-In in the app.'
        };
    }

    if (kind === 'Connecting') {
        return {
            tone: 'pending',
            label: 'Starting sign-in',
            account: 'Preparing secure Microsoft login',
            detail: `Requested access: ${selectedText}.`
        };
    }

    if (kind === 'Refreshing') {
        return {
            tone: 'pending',
            label: 'Refreshing',
            account: microsoftState.email || 'Microsoft account',
            detail: 'Refreshing Microsoft access in the background.'
        };
    }

    if (kind === 'Connected') {
        return {
            tone: 'success',
            label: microsoftState.needsReconnect ? 'Needs update' : 'Connected',
            account: microsoftState.email || 'Microsoft account',
            detail: microsoftState.needsReconnect
                ? `Connection succeeded, but selected apps changed. Press Update Access to refresh permissions for ${selectedText}.`
                : `Connected successfully. The AI can now use ${selectedText}.`
        };
    }

    if (kind === 'Error') {
        const message = data?.message || 'Microsoft connection failed.';
        return {
            tone: 'error',
            label: 'Connection failed',
            account: microsoftState.email || 'No account connected',
            detail: message,
        };
    }

    return {
        tone: 'idle',
        label: 'Not connected',
        account: 'No Microsoft account connected',
        detail: `Choose which apps the AI can use (${selectedText}), then press Connect Microsoft.`
    };
}

function getMicrosoftStatusKind() {
    return microsoftState?.status?.status || 'Disconnected';
}

function getMicrosoftStatusData() {
    return microsoftState?.status?.data || null;
}

async function connectMicrosoftAccount() {
    const btn = document.getElementById('connect-microsoft-btn');
    if (!btn) return;

    const statusKind = getMicrosoftStatusKind();
    if (statusKind === 'AwaitingBrowser' || statusKind === 'Connecting') {
        try {
            const secureInvoke = getInvoke();
            await secureInvoke('cancel_microsoft_connect');
            await refreshAll();
            notify('Microsoft sign-in cancelled.');
        } catch (err) {
            console.error('[Connectors] Failed to cancel Microsoft sign-in:', err);
        }
        return;
    }

    if (!microsoftState.authConfigured) {
        microsoftState.status = {
            status: 'Error',
            data: { message: 'Microsoft client setup is missing in this build.' }
        };
        renderConnectorsUI();
        notify('Microsoft login is not configured. Add MICROSOFT_CLIENT_ID to src-tauri/.env and restart the app.');
        return;
    }

    const originalText = btn.textContent;
    try {
        microsoftState.status = { status: 'Connecting' };
        renderConnectorsUI();
        const secureInvoke = getInvoke();
        await secureInvoke('connect_microsoft_account');
        setTimeout(refreshAll, 300);
    } catch (err) {
        console.error('[Connectors] Microsoft connection failed:', err);
        btn.textContent = 'Retry Connect';
    } finally {
        if (btn.textContent === 'Connect Microsoft') {
            btn.textContent = originalText;
        }
    }
}

async function disconnectMicrosoftAccount() {
    try {
        const secureInvoke = getInvoke();
        await secureInvoke('disconnect_microsoft_account');
        await refreshAll();
    } catch (err) {
        console.error('[Connectors] Disconnect failed:', err);
    }
}

async function toggleMicrosoftService(service, enabled) {
    try {
        const secureInvoke = getInvoke();
        await secureInvoke('toggle_microsoft_service', { service, enabled });
        microsoftState.selectedServices[service] = enabled;
        renderConnectorsUI();
    } catch (err) {
        console.error(`[Connectors] Failed to toggle ${service}:`, err);
        refreshAll();
    }
}

function syncMicrosoftPolling() {
    const statusKind = getMicrosoftStatusKind();
    const shouldPoll = statusKind === 'AwaitingBrowser' || statusKind === 'Connecting' || statusKind === 'Refreshing';

    if (shouldPoll && !microsoftStatusPollTimer) {
        microsoftStatusPollTimer = setInterval(() => {
            refreshAll();
        }, 3000);
        return;
    }

    if (!shouldPoll && microsoftStatusPollTimer) {
        clearInterval(microsoftStatusPollTimer);
        microsoftStatusPollTimer = null;
    }
}

function syncTelegramPolling() {
    const statusObj = telegramState?.status || { status: 'Disconnected' };
    const statusType = statusObj.status;
    const shouldPoll = statusType === 'Connecting' || statusType === 'AwaitingCode' || statusType === 'AwaitingPassword';

    if (shouldPoll && !telegramStatusPollTimer) {
        telegramStatusPollTimer = setInterval(() => {
            refreshAll();
        }, 3000);
        return;
    }

    if (!shouldPoll && telegramStatusPollTimer) {
        clearInterval(telegramStatusPollTimer);
        telegramStatusPollTimer = null;
    }
}

function updateTelegramCard() {
    const card = document.getElementById('telegram-accordion-trigger');
    const statusText = document.getElementById('telegram-status-text');
    const statePill = document.getElementById('telegram-state-pill');
    const stateAccount = document.getElementById('telegram-state-account');
    const stateDetail = document.getElementById('telegram-state-detail');

    const phoneSection = document.getElementById('telegram-phone-input-group');
    const codeSection = document.getElementById('telegram-code-input-group');
    const passwordSection = document.getElementById('telegram-password-input-group');
    const authSection = document.getElementById('telegram-auth-section');
    const connectedSection = document.getElementById('telegram-connected-section');
    const passwordHintText = document.getElementById('telegram-password-hint-text');

    if (!card || !statusText || !statePill || !stateAccount || !stateDetail) return;

    const connected = Boolean(telegramState.connected);
    card.classList.toggle('connected', connected);

    // Default hidden
    if (phoneSection) phoneSection.style.display = 'none';
    if (codeSection) codeSection.style.display = 'none';
    if (passwordSection) passwordSection.style.display = 'none';
    if (authSection) authSection.style.display = 'none';
    if (connectedSection) connectedSection.style.display = 'none';

    const statusObj = telegramState.status || { status: 'Disconnected' };
    const statusType = statusObj.status;

    if (!telegramState.configured) {
        statusText.textContent = 'Telegram is not configured for this build yet.';
        statePill.className = 'google-state-pill warning';
        statePill.textContent = 'Config Required';
        stateAccount.textContent = 'Missing API credentials';
        stateDetail.textContent = 'MEGNIX_TELEGRAM_API_ID and MEGNIX_TELEGRAM_API_HASH must be set in src-tauri/.env before restarting.';
        return;
    }

    const headerReconnectBtn = document.getElementById('reconnect-telegram-header-btn');
    const headerDisconnectBtn = document.getElementById('disconnect-telegram-header-btn');

    if (connected) {
        const displayName = telegramState.username 
            ? `${telegramState.firstName} (@${telegramState.username})`
            : telegramState.firstName || 'Telegram User';
        statusText.textContent = `Connected as ${displayName}`;
        statePill.className = 'google-state-pill success';
        statePill.textContent = 'Connected';
        stateAccount.textContent = displayName;
        stateDetail.textContent = 'Megnix can read messages/files and send them on your behalf when authorized.';
        if (connectedSection) connectedSection.style.display = 'block';
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'inline-flex';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'inline-flex';
    } else {
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'none';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'none';
        if (authSection) authSection.style.display = 'block';
        statusText.textContent = 'Connect your Telegram account via MTProto.';

        if (statusType === 'Disconnected') {
            statePill.className = 'google-state-pill idle';
            statePill.textContent = 'Not connected';
            stateAccount.textContent = 'No account connected';
            stateDetail.textContent = 'Enter your phone number (including country code) to receive a Telegram verification code.';
            if (phoneSection) phoneSection.style.display = 'flex';
        } else if (statusType === 'Connecting') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Connecting';
            stateAccount.textContent = 'Establishing MTProto connection...';
            stateDetail.textContent = 'Connecting to Telegram servers. Please wait.';
        } else if (statusType === 'AwaitingCode') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Awaiting Code';
            stateAccount.textContent = `Code sent to ${statusObj.data?.phone || 'your device'}`;
            stateDetail.textContent = 'Enter the verification code Telegram sent to your app or via SMS.';
            if (codeSection) codeSection.style.display = 'flex';
        } else if (statusType === 'AwaitingPassword') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = '2FA Required';
            stateAccount.textContent = 'Two-factor auth enabled';
            const hint = statusObj.data?.hint;
            if (hint) {
                if (passwordHintText) {
                    passwordHintText.textContent = `Password hint: ${hint}`;
                    passwordHintText.style.display = 'block';
                }
            } else {
                if (passwordHintText) passwordHintText.style.display = 'none';
            }
            stateDetail.textContent = 'Enter your Telegram Two-Factor Authentication password to complete sign-in.';
            if (passwordSection) passwordSection.style.display = 'flex';
        } else if (statusType === 'Error') {
            statePill.className = 'google-state-pill error';
            statePill.textContent = 'Connection Error';
            stateAccount.textContent = 'Sign-in attempt failed';
            stateDetail.textContent = statusObj.data?.message || 'Failed to authenticate with Telegram. Please try again.';
            if (phoneSection) phoneSection.style.display = 'flex';
        }
    }
}

function updateDiscordCard() {
    const card = document.getElementById('discord-accordion-trigger');
    if (card) card.classList.toggle('connected', Boolean(discordState.connected));
    const badge = document.getElementById('discord-status-badge');
    const text = document.getElementById('discord-status-text');
    const authContainer = document.getElementById('discord-auth-container');
    const connectedSection = document.getElementById('discord-connected-section');
    const pill = document.getElementById('discord-state-pill');
    const account = document.getElementById('discord-state-account');
    const headerBtn = document.getElementById('disconnect-discord-header-btn');

    if (discordState.connected) {
        if (badge) {
            badge.textContent = 'Connected';
            badge.style.background = 'rgba(88, 101, 242, 0.2)';
            badge.style.color = '#5865F2';
        }
        if (pill) {
            pill.textContent = 'Connected';
            pill.className = 'google-state-pill active';
        }
        if (account) account.textContent = `@${discordState.botUsername || 'User'}`;
        if (text) text.textContent = `Connected as @${discordState.botUsername || 'User'}`;
        if (authContainer) authContainer.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'block';
        if (headerBtn) headerBtn.style.display = 'inline-block';
    } else {
        if (badge) {
            badge.textContent = 'Disconnected';
            badge.style.background = 'rgba(255,255,255,0.1)';
            badge.style.color = 'var(--text-muted)';
        }
        if (pill) {
            pill.textContent = 'Not connected';
            pill.className = 'google-state-pill idle';
        }
        if (account) account.textContent = 'No Discord account connected';
        if (text) text.textContent = 'Read/Send Discord channel messages, list guilds & servers';
        if (authContainer) authContainer.style.display = 'block';
        if (connectedSection) connectedSection.style.display = 'none';
        if (headerBtn) headerBtn.style.display = 'none';
    }
}

function updateSlackCard() {
    const card = document.getElementById('slack-accordion-trigger');
    if (card) card.classList.toggle('connected', Boolean(slackState.connected));
    const badge = document.getElementById('slack-status-badge');
    const text = document.getElementById('slack-status-text');
    const authContainer = document.getElementById('slack-auth-container');
    const connectedSection = document.getElementById('slack-connected-section');
    const pill = document.getElementById('slack-state-pill');
    const account = document.getElementById('slack-state-account');
    const headerBtn = document.getElementById('disconnect-slack-header-btn');

    if (slackState.connected) {
        if (badge) {
            badge.textContent = 'Connected';
            badge.style.background = 'rgba(224, 30, 90, 0.2)';
            badge.style.color = '#E01E5A';
        }
        if (pill) {
            pill.textContent = 'Connected';
            pill.className = 'google-state-pill active';
        }
        if (account) account.textContent = `@${slackState.botUsername || 'User'} (${slackState.teamName || 'Workspace'})`;
        if (text) text.textContent = `Connected as @${slackState.botUsername || 'User'} in ${slackState.teamName || 'Workspace'}`;
        if (authContainer) authContainer.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'block';
        if (headerBtn) headerBtn.style.display = 'inline-block';
    } else {
        if (badge) {
            badge.textContent = 'Disconnected';
            badge.style.background = 'rgba(255,255,255,0.1)';
            badge.style.color = 'var(--text-muted)';
        }
        if (pill) {
            pill.textContent = 'Not connected';
            pill.className = 'google-state-pill idle';
        }
        if (account) account.textContent = 'No Slack workspace connected';
        if (text) text.textContent = 'Post messages, thread replies, read channel history, upload files';
        if (authContainer) authContainer.style.display = 'block';
        if (connectedSection) connectedSection.style.display = 'none';
        if (headerBtn) headerBtn.style.display = 'none';
    }
}

function setupWhatsAppCountrySelector() {
    const btn = document.getElementById('whatsapp-country-btn');
    const dropdown = document.getElementById('whatsapp-country-dropdown');
    const search = document.getElementById('whatsapp-country-search');
    const list = document.getElementById('whatsapp-country-list');

    if (!btn || !dropdown || !search || !list) return;

    const renderList = (filter = '') => {
        list.innerHTML = '';
        const q = filter.toLowerCase();
        const matches = WA_COUNTRY_LIST.filter(c => c.name.toLowerCase().includes(q) || c.code.includes(q));
        matches.forEach(item => {
            const row = document.createElement('div');
            row.className = 'country-item';
            row.style.cssText = 'padding: 6px 10px; cursor: pointer; display: flex; justify-content: space-between; font-size: 12px; color: var(--text-primary); border-radius: 4px;';
            row.innerHTML = `<span>${item.flag} ${item.name}</span><span style="color: var(--text-muted);">${item.code}</span>`;
            row.onmouseenter = () => { row.style.background = 'rgba(37,211,102,0.15)'; };
            row.onmouseleave = () => { row.style.background = 'transparent'; };
            row.onclick = () => {
                selectedWhatsAppCountryCode = item.code;
                btn.textContent = `${item.flag} ${item.code}`;
                dropdown.style.display = 'none';
            };
            list.appendChild(row);
        });
    };

    btn.onclick = (e) => {
        e.stopPropagation();
        const isHidden = dropdown.style.display === 'none';
        dropdown.style.display = isHidden ? 'block' : 'none';
        if (isHidden) {
            renderList();
            search.value = '';
            setTimeout(() => search.focus(), 50);
        }
    };

    search.oninput = () => {
        renderList(search.value);
    };

    document.addEventListener('click', (e) => {
        if (!dropdown.contains(e.target) && e.target !== btn) {
            dropdown.style.display = 'none';
        }
    });
}

function syncWhatsAppPolling() {
    const statusObj = whatsappState?.status || { status: 'Disconnected' };
    const statusType = statusObj.status;
    const shouldPoll = statusType === 'Connecting' || statusType === 'GeneratingQR' || statusType === 'AwaitingScan' || statusType === 'AwaitingPairingCode' || Boolean(whatsappState?.pairingCode);

    if (shouldPoll && !whatsappStatusPollTimer) {
        whatsappStatusPollTimer = setInterval(() => {
            refreshAll();
        }, 2500);
        return;
    }

    if (!shouldPoll && whatsappStatusPollTimer) {
        clearInterval(whatsappStatusPollTimer);
        whatsappStatusPollTimer = null;
    }
}

function updateWhatsAppCard() {
    const card = document.querySelector('.whatsapp-card');
    const statusText = document.getElementById('whatsapp-status-text');
    const statePill = document.getElementById('whatsapp-state-pill');
    const stateAccount = document.getElementById('whatsapp-state-account');
    const stateDetail = document.getElementById('whatsapp-state-detail');
    const authSection = document.getElementById('whatsapp-auth-section');
    const connectedSection = document.getElementById('whatsapp-connected-section');
    const qrContainer = document.getElementById('whatsapp-qr-container');
    const qrPlaceholder = document.getElementById('whatsapp-qr-placeholder');
    const qrImg = document.getElementById('whatsapp-qr-img');
    const connectBtn = document.getElementById('whatsapp-connect-btn');
    const pairingBanner = document.getElementById('whatsapp-pairing-code-banner');
    const pairingDisplay = document.getElementById('whatsapp-pairing-code-display');

    if (!card || !statusText || !statePill || !stateAccount || !stateDetail) return;

    const connected = Boolean(whatsappState.connected);
    card.classList.toggle('connected', connected);

    const headerReconnectBtn = document.getElementById('reconnect-whatsapp-header-btn');
    const headerDisconnectBtn = document.getElementById('disconnect-whatsapp-header-btn');

    if (connected) {
        const displayName = whatsappState.name || 'WhatsApp Account';
        statusText.textContent = `Connected as ${displayName}`;
        statePill.className = 'google-state-pill success';
        statePill.textContent = 'Connected';
        stateAccount.textContent = whatsappState.phone ? `+${whatsappState.phone}` : displayName;
        stateDetail.textContent = 'Megnix can read conversations and send messages/media when authorized.';
        if (authSection) authSection.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'block';
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'inline-flex';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'inline-flex';
    } else {
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'none';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'none';
        if (authSection) authSection.style.display = 'block';

        const statusObj = whatsappState.status || { status: 'Disconnected' };
        const statusType = statusObj.status;
        const isQrTab = Boolean(qrContainer && qrContainer.style.display !== 'none');

        if (whatsappState.pairingCode && !connected && !isQrTab) {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Awaiting Code';
            stateAccount.textContent = whatsappState.phone ? `+${whatsappState.phone}` : 'Code Generated';
            stateDetail.textContent = 'Enter this pairing code in WhatsApp on your phone (Linked Devices > Link with phone number instead).';
            if (pairingDisplay) {
                pairingDisplay.textContent = whatsappState.pairingCode;
            }
            if (pairingBanner) {
                pairingBanner.style.display = 'block';
            }
            if (connectBtn) connectBtn.textContent = 'Get New Code';
        } else if (statusType === 'AwaitingScan' || (whatsappState.qr && isQrTab)) {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Awaiting Scan';
            stateAccount.textContent = 'QR Code Ready';
            stateDetail.textContent = 'Open WhatsApp on your phone > Settings > Linked Devices > Link a Device, and point your camera at the QR code.';
            const qrUrl = whatsappState.qr || (typeof statusObj.data === 'object' ? statusObj.data?.qr_data_url : null);
            if (qrUrl && qrImg) {
                qrImg.src = qrUrl;
                qrImg.style.display = 'block';
                if (qrPlaceholder) qrPlaceholder.style.display = 'none';
            }
            if (connectBtn) connectBtn.textContent = 'Refresh QR Code';
            if (pairingBanner) pairingBanner.style.display = 'none';
        } else if (statusType === 'GeneratingQR') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Generating QR';
            stateAccount.textContent = 'Contacting WhatsApp servers...';
            stateDetail.textContent = 'Initializing multi-device cryptographic handshake. Please wait.';
            if (qrPlaceholder) {
                qrPlaceholder.style.display = 'block';
                qrPlaceholder.textContent = 'Generating QR code...';
            }
            if (qrImg) qrImg.style.display = 'none';
            if (connectBtn) connectBtn.textContent = 'Generating...';
            if (pairingBanner) pairingBanner.style.display = 'none';
        } else if (statusType === 'Disconnected') {
            statusText.textContent = 'Connect WhatsApp by phone number or QR code.';
            statePill.className = 'google-state-pill idle';
            statePill.textContent = 'Not connected';
            stateAccount.textContent = 'No account connected';
            stateDetail.textContent = 'Enter your phone number to receive a pairing code, or switch to QR code to scan.';
            if (qrPlaceholder) {
                qrPlaceholder.style.display = 'block';
                qrPlaceholder.textContent = 'Click "Generate QR Code" to link your WhatsApp';
            }
            if (qrImg) qrImg.style.display = 'none';
            if (connectBtn) connectBtn.textContent = 'Generate QR Code';
            if (pairingBanner) pairingBanner.style.display = 'none';
        } else if (statusType === 'Connecting') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Connecting';
            stateAccount.textContent = 'Authorizing session...';
            stateDetail.textContent = 'Establishing secure WhatsApp multi-device connection...';
            if (qrPlaceholder) {
                qrPlaceholder.style.display = 'block';
                qrPlaceholder.textContent = 'Connecting with WhatsApp...';
            }
            if (qrImg) qrImg.style.display = 'none';
        } else if (statusType === 'Error') {
            statePill.className = 'google-state-pill error';
            statePill.textContent = 'Connection Error';
            stateAccount.textContent = 'Auth failed';
            stateDetail.textContent = statusObj.data?.message || 'Failed to connect. Please try again.';
            if (qrPlaceholder) {
                qrPlaceholder.style.display = 'block';
                qrPlaceholder.textContent = 'Error during initialization. Try again.';
            }
            if (qrImg) qrImg.style.display = 'none';
            if (connectBtn) connectBtn.textContent = 'Try Again';
        }
    }
}

function syncInstagramPolling() {
    const statusObj = instagramState?.status || { status: 'Disconnected' };
    const statusType = statusObj.status;
    const shouldPoll = statusType === 'Authenticating' || statusType === 'Awaiting2FA' || statusType === 'AwaitingCheckpoint';

    if (shouldPoll && !instagramStatusPollTimer) {
        instagramStatusPollTimer = setInterval(() => {
            refreshAll();
        }, 2500);
        return;
    }

    if (!shouldPoll && instagramStatusPollTimer) {
        clearInterval(instagramStatusPollTimer);
        instagramStatusPollTimer = null;
    }
}

function updateInstagramCard() {
    const card = document.querySelector('.instagram-card');
    const statusText = document.getElementById('instagram-status-text');
    const statePill = document.getElementById('instagram-state-pill');
    const stateAccount = document.getElementById('instagram-state-account');
    const stateDetail = document.getElementById('instagram-state-detail');
    const authSection = document.getElementById('instagram-auth-section');
    const connectedSection = document.getElementById('instagram-connected-section');
    const loginForm = document.getElementById('instagram-login-form');
    const cookieForm = document.getElementById('instagram-cookie-form');
    const authTabs = document.querySelector('.instagram-auth-tabs');
    const twoFactorForm = document.getElementById('instagram-2fa-form');
    const checkpointForm = document.getElementById('instagram-checkpoint-form');
    const twoFactorHint = document.getElementById('instagram-2fa-hint');

    if (!card || !statusText || !statePill || !stateAccount || !stateDetail) return;

    // Helper: hide all auth forms, then selectively show what's needed
    const hideAllForms = () => {
        if (loginForm) loginForm.style.display = 'none';
        if (cookieForm) cookieForm.style.display = 'none';
        if (authTabs) authTabs.style.display = 'none';
        if (twoFactorForm) twoFactorForm.style.display = 'none';
        if (checkpointForm) checkpointForm.style.display = 'none';
    };

    const connected = Boolean(instagramState.connected);
    card.classList.toggle('connected', connected);

    const headerReconnectBtn = document.getElementById('reconnect-instagram-header-btn');
    const headerDisconnectBtn = document.getElementById('disconnect-instagram-header-btn');

    if (connected) {
        const displayName = instagramState.fullName || instagramState.username || 'Instagram Account';
        statusText.textContent = `Connected as @${instagramState.username || displayName}`;
        statePill.className = 'google-state-pill success';
        statePill.textContent = 'Connected';
        stateAccount.textContent = instagramState.username ? `@${instagramState.username}` : displayName;
        stateDetail.textContent = 'Megnix can read DMs, send messages/media, and manage posts when authorized.';
        if (authSection) authSection.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'block';
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'inline-flex';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'inline-flex';
    } else {
        if (headerReconnectBtn) headerReconnectBtn.style.display = 'none';
        if (headerDisconnectBtn) headerDisconnectBtn.style.display = 'none';
        if (connectedSection) connectedSection.style.display = 'none';
        if (authSection) authSection.style.display = 'block';

        const statusObj = instagramState.status || { status: 'Disconnected' };
        const statusType = statusObj.status;

        if (statusType === 'Disconnected') {
            statusText.textContent = 'Connect your Instagram account to manage DMs and posts.';
            statePill.className = 'google-state-pill idle';
            statePill.textContent = 'Not connected';
            stateAccount.textContent = 'No account connected';
            stateDetail.textContent = 'Log in with your Instagram credentials or session cookie.';
            hideAllForms();
            if (authTabs) authTabs.style.display = 'flex';
            if (loginForm) loginForm.style.display = 'block';
        } else if (statusType === 'Authenticating') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Authenticating';
            stateAccount.textContent = 'Signing in to Instagram...';
            stateDetail.textContent = 'Establishing secure mobile session with Instagram servers...';
            hideAllForms();
        } else if (statusType === 'Awaiting2FA') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = '2FA Required';
            stateAccount.textContent = 'Verification Needed';
            stateDetail.textContent = 'Enter the two-factor security code from your Authenticator app or SMS.';
            hideAllForms();
            if (twoFactorForm) twoFactorForm.style.display = 'block';
            if (twoFactorHint && statusObj.data?.phone_mask) {
                twoFactorHint.textContent = `Security code sent to phone ending in ${statusObj.data.phone_mask}.`;
            }
        } else if (statusType === 'AwaitingCheckpoint') {
            statePill.className = 'google-state-pill pending';
            statePill.textContent = 'Verify Device';
            stateAccount.textContent = 'One-time verification';
            stateDetail.textContent = 'Instagram sent a security code to your registered email or phone. Enter it below to verify this device permanently.';
            hideAllForms();
            if (checkpointForm) checkpointForm.style.display = 'block';
        } else if (statusType === 'Error') {
            statePill.className = 'google-state-pill error';
            statePill.textContent = 'Login Error';
            stateAccount.textContent = 'Auth failed';
            stateDetail.textContent = statusObj.data?.message || 'Login failed. Please check your credentials and try again.';
            hideAllForms();
            if (authTabs) authTabs.style.display = 'flex';
            if (loginForm) loginForm.style.display = 'block';
        }
    }
}

function updateGenericConnectorsUI() {
    if (!Array.isArray(connectors)) return;
    connectors.forEach(c => {
        const prefix = (c.provider || '').toLowerCase();
        if (!prefix) return;
        const pill = document.getElementById(`${prefix}-state-pill`);
        const account = document.getElementById(`${prefix}-state-account`);
        const detail = document.getElementById(`${prefix}-state-detail`);
        const connectBtn = document.getElementById(`${prefix}-connect-btn`);
        const disconnectBtn = document.getElementById(`${prefix}-disconnect-btn`);

        const isConnected = c.state === 'Connected';
        if (pill) {
            pill.textContent = isConnected ? 'Connected' : (c.state || 'Not connected');
            pill.className = `google-state-pill ${isConnected ? 'success' : 'idle'}`;
        }
        if (account) {
            account.textContent = isConnected ? `Connected as ${c.account_name || 'Account'}` : 'No account connected';
        }
        if (detail && isConnected) {
            detail.textContent = `${c.display_name || prefix} connected and ready for AI actions.`;
        }
        if (connectBtn) {
            connectBtn.style.display = isConnected ? 'none' : 'inline-block';
        }
        if (disconnectBtn) {
            disconnectBtn.style.display = isConnected ? 'inline-block' : 'none';
        }
    });
}

document.addEventListener('DOMContentLoaded', initConnectors);

