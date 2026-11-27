export const dashboardHtml = `
<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>Megnix AI - Operational Deck</title>
    <link href="https://fonts.googleapis.com/css2?family=Outfit:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;700&display=swap" rel="stylesheet">
    <style>
        :root {
            /* Default Dark Mode Theme */
            --bg-color: #0b0c10;
            --panel-bg: #111318;
            --border-color: #21252d;
            --text-main: #f3f4f6;
            --text-muted: #9ca3af;
            --accent: #3b82f6;
            --accent-hover: #2563eb;
            --success: #10b981;
            --danger: #ef4444;
            --warning: #f59e0b;
            --violet: #818cf8;
            
            --btn-control-bg: #1f2937;
            --btn-control-border: #374151;
            --btn-control-hover-bg: #374151;
            --btn-control-hover-border: #4b5563;
            
            --table-hover: #15181e;
            --nav-bg: #111318;
            --nav-shadow: 0 4px 12px rgba(0, 0, 0, 0.2);
            --modal-bg: #111318;
            --modal-backdrop: rgba(0, 0, 0, 0.7);
            
            --gen-key-bg: #1a2230;
            --gen-key-border: #2b3a54;
            
            --slider-bg: #21252d;
            --slider-knob: #ffffff;
            
            --logo-stroke: #f3f4f6;
        }

        body.light-theme {
            /* Light Mode Theme overrides */
            --bg-color: #f8fafc;
            --panel-bg: #ffffff;
            --border-color: #e2e8f0;
            --text-main: #0f172a;
            --text-muted: #64748b;
            --accent: #2563eb;
            --accent-hover: #1d4ed8;
            --success: #059669;
            --danger: #dc2626;
            --warning: #d97706;
            --violet: #4f46e5;
            
            --btn-control-bg: #ffffff;
            --btn-control-border: #cbd5e1;
            --btn-control-hover-bg: #f8fafc;
            --btn-control-hover-border: #94a3b8;
            
            --table-hover: #f8fafc;
            --nav-bg: #ffffff;
            --nav-shadow: 0 1px 3px rgba(0, 0, 0, 0.05);
            --modal-bg: #ffffff;
            --modal-backdrop: rgba(15, 23, 42, 0.4);
            
            --gen-key-bg: #f8fafc;
            --gen-key-border: #cbd5e1;
            
            --slider-bg: #f1f5f9;
            --slider-knob: #94a3b8;
            
            --logo-stroke: #0f172a;
        }
        
        * { box-sizing: border-box; margin: 0; padding: 0; }
        
        body {
            font-family: 'Outfit', sans-serif;
            background: var(--bg-color);
            color: var(--text-main);
            line-height: 1.5;
            min-height: 100vh;
            padding-bottom: 60px;
            transition: background-color 0.2s, color 0.2s;
        }

        .navbar {
            background: var(--nav-bg);
            border-bottom: 1px solid var(--border-color);
            padding: 16px 40px;
            display: flex;
            justify-content: space-between;
            align-items: center;
            position: sticky;
            top: 0;
            z-index: 10;
            box-shadow: var(--nav-shadow);
            transition: background-color 0.2s, border-color 0.2s, box-shadow 0.2s;
        }

        .logo-group {
            display: flex;
            align-items: center;
            gap: 12px;
        }

        .navbar h1 {
            font-size: 1.2rem;
            font-weight: 600;
            color: var(--text-main);
            letter-spacing: -0.2px;
        }

        .container {
            max-width: 1300px;
            margin: 0 auto;
            padding: 32px;
        }

        /* HUD Grid */
        .hud-grid {
            display: grid;
            grid-template-columns: 1fr 1fr;
            gap: 24px;
            margin-bottom: 32px;
        }

        .glass-panel {
            background: var(--panel-bg);
            border: 1px solid var(--border-color);
            border-radius: 12px;
            padding: 24px;
            box-shadow: 0 4px 12px rgba(0, 0, 0, 0.05);
            transition: border-color 0.2s, background-color 0.2s, box-shadow 0.2s;
        }
        
        .glass-panel:hover {
            border-color: var(--btn-control-border);
        }

        .panel-header {
            display: flex;
            justify-content: space-between;
            align-items: center;
            margin-bottom: 20px;
            border-bottom: 1px solid var(--border-color);
            padding-bottom: 12px;
        }

        .panel-header h2 {
            font-size: 0.85rem;
            font-weight: 600;
            letter-spacing: 0.5px;
            text-transform: uppercase;
            color: var(--text-muted);
        }

        /* Toggle Switches */
        .control-row {
            display: flex;
            justify-content: space-between;
            align-items: center;
            padding: 14px 0;
            border-bottom: 1px solid var(--border-color);
        }
        .control-row:last-child {
            border-bottom: none;
        }
        .control-label {
            font-weight: 500;
            color: var(--text-main);
            font-size: 0.95rem;
        }

        /* Toggle Switch */
        .switch {
            position: relative;
            display: inline-block;
            width: 40px;
            height: 22px;
        }
        .switch input { opacity: 0; width: 0; height: 0; }
        .slider {
            position: absolute;
            cursor: pointer;
            top: 0; left: 0; right: 0; bottom: 0;
            background-color: var(--slider-bg);
            transition: .2s;
            border-radius: 22px;
            border: 1px solid var(--border-color);
        }
        .slider:before {
            position: absolute;
            content: "";
            height: 14px; width: 14px;
            left: 3px; bottom: 3px;
            background-color: var(--slider-knob);
            transition: .2s;
            border-radius: 50%;
        }
        input:checked + .slider {
            background-color: var(--success);
            border-color: var(--success);
        }
        input:checked + .slider:before {
            background-color: #ffffff;
            transform: translateX(18px);
        }

        /* Telemetry HUD */
        .telemetry-row {
            display: flex;
            justify-content: space-between;
            align-items: center;
            padding: 12px 0;
            border-bottom: 1px solid var(--border-color);
        }
        .telemetry-row:last-child {
            border-bottom: none;
        }
        .telemetry-label {
            color: var(--text-muted);
            font-size: 0.9rem;
        }
        .telemetry-val {
            font-size: 1.15rem;
            font-weight: 600;
            color: var(--text-main);
            font-family: 'JetBrains Mono', monospace;
        }

        /* Tables */
        table {
            width: 100%;
            border-collapse: collapse;
            font-size: 0.85rem;
            margin-top: 8px;
        }
        th {
            color: var(--text-muted);
            font-weight: 500;
            text-transform: uppercase;
            font-size: 0.75rem;
            letter-spacing: 0.5px;
            padding: 12px;
            border-bottom: 1px solid var(--border-color);
            text-align: left;
        }
        td {
            padding: 14px 12px;
            border-bottom: 1px solid var(--border-color);
            vertical-align: middle;
            transition: background-color 0.15s;
        }
        tr:hover td {
            background: var(--table-hover);
        }
        
        .badge {
            padding: 4px 8px;
            border-radius: 4px;
            font-size: 0.75rem;
            font-weight: 600;
            display: inline-flex;
            align-items: center;
            gap: 5px;
            border: 1px solid transparent;
        }
        .badge-active { background: rgba(16, 185, 129, 0.1); color: var(--success); border-color: rgba(16, 185, 129, 0.2); }
        .badge-quarantined { background: rgba(245, 158, 11, 0.1); color: var(--warning); border-color: rgba(245, 158, 11, 0.2); }
        .badge-banned { background: rgba(239, 68, 68, 0.1); color: var(--danger); border-color: rgba(239, 68, 68, 0.2); }
        .badge-soft { background: rgba(129, 140, 248, 0.1); color: var(--violet); border-color: rgba(129, 140, 248, 0.2); }

        .key-code {
            font-family: 'JetBrains Mono', monospace;
            font-weight: 500;
            color: var(--accent);
            letter-spacing: 0.2px;
        }

        /* Buttons & Actions */
        button {
            font-family: inherit;
            font-size: 0.8rem;
            font-weight: 500;
            padding: 6px 12px;
            border-radius: 6px;
            cursor: pointer;
            transition: background-color 0.15s, border-color 0.15s, color 0.15s;
            border: 1px solid transparent;
        }
        .btn-control {
            background: var(--btn-control-bg);
            color: var(--text-main);
            border-color: var(--btn-control-border);
        }
        .btn-control:hover {
            background: var(--btn-control-hover-bg);
            border-color: var(--btn-control-hover-border);
        }
        .btn-action {
            background: var(--accent);
            color: white;
        }
        .btn-action:hover {
            background: var(--accent-hover);
        }
        .btn-danger {
            background: rgba(239, 68, 68, 0.08);
            color: var(--danger);
            border-color: rgba(239, 68, 68, 0.2);
        }
        .btn-danger:hover {
            background: var(--danger);
            color: white;
            border-color: var(--danger);
        }
        .btn-submit {
            background: var(--success);
            color: white;
        }
        .btn-submit:hover {
            background: #059669;
        }

        /* Wizard Generator */
        .wizard-row {
            display: grid;
            grid-template-columns: 1.2fr 1fr auto;
            gap: 16px;
            align-items: flex-end;
            margin-top: 10px;
        }
        .wizard-field {
            display: flex;
            flex-direction: column;
            gap: 6px;
        }
        .wizard-field label {
            font-size: 0.75rem;
            font-weight: 500;
            color: var(--text-muted);
            text-transform: uppercase;
        }
        select, input, textarea {
            background: var(--panel-bg);
            border: 1px solid var(--border-color);
            color: var(--text-main);
            padding: 8px 12px;
            border-radius: 6px;
            font-family: inherit;
            font-size: 0.85rem;
            outline: none;
            transition: border-color 0.15s, box-shadow 0.15s;
        }
        select:focus, input:focus, textarea:focus {
            border-color: var(--accent);
            box-shadow: 0 0 0 2px rgba(37, 99, 235, 0.1);
        }

        /* Modal Dialogs */
        .modal-backdrop {
            display: none;
            position: fixed;
            top: 0; left: 0; width: 100%; height: 100%;
            background: var(--modal-backdrop);
            backdrop-filter: blur(4px);
            z-index: 100;
            justify-content: center;
            align-items: center;
            opacity: 0;
            transition: opacity 0.2s ease;
        }
        .modal-backdrop.show {
            opacity: 1;
        }
        .modal {
            background: var(--modal-bg);
            border: 1px solid var(--border-color);
            border-radius: 12px;
            padding: 28px;
            width: 440px;
            box-shadow: 0 20px 25px -5px rgba(0, 0, 0, 0.1), 0 10px 10px -5px rgba(0, 0, 0, 0.04);
            transform: scale(0.95);
            transition: transform 0.2s cubic-bezier(0.16, 1, 0.3, 1), background-color 0.2s;
        }
        .modal-backdrop.show .modal {
            transform: scale(1);
        }
        .modal h3 { font-size: 1.1rem; margin-bottom: 18px; color: var(--text-main); display: flex; align-items: center; gap: 8px; font-weight: 600; }
        .form-group { margin-bottom: 16px; }
        .form-group label { display: block; margin-bottom: 6px; font-size: 0.8rem; color: var(--text-muted); }
        .modal-actions { display: flex; justify-content: flex-end; gap: 12px; margin-top: 24px; }

        /* Generated Key Popup */
        .generated-key-container {
            background: var(--gen-key-bg);
            border: 1px dashed var(--border-color);
            border-radius: 8px;
            padding: 16px;
            display: flex;
            justify-content: space-between;
            align-items: center;
            margin-top: 10px;
            gap: 12px;
        }
        .generated-key-code {
            font-family: 'JetBrains Mono', monospace;
            font-weight: 700;
            font-size: 1.05rem;
            color: var(--text-main);
            letter-spacing: 0.5px;
            word-break: break-all;
        }

        /* Tooltip style */
        .tooltip {
            position: relative;
            display: inline-block;
        }
        .tooltip .tooltiptext {
            visibility: hidden;
            width: 80px;
            background-color: var(--text-main);
            color: var(--bg-color);
            text-align: center;
            border-radius: 4px;
            padding: 5px 0;
            position: absolute;
            z-index: 10;
            bottom: 125%;
            left: 50%;
            margin-left: -40px;
            opacity: 0;
            transition: opacity 0.2s;
            font-size: 0.75rem;
        }
        .tooltip:hover .tooltiptext {
            visibility: visible;
            opacity: 1;
        }
    </style>
</head>
<body>

    <div class="navbar">
        <div class="logo-group">
            <svg xmlns="http://www.w3.org/2000/svg" width="28" height="28" viewBox="0 0 1024 1024" fill="none" style="vertical-align: middle;">
                <defs>
                    <linearGradient id="waveGrad1_icon" x1="0%" y1="100%" x2="100%" y2="0%">
                        <stop offset="0%" stop-color="#E93CAC" />
                        <stop offset="50%" stop-color="#8F6BFF" />
                        <stop offset="100%" stop-color="#4E3CFF" />
                    </linearGradient>
                    <linearGradient id="waveGrad2_icon" x1="0%" y1="100%" x2="100%" y2="0%">
                        <stop offset="0%" stop-color="#4E3CFF" />
                        <stop offset="60%" stop-color="#3B82F6" />
                        <stop offset="100%" stop-color="#1E3A8A" />
                    </linearGradient>
                    <linearGradient id="waveGrad3_icon" x1="0%" y1="100%" x2="100%" y2="0%">
                        <stop offset="0%" stop-color="#1E3A8A" />
                        <stop offset="50%" stop-color="#3B82F6" />
                        <stop offset="100%" stop-color="#06B6D4" />
                    </linearGradient>
                </defs>
                <g transform="translate(120, -328) scale(4)">
                    <g transform="skewX(-15) translate(40, 10)">
                        <path d="M 50 300 L 50 120 A 15 15 0 0 1 80 120 L 80 300" stroke="url(#waveGrad1_icon)" stroke-width="38" stroke-linecap="round" stroke-linejoin="round" />
                        <path d="M 80 300 A 15 15 0 0 0 110 300 L 110 160 A 15 15 0 0 1 140 160 L 140 300" stroke="url(#waveGrad2_icon)" stroke-width="38" stroke-linecap="round" stroke-linejoin="round" />
                        <path d="M 140 300 A 15 15 0 0 0 170 300 L 170 200 A 15 15 0 0 1 200 200 L 200 240" stroke="url(#waveGrad3_icon)" stroke-width="38" stroke-linecap="round" stroke-linejoin="round" />
                    </g>
                </g>
            </svg>
            <h1>Megnix AI - Operational Deck</h1>
        </div>
        <div class="navbar-actions" style="display: flex; align-items: center; gap: 16px;">
            <div style="font-size: 0.8rem; font-weight: 500; color: var(--text-muted); border: 1px solid var(--border-color); padding: 4px 12px; border-radius: 20px; background: rgba(255,255,255,0.01)">
                🛡️ Secure Engine Active
            </div>
            <button id="themeToggleBtn" onclick="toggleTheme()" class="btn-control" style="display: flex; align-items: center; gap: 6px; padding: 6px 12px; font-weight: 600;">
                <span id="themeToggleIcon" style="display: flex; align-items: center; justify-content: center;"></span>
                <span id="themeToggleText">Light Mode</span>
            </button>
        </div>
    </div>

    <div class="container">
        
        <div class="hud-grid">
            <!-- System Controls -->
            <div class="glass-panel">
                <div class="panel-header">
                    <h2>Emergency Safety Gates</h2>
                    <span style="font-size: 0.7rem; color: var(--text-muted); font-weight: 500; letter-spacing: 1px">REALTIME</span>
                </div>
                
                <div class="control-row">
                    <div class="control-label">Pause Activations</div>
                    <label class="switch">
                        <input type="checkbox" id="gate-pause" onchange="toggleGate('pause_activations')">
                        <span class="slider"></span>
                    </label>
                </div>
                <div class="control-row">
                    <div class="control-label">Disable License Refreshes</div>
                    <label class="switch">
                        <input type="checkbox" id="gate-refresh" onchange="toggleGate('disable_refreshes')">
                        <span class="slider"></span>
                    </label>
                </div>
            </div>

            <!-- Stats -->
            <div class="glass-panel">
                <div class="panel-header">
                    <h2>System Telemetry HUD</h2>
                    <span style="font-size: 0.7rem; color: var(--text-muted); font-weight: 500; letter-spacing: 0.5px;">DISTRIBUTION DECK</span>
                </div>
                <div style="display: grid; grid-template-columns: 1fr 1fr; gap: 32px">
                    <!-- License ledger categories -->
                    <div>
                        <h3 style="font-size: 0.8rem; color: var(--violet); margin-bottom: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.5px;">License Ledger</h3>
                        <div class="telemetry-row">
                            <div class="telemetry-label">Active / Valid Keys</div>
                            <div class="telemetry-val" id="stat-lic-active" style="color: var(--success);">-</div>
                        </div>
                        <div class="telemetry-row">
                            <div class="telemetry-label">Suspended Keys</div>
                            <div class="telemetry-val" id="stat-lic-suspended" style="color: var(--warning);">-</div>
                        </div>
                        <div class="telemetry-row">
                            <div class="telemetry-label">Total Provisioned</div>
                            <div class="telemetry-val" id="stat-lic-total" style="color: var(--accent);">-</div>
                        </div>
                    </div>
                    
                    <!-- Device categories -->
                    <div>
                        <h3 style="font-size: 0.8rem; color: var(--accent); margin-bottom: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.5px;">Device Fleet</h3>
                        <div class="telemetry-row">
                            <div class="telemetry-label">Online (Active & Running)</div>
                            <div class="telemetry-val" id="stat-dev-online" style="color: var(--success);">-</div>
                        </div>
                        <div class="telemetry-row">
                            <div class="telemetry-label">Offline (Inactive Active)</div>
                            <div class="telemetry-val" id="stat-dev-offline" style="color: var(--text-muted);">-</div>
                        </div>
                        <div class="telemetry-row" style="padding: 6px 0;">
                            <div class="telemetry-label" style="font-size: 0.82rem;">↳ Soft Banned (In Cooldown)</div>
                            <div class="telemetry-val" id="stat-dev-soft" style="color: var(--violet);">-</div>
                        </div>
                        <div class="telemetry-row" style="padding: 6px 0;">
                            <div class="telemetry-label" style="font-size: 0.82rem;">↳ Hard Banned (Locked)</div>
                            <div class="telemetry-val" id="stat-dev-hard" style="color: var(--danger);">-</div>
                        </div>
                        <div class="telemetry-row" style="padding: 6px 0;">
                            <div class="telemetry-label" style="font-size: 0.82rem;">↳ Quarantined (Monitored)</div>
                            <div class="telemetry-val" id="stat-dev-quarantine" style="color: var(--warning);">-</div>
                        </div>
                    </div>
                </div>
            </div>
        </div>

        <!-- License Wizard Panel -->
        <div class="glass-panel" style="margin-bottom: 32px;">
            <div class="panel-header">
                <h2>Custom License Provisioning Wizard</h2>
            </div>
            <div class="wizard-row">
                <div class="wizard-field">
                    <label for="wiz-tier">Provisioning Tier</label>
                    <select id="wiz-tier">
                        <option value="LIFETIME"> Megnix Lifetime PRO (Recommended)</option>
                        <option value="PRO_YEARLY"> Megnix Annual Business PRO</option>
                        <option value="PRO_MONTHLY"> Megnix Monthly Core Basic</option>
                    </select>
                </div>
                <div class="wizard-field">
                    <label for="wiz-devices">Capacity Limit</label>
                    <select id="wiz-devices">
                        <option value="1">1 Machine (Standard Solo)</option>
                        <option value="3">3 Machines (Trio Suite)</option>
                        <option value="5">5 Machines (Team Deck)</option>
                        <option value="100">100 Machines (Enterprise Scale)</option>
                    </select>
                </div>
                <button class="btn-action" style="padding: 10px 20px;" onclick="wizardGenerateKey()">Provision License Key</button>
            </div>
        </div>

        <!-- Devices Table -->
        <div class="glass-panel" style="margin-bottom: 32px;">
            <div class="panel-header">
                <h2>Operational Device Fleet</h2>
            </div>
            <div style="overflow-x: auto">
                <table>
                    <thead>
                        <tr>
                            <th>Nickname / Unique ID</th>
                            <th>Active License</th>
                            <th>Version</th>
                            <th>Engine Score</th>
                            <th>Restriction status</th>
                            <th style="text-align: right">Actions</th>
                        </tr>
                    </thead>
                    <tbody id="devices-tbody">
                        <tr><td colspan="6" style="text-align: center; color: var(--text-muted)">Querying secure database...</td></tr>
                    </tbody>
                </table>
            </div>
        </div>

        <!-- Licenses Table -->
        <div class="glass-panel">
            <div class="panel-header">
                <h2>Cryptographic License Ledger</h2>
            </div>
            <div style="overflow-x: auto">
                <table>
                    <thead>
                        <tr>
                            <th>Secure Key</th>
                            <th>Type Tier</th>
                            <th>Slot Capacity</th>
                            <th>Date Generated</th>
                            <th>Ledger status</th>
                             <th style="text-align: right">Control Actions</th>
                        </tr>
                    </thead>
                    <tbody id="licenses-tbody">
                        <tr><td colspan="6" style="text-align: center; color: var(--text-muted)">Querying secure ledger...</td></tr>
                    </tbody>
                </table>
            </div>
        </div>
        <!-- Deleted Licenses Log -->
        <div class="glass-panel" style="margin-top: 32px;">
            <div class="panel-header">
                <h2>Deleted Licenses Ledger</h2>
                <div style="display: flex; gap: 12px; align-items: center;">
                    <input type="text" id="deleted-search" placeholder="Search by key, tier, reason, date, device name..." style="padding: 6px 12px; font-size: 0.8rem; width: 320px; background: rgba(255, 255, 255, 0.05); border: 1px solid var(--border-color); color: var(--text-color); border-radius: 4px;" oninput="filterDeletedTable()" />
                    <button class="btn-control" onclick="fetchDeletedLicenses()">Refresh List</button>
                </div>
            </div>
            <div style="overflow-x: auto">
                <table>
                    <thead>
                        <tr>
                            <th>License Key</th>
                            <th>Type Tier</th>
                            <th>Created Date</th>
                            <th>Deleted Date</th>
                            <th>Reason</th>
                            <th>Bound Devices (At Deletion)</th>
                        </tr>
                    </thead>
                    <tbody id="deleted-licenses-tbody">
                        <tr><td colspan="6" style="text-align: center; color: var(--text-muted)">Click refresh or wait to load deleted licenses.</td></tr>
                    </tbody>
                </table>
            </div>
        </div>

    </div>

    <!-- Generated Key Popup Modal -->
    <div id="keyModal" class="modal-backdrop">
        <div class="modal">
            <h3>🔑 License Key Provisioned</h3>
            <div style="font-size: 0.85rem; color: var(--text-muted); margin-bottom: 12px;">
                The license has been successfully registered in the secure ledger:
            </div>
            <div class="generated-key-container">
                <div class="generated-key-code" id="gen-key-output">MEGNIX-KEY-PLACEHOLDER</div>
                <button class="btn-action tooltip" onclick="copyGenKey()">
                    Copy
                    <span class="tooltiptext" id="copy-tooltip">Copy to clip</span>
                </button>
            </div>
            <div class="modal-actions">
                <button class="btn-control" onclick="closeKeyModal()">Done</button>
            </div>
        </div>
    </div>

    <!-- Device Modification Action Modal -->
    <div id="actionModal" class="modal-backdrop">
        <div class="modal">
            <h3 id="modalTitle">Modify Hardware Binding</h3>
            <div class="form-group">
                <label>Operational Enforcement Action</label>
                <select id="modalActionType" onchange="toggleDurationInput()">
                    <option value="active">Restore Status (Active & Verified)</option>
                    <option value="quarantined">Move to Quarantine (Low Trust Monitoring)</option>
                    <option value="soft_ban">Apply Soft Ban (Temporary Lock Cooldown)</option>
                    <option value="hard_ban">Apply Hard Ban (Revoke License Association)</option>
                </select>
            </div>
            <div class="form-group" id="modalDurationGroup" style="display: none;">
                <label>Lock Cooldown Duration (Hours)</label>
                <input type="number" id="modalBanDuration" value="24" min="1" max="720">
            </div>
            <div class="form-group">
                <label>Safety Reason Code</label>
                <select id="modalReasonCode">
                    <option value="support_override">Administrative Override</option>
                    <option value="suspicious_activity">Abuse & High-frequency spamming</option>
                    <option value="piracy_detected">Integrity tampering & VM cloning</option>
                    <option value="false_positive">False positive recovery</option>
                </select>
            </div>
            <div class="form-group">
                <label>Administrative Audit Note</label>
                <textarea id="modalNote" rows="3" placeholder="Explain the rationale for audit log..."></textarea>
            </div>
            <div class="modal-actions">
                <button class="btn-control" onclick="closeModal()">Cancel</button>
                <button class="btn-danger" id="execute-btn" onclick="submitAction()">Execute Command</button>
            </div>
        </div>
    </div>

    <script>
        const adminKey = new URLSearchParams(window.location.search).get('key') || '';
        let currentTargetId = null;
        let countdownIntervals = [];

        // Theme Toggle Functionality
        function toggleTheme() {
            const body = document.body;
            body.classList.toggle('light-theme');
            const isLight = body.classList.contains('light-theme');
            localStorage.setItem('megnix-theme', isLight ? 'light' : 'dark');
            updateThemeButton(isLight);
        }

        function updateThemeButton(isLight) {
            const btn = document.getElementById('themeToggleBtn');
            const icon = document.getElementById('themeToggleIcon');
            const text = document.getElementById('themeToggleText');
            if (isLight) {
                // Moon icon + Dark Mode label
                icon.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"></path></svg>';
                text.innerText = "Dark Mode";
                btn.style.borderColor = "var(--border-color)";
            } else {
                // Sun icon + Light Mode label
                icon.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="5"></circle><line x1="12" y1="1" x2="12" y2="3"></line><line x1="12" y1="21" x2="12" y2="23"></line><line x1="4.22" y1="4.22" x2="5.64" y2="5.64"></line><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"></line><line x1="1" y1="12" x2="3" y2="12"></line><line x1="21" y1="12" x2="23" y2="12"></line><line x1="4.22" y1="19.78" x2="5.64" y2="18.36"></line><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"></line></svg>';
                text.innerText = "Light Mode";
                btn.style.borderColor = "var(--border-color)";
            }
        }

        // Initialize Theme on startup
        (function initTheme() {
            const savedTheme = localStorage.getItem('megnix-theme') || 'dark';
            const isLight = savedTheme === 'light';
            if (isLight) {
                document.body.classList.add('light-theme');
            }
            updateThemeButton(isLight);
        })();

        // Hides / Displays duration selection dynamically
        function toggleDurationInput() {
            const action = document.getElementById('modalActionType').value;
            const durationGroup = document.getElementById('modalDurationGroup');
            durationGroup.style.display = action === 'soft_ban' ? 'block' : 'none';
        }

        // Toggles active state of security gates
        async function toggleGate(gateKey) {
            const check = gateKey === 'pause_activations' ? document.getElementById('gate-pause') : document.getElementById('gate-refresh');
            const res = await fetch('/admin/api/settings/toggle?key=' + adminKey, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ key: gateKey })
            });
            if (!res.ok) {
                alert("Action unauthorized or blocked.");
                fetchGates(); // revert
            }
        }

        // Fetch gate switches on startup
        async function fetchGates() {
            const res = await fetch('/admin/api/settings?key=' + adminKey);
            if (res.ok) {
                const data = await res.json();
                data.settings.forEach(s => {
                    if (s.key === 'pause_activations') {
                        document.getElementById('gate-pause').checked = s.value === 'true';
                    }
                    if (s.key === 'disable_refreshes') {
                        document.getElementById('gate-refresh').checked = s.value === 'true';
                    }
                });
            }
        }

        // Refreshes entire cockpit HUD
        async function fetchDashboard() {
            // Clear existing intervals to prevent countdown drift/multiplication
            countdownIntervals.forEach(clearInterval);
            countdownIntervals = [];

            const res = await fetch('/admin/api/devices?key=' + adminKey);
            if (!res.ok) return alert('Failed to connect to Secure API. Ensure wrangler is active.');
            const data = await res.json();
            
            const now = Math.floor(Date.now() / 1000);
            
            // Calculate Device statuses
            const onlineDevices = data.devices.filter(d => d.status === 'active' && (now - d.last_refresh) < 600); // Online if active & refreshed within 10 minutes
            const offlineDevices = data.devices.filter(d => d.status === 'active' && (now - d.last_refresh) >= 600);
            const softBannedDevices = data.devices.filter(d => d.status === 'soft_ban');
            const hardBannedDevices = data.devices.filter(d => d.status === 'hard_ban');
            const quarantinedDevices = data.devices.filter(d => d.status === 'quarantined');
            
            document.getElementById('stat-dev-online').innerText = onlineDevices.length;
            document.getElementById('stat-dev-offline').innerText = offlineDevices.length;
            document.getElementById('stat-dev-soft').innerText = softBannedDevices.length;
            document.getElementById('stat-dev-hard').innerText = hardBannedDevices.length;
            document.getElementById('stat-dev-quarantine').innerText = quarantinedDevices.length;
            
            const tbody = document.getElementById('devices-tbody');
            tbody.innerHTML = '';
            
            if (data.devices.length === 0) {
                tbody.innerHTML = '<tr><td colspan="6" style="text-align: center; color: var(--text-muted)">No active hardware registered in the fleet.</td></tr>';
            }

            data.devices.forEach(d => {
                const tr = document.createElement('tr');
                let badgeClass = 'badge-active';
                let statusText = d.status;

                if (d.status === 'quarantined') badgeClass = 'badge-quarantined';
                if (d.status === 'hard_ban') {
                    badgeClass = 'badge-banned';
                    statusText = 'Banned';
                }
                if (d.status === 'soft_ban') {
                    badgeClass = 'badge-soft';
                    statusText = 'Soft Ban';
                }

                // Unique cell id for rendering the live softban countdown
                const statusCellId = 'status-cell-' + d.id.replace(/[^a-zA-Z0-9]/g, '');

                tr.innerHTML = \`
                    <td>
                        <div style="font-weight: 600; color: var(--text-main); font-size:0.95rem;">\${d.nickname}</div>
                        <div style="font-size: 0.72rem; color: var(--text-muted); font-family: monospace; word-break: break-all;">\${d.id}</div>
                    </td>
                    <td><span class="key-code">\${d.license_id.substring(0,14)}...</span></td>
                    <td>\${d.app_version}</td>
                    <td>\${d.trust_score}/100</td>
                    <td>
                        <span class="badge \${badgeClass}" id="\${statusCellId}">\${statusText}</span>
                    </td>
                    <td style="text-align: right; white-space: nowrap;">
                        <button class="btn-control" style="margin-right: 8px;" onclick="openModal('\${d.id}')">Modify</button>
                        <button class="btn-danger" onclick="deleteDevice('\${d.id}')">Delete</button>
                    </td>\`;
                tbody.appendChild(tr);

                // Wire up real-time javascript countdown inside status cell if soft ban is active
                if (d.status === 'soft_ban' && d.soft_ban_expires_at) {
                    const expires = d.soft_ban_expires_at;
                    const statusCell = document.getElementById(statusCellId);
                    
                    if (expires > now) {
                        const interval = setInterval(() => {
                            const current = Math.floor(Date.now() / 1000);
                            const secondsLeft = expires - current;
                            if (secondsLeft <= 0) {
                                statusCell.innerHTML = 'Soft Ban (Expired)';
                                statusCell.className = 'badge badge-active';
                                clearInterval(interval);
                            } else {
                                const h = Math.floor(secondsLeft / 3600);
                                const m = Math.floor((secondsLeft % 3600) / 60);
                                const s = secondsLeft % 60;
                                statusCell.innerHTML = 'Soft Ban (' + h + 'h ' + m + 'm ' + s + 's)';
                            }
                        }, 1000);
                        countdownIntervals.push(interval);
                    } else {
                        statusCell.innerHTML = 'Soft Ban (Expired)';
                        statusCell.className = 'badge badge-active';
                    }
                }
            });

            // Fetch Licenses Table
            const resLic = await fetch('/admin/api/licenses?key=' + adminKey);
            if (resLic.ok) {
                const dataLic = await resLic.json();
                
                // Calculate License statuses
                const activeLicenses = dataLic.licenses.filter(l => l.status === 'active');
                const suspendedLicenses = dataLic.licenses.filter(l => l.status === 'suspended');
                
                document.getElementById('stat-lic-active').innerText = activeLicenses.length;
                document.getElementById('stat-lic-suspended').innerText = suspendedLicenses.length;
                document.getElementById('stat-lic-total').innerText = dataLic.licenses.length;
                
                const licBody = document.getElementById('licenses-tbody');
                licBody.innerHTML = '';
                
                if (dataLic.licenses.length === 0) {
                    licBody.innerHTML = '<tr><td colspan="6" style="text-align: center; color: var(--text-muted)">No license records generated yet.</td></tr>';
                }

                dataLic.licenses.forEach(l => {
                    const tr = document.createElement('tr');
                    const dateStr = new Date(l.created_at * 1000).toLocaleString();
                    
                    let badgeClass = 'badge-active';
                    if (l.status === 'suspended') badgeClass = 'badge-quarantined';
                    if (l.status === 'revoked') badgeClass = 'badge-banned';

                    // Unique tooltip ID for copy button
                    const keyTooltipId = 'tooltip-' + l.id.replace(/[^a-zA-Z0-9]/g, '');

                    tr.innerHTML = \`
                        <td>
                            <strong class="key-code" style="font-size:0.95rem;">\${l.id}</strong>
                            <button class="btn-control tooltip" style="padding: 2px 8px; font-size: 0.7rem; margin-left: 8px;" onclick="copyRowKey('\${l.id}', '\${keyTooltipId}')">
                                Copy
                                <span class="tooltiptext" id="\${keyTooltipId}">Copy key</span>
                            </button>
                        </td>
                        <td>\${l.tier}</td>
                        <td>\${l.max_devices} Slot(s)</td>
                        <td>\${dateStr}</td>
                        <td><span class="badge \${badgeClass}">\${l.status}</span></td>
                        <td style="text-align: right; white-space: nowrap;">
                            <button class="btn-danger" onclick="deleteLicenseKey('\${l.id}')">Delete</button>
                        </td>\`;
                    licBody.appendChild(tr);
                });
            }
        }

        // Deletes a device from fleet completely
        async function deleteDevice(id) {
            if (confirm("Are you sure you want to permanently delete this device binding? The user will have to activate their key again.")) {
                const res = await fetch('/admin/api/device/' + id + '/delete?key=' + adminKey, { method: 'POST' });
                if (res.ok) {
                    fetchDashboard();
                } else {
                    alert("Delete failed.");
                }
            }
        }

        // Copies a key from the ledger table row
        function copyRowKey(keyText, tooltipId) {
            navigator.clipboard.writeText(keyText);
            const tooltip = document.getElementById(tooltipId);
            if (tooltip) {
                tooltip.innerText = "Copied!";
                setTimeout(() => {
                    tooltip.innerText = "Copy key";
                }, 2000);
            }
        }

        // Deletes a license key permanently
        async function deleteLicenseKey(id) {
            const confirmKey = prompt("To confirm deletion, please re-type/enter the exact license key to verify:");
            if (confirmKey !== id) {
                alert("Verification failed: The entered key does not match the license key you wish to delete.");
                return;
            }
            const reason = prompt("Please enter the reason for deleting this license key (minimum 3 characters):");
            if (!reason || reason.trim().length < 3) {
                alert("Deletion aborted: A valid reason is required.");
                return;
            }
            const confirmYes = prompt("Type 'yes' to confirm permanent deletion of this license key:");
            if (confirmYes !== "yes") {
                alert("Deletion aborted: Confirmation check failed.");
                return;
            }

            const res = await fetch('/admin/api/license/' + id + '/delete?key=' + adminKey, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ reason: reason })
            });
            if (res.ok) {
                fetchDashboard();
            } else {
                alert("Failed to delete license key.");
            }
        }

        // Premium Wizard Key generator
        async function wizardGenerateKey() {
            const tier = document.getElementById('wiz-tier').value;
            const maxDevices = document.getElementById('wiz-devices').value;

            const res = await fetch('/admin/generate?key=' + adminKey, { 
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ tier: tier, max_devices: parseInt(maxDevices) })
            });
            if (res.ok) {
                const data = await res.json();
                document.getElementById('gen-key-output').innerText = data.license_key;
                openKeyModal();
                fetchDashboard();
            } else {
                alert("Provisioning failed. Check server auth.");
            }
        }

        // Copier functions
        function copyGenKey() {
            const keyText = document.getElementById('gen-key-output').innerText;
            navigator.clipboard.writeText(keyText);
            
            const tooltip = document.getElementById('copy-tooltip');
            tooltip.innerText = "Copied!";
            setTimeout(() => {
                tooltip.innerText = "Copy to clip";
            }, 2000);
        }

        // Key modal triggers
        function openKeyModal() {
            const backdrop = document.getElementById('keyModal');
            backdrop.style.display = 'flex';
            setTimeout(() => backdrop.classList.add('show'), 10);
        }
        function closeKeyModal() {
            const backdrop = document.getElementById('keyModal');
            backdrop.classList.remove('show');
            setTimeout(() => backdrop.style.display = 'none', 300);
        }

        // Standard device modal triggers
        function openModal(id) {
            currentTargetId = id;
            const backdrop = document.getElementById('actionModal');
            backdrop.style.display = 'flex';
            setTimeout(() => backdrop.classList.add('show'), 10);
        }
        function closeModal() {
            const backdrop = document.getElementById('actionModal');
            backdrop.classList.remove('show');
            setTimeout(() => backdrop.style.display = 'none', 300);
        }

        // Submits dynamic lock settings for device
        async function submitAction() {
            const status = document.getElementById('modalActionType').value;
            const duration = document.getElementById('modalBanDuration').value;
            const reason = document.getElementById('modalReasonCode').value;
            const note = document.getElementById('modalNote').value;

            const res = await fetch('/admin/api/device/' + currentTargetId + '/status?key=' + adminKey, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ status, ban_duration_hours: parseInt(duration), reason_code: reason, admin_note: note })
            });

            if (res.ok) {
                closeModal();
                fetchDashboard();
            } else {
                alert("Failed to submit command.");
            }
        }

        let deletedLicensesData = [];

        async function fetchDeletedLicenses() {
            const tbody = document.getElementById('deleted-licenses-tbody');
            tbody.innerHTML = '<tr><td colspan="6" style="text-align: center; color: var(--text-muted)">Loading deleted licenses ledger...</td></tr>';
            
            const res = await fetch('/admin/api/licenses/deleted?key=' + adminKey);
            if (res.ok) {
                const data = await res.json();
                deletedLicensesData = data.deleted_licenses || [];
                renderDeletedTable(deletedLicensesData);
            } else {
                tbody.innerHTML = '<tr><td colspan="6" style="text-align: center; color: var(--danger)">Failed to load deleted licenses.</td></tr>';
            }
        }

        function renderDeletedTable(list) {
            const tbody = document.getElementById('deleted-licenses-tbody');
            tbody.innerHTML = '';
            
            if (list.length === 0) {
                tbody.innerHTML = '<tr><td colspan="6" style="text-align: center; color: var(--text-muted)">No deleted license records found matching criteria.</td></tr>';
                return;
            }

            list.forEach(l => {
                const tr = document.createElement('tr');
                const createdStr = l.created_at ? new Date(l.created_at * 1000).toLocaleString() : 'N/A';
                const deletedStr = new Date(l.deleted_at * 1000).toLocaleString();
                
                let devicesHtml = '<span style="color: var(--text-muted)">None</span>';
                if (l.devices && l.devices.length > 0) {
                    devicesHtml = l.devices.map(d => {
                        const name = d.nickname || 'Unknown';
                        const shortId = d.id ? d.id.substring(0, 8) + '...' : 'Unknown';
                        return '<div style="margin-bottom: 4px;"><strong>' + name + '</strong> <span style="font-size:0.75rem; color: var(--text-muted); font-family:monospace;">(' + shortId + ')</span></div>';
                    }).join('');
                }

                tr.innerHTML = \`
                    <td><strong class="key-code" style="font-size:0.95rem;">\${l.license_id}</strong></td>
                    <td>\${l.tier}</td>
                    <td>\${createdStr}</td>
                    <td>\${deletedStr}</td>
                    <td style="max-width: 250px; word-break: break-all;">\${l.reason}</td>
                    <td>\${devicesHtml}</td>
                \`;
                tbody.appendChild(tr);
            });
        }

        function filterDeletedTable() {
            const query = document.getElementById('deleted-search').value.toLowerCase().trim();
            if (!query) {
                renderDeletedTable(deletedLicensesData);
                return;
            }

            const filtered = deletedLicensesData.filter(l => {
                const keyMatch = l.license_id.toLowerCase().includes(query);
                const tierMatch = l.tier.toLowerCase().includes(query);
                const reasonMatch = l.reason.toLowerCase().includes(query);
                
                // Date matching — format dates to readable strings and search inside them
                const createdStr = l.created_at ? new Date(l.created_at * 1000).toLocaleString().toLowerCase() : '';
                const deletedStr = l.deleted_at ? new Date(l.deleted_at * 1000).toLocaleString().toLowerCase() : '';
                const createdDateMatch = createdStr.includes(query);
                const deletedDateMatch = deletedStr.includes(query);

                // Device name and ID matching
                const deviceMatch = l.devices && l.devices.some(d => {
                    return (d.nickname && d.nickname.toLowerCase().includes(query)) ||
                           (d.id && d.id.toLowerCase().includes(query)) ||
                           (d.app_version && d.app_version.toLowerCase().includes(query));
                });

                return keyMatch || tierMatch || reasonMatch || createdDateMatch || deletedDateMatch || deviceMatch;
            });

            renderDeletedTable(filtered);
        }

        // Load page
        fetchGates();
        fetchDashboard();
        fetchDeletedLicenses();
    </script>
</body>
</html>
`;
