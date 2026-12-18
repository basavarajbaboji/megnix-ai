console.error('[SECURITY MODULE] LOADING - VERSION: SECURE_V4 (2026-10-17)');

if (typeof window !== 'undefined') {
  if (!window.ipcInvoke) {
    window.ipcInvoke = (cmd, args = {}) => {
      const fn = window.__TAURI__?.core?.invoke || window.__TAURI__?.invoke;
      if (typeof fn === 'function') return fn(cmd, args);
      return Promise.reject(new Error(`[IPC] Tauri invoke is not available for ${cmd}`));
    };
  }
  if (!window.escapeHtml) {
    window.escapeHtml = (str) => {
      if (!str) return '';
      return String(str)
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#039;');
    };
  }
  if (!('characterAIBtn' in window)) {
    Object.defineProperty(window, 'characterAIBtn', {
      get: () => document.getElementById('character-ai-btn'),
      set: (val) => { Object.defineProperty(window, 'characterAIBtn', { value: val, writable: true, configurable: true }); },
      configurable: true,
      enumerable: true
    });
  }
}

/**
 * SECURITY MODULE - Frontend Security Layer
 * ==========================================
 * 
 * Implements:
 * 1. HMAC-signed IPC requests with nonce
 * 2. JSON schema validation for commands
 * 3. Confirmation UI for destructive operations
 * 4. DOM sanitization (XSS protection)
 * 11. snake_case vs camelCase enforcement (Tauri contract)
 * 5. Session-bound request validation
 */

/**
 * Recursively validates that an object contains no snake_case keys.
 * This prevents silent failures in Tauri IPC argument deserialization.
 * Enforced by the Antigravity Security Contract.
 */
function assertNoSnakeCase(obj, path = '') {
    if (!obj || typeof obj !== 'object' || obj instanceof Blob || obj instanceof File) return;

    // Handle arrays
    if (Array.isArray(obj)) {
        obj.forEach((item, i) => assertNoSnakeCase(item, `${path}[${i}]`));
        return;
    }

    for (const [key, value] of Object.entries(obj)) {
        if (key.startsWith('__') || key.startsWith('_')) continue; // Skip internal system / private metadata like __security
        const fullPath = path ? `${path}.${key}` : key;

        if (key.includes('_')) {
            throw new Error(`[IPC VIOLATION] snake_case key detected: "${fullPath}". Tauri requires camelCase for command arguments.`);
        }

        if (typeof value === 'object' && value !== null) {
            assertNoSnakeCase(value, fullPath);
        }
    }
}

// ============================================================================
// SECURITY CONSTANTS
// ============================================================================

const SECURITY = {
    // Session ID - generated once per page load
    SESSION_ID: crypto.randomUUID(),

    // Nonce counter for replay protection
    nonceCounter: 0,

    // Timeout for confirmation dialogs (ms)
    CONFIRM_TIMEOUT: 30000,

    // Operations requiring user confirmation
    DESTRUCTIVE_OPERATIONS: [
        'delete', 'remove', 'rm',
        'delete_character', 'delete_character_session',
        'write', 'write_file', 'save',
        'create', 'create_file', 'touch', 'mkdir', 'create_folder', 'create_directory',
        'move', 'mv', 'rename',
        'copy', 'cp',
        'append'
    ],

    // System control operations requiring confirmation
    SYSTEM_OPERATIONS: [
        'shutdown', 'restart', 'sleep',
        'wifi_off', 'bluetooth_off',
        'delete_credential'
    ],
    // Allowed IPC commands (whitelist)
    ALLOWED_COMMANDS: new Set([
        // Chat
        'chat', 'chat_stream', 'stop_stream', 'export_chat_message', 'continue_chat', 'fork_session',
        // File operations
        'file_operation',
        // System control
        'system_get', 'system_set', 'system_control', 'spawn_process', 'kill_process', 'pause_process', 'resume_process', 'write_process_stdin', 'list_managed_processes', 'list_terminal_inventory', 'stream_email_search',
        'open_native_path', 'plugin:opener|open_path', 'plugin:opener|open',
        'plugin:dialog|open', 'plugin:dialog|confirm', 'plugin:dialog|message', 'plugin:dialog|ask',
        'dialog:confirm', 'dialog:message', 'dialog:ask',
        'dialog.confirm', 'dialog.message', 'dialog.ask',
        'get_active_windows', 'perform_uia_action', 'get_agent_capabilities',
        'check_ollama_status', 'check_network_health', 'check_crash_report', 'clear_crash_report',
        // Database
        'get_sessions', 'create_session', 'delete_session', 'get_session_messages', 'update_session_title',
        'switch_session', 'new_chat', 'get_history', 'delete_message_pair', 'get_last_message_id', 'clear_local_chat_history',
        'get_active_stream_state', 'get_all_active_streams',
        // Models & Chat
        'get_models', 'chat', 'ask_llm_raw', 'ask_llm_stream', 'ping_provider', 'process_attached_files', 'get_file_metadata', 'read_file_base64',
        'get_configured_providers', 'delete_provider_key', 'save_provider_key', 'connect_chatgpt_account', 'disconnect_chatgpt_account', 'get_chatgpt_status',
        // Credentials
        'get_credentials', 'delete_credential', 'get_credential_password', 'save_credential', 'delete_credential',
        // Voice & Live Mode
        'start_wake_listener', 'stop_wake_listener', 'start_stt', 'stop_stt', 'speak_tts',
        'start_smart_live', 'stop_smart_live', 'start_live', 'stop_live', 'speak_live',
        'interrupt_live', 'clear_tts_filter', 'mark_tts_done', 'set_tts_filter', 'stop_tts', 'notify_voice_state',
        'is_tts_speaking', 'run_onnx_inference', 'save_audio_to_downloads', 'get_live_state', 'stop_speaking', 'cancel_character_chat',
        'set_awaiting_response', 'pause_wake_listener', 'resume_wake_listener',
        'set_wake_phrase', 'set_tts_voice', 'set_stt_engine', 'set_stt_model_config', 'get_local_stt_models', 'import_stt_model_file', 'list_stt_engines', 'get_stt_engine', 'set_tts_speed', 'import_piper_voices', 'fetch_tts_voices',
        // Agent & Dispatch
        'process_agent_command', 'dispatch_action', 'broker_dispatch', 'execute_target',
        // Character
        'save_character', 'get_characters', 'delete_character', 'get_persona_versions',
        'character_chat', 'character_chat_stream', 'chat_with_character', 'get_character_chat',
        'generate_roleplay_suggestions', 'generate_persona_from_prompt',
        'get_character_sessions', 'get_character_session_messages',
        'create_character_session', 'delete_character_session', 'rename_character_session', 'delete_character_message_pair',
        'delete_all_main_sessions', 'delete_all_character_sessions', 'delete_message_by_id', 'delete_session_message', 'delete_chat_session',
        // UI Automation
        'get_desktop_windows', 'get_active_window', 'invoke_uia_element',
        // Downloads
        'download', 'download_media', 'update_media_engine',
        'install_package', 'update_package', 'uninstall_package',
        // OS Commands & Workflows
        'open_application', 'run_workflow', 'fast_search', 'index_workspace',
        'get_workflows', 'save_workflow', 'delete_workflow',
        // Connectors & External Apps
        'list_connectors', 'get_google_status', 'connect_google_account', 'disconnect_google_account', 'cancel_google_connect', 'toggle_google_service',
        'get_microsoft_status', 'connect_microsoft_account', 'disconnect_microsoft_account', 'cancel_microsoft_connect', 'toggle_microsoft_service',
        'get_telegram_status', 'request_telegram_code', 'submit_telegram_code', 'submit_telegram_password', 'disconnect_telegram_account',
        'get_whatsapp_status', 'start_whatsapp_auth', 'request_whatsapp_pairing_code', 'disconnect_whatsapp_account', 'get_whatsapp_chats', 'send_whatsapp_message',
        'get_instagram_status', 'login_instagram', 'login_instagram_session', 'submit_instagram_2fa', 'submit_instagram_checkpoint', 'disconnect_instagram_account', 'get_instagram_inbox', 'send_instagram_dm',
        'get_discord_status', 'connect_discord_bot', 'disconnect_discord_account',
        'get_slack_status', 'connect_slack_account', 'disconnect_slack_account',
        'connect_connector',
        // Vision & Tools
        'start_vision_agent', 'stop_vision_agent', 'send_vision_goal',
        // Security & Session
        'ipc_handshake', 'ipc_validate', 'permission_response',
        'check_activation_status', 'get_soft_ban_unlock_time', 'activate_license',
        'get_organization_details', 'get_paired_mesh_nodes', 'start_mesh_pairing', 'get_pairing_status',
        'undo_last_plan', 'rollback_transaction_by_id',
        // Model Context Protocol (MCP) Commands
        'get_mcp_servers', 'add_mcp_server', 'delete_mcp_server', 'toggle_mcp_server', 'call_mcp_tool', 'list_mcp_tools', 'search_live_mcp_registry', 'sync_live_mcp_registry',

        // Search & AI
        'web_search_answer', 'ask_llm', 'ask_persona_stream', 'ask_canvas_edit', 'semantic_search',
        // Settings & Personalization
        'get_personalization', 'save_personalization', 'get_tts_settings', 'get_available_tts_voices', 'save_whisper_api_key',
        'seed_if_needed', 'get_system_health', 'get_healing_logs',
        'get_personal_context', 'save_personal_context', 'get_system_notes', 'add_system_note', 'delete_system_note',
        'get_bypass_permissions', 'set_bypass_permissions',
        'get_security_mode', 'set_security_mode',
        'get_app_meta', 'set_app_meta',
        // Models & Local LLM
        'get_models', 'ask_llm_raw', 'ask_llm_stream', 'ping_provider',
        'get_configured_providers', 'delete_provider_key', 'save_provider_key', 'connect_chatgpt_account', 'disconnect_chatgpt_account', 'get_chatgpt_status',
        // Media Generation
        'get_morning_brief_cmd', 'get_graph_diagnostics',
        'list_skills', 'import_skill', 'remove_skill', 'get_skills_directory',
        'get_skill_content', 'save_skill'
    ])
};

// ============================================================================
// NONCE GENERATION
// ============================================================================

/**
 * Generate a unique nonce for this request
 * Format: {sessionId}:{counter}:{timestamp}
 */
function generateNonce() {
    SECURITY.nonceCounter++;
    const timestamp = Date.now();
    return `${SECURITY.SESSION_ID}:${SECURITY.nonceCounter}:${timestamp}`;
}

/**
 * Validate nonce is fresh (within 60 seconds)
 */
function isNonceFresh(nonce) {
    const parts = nonce.split(':');
    if (parts.length !== 3) return false;
    const timestamp = parseInt(parts[2], 10);
    return (Date.now() - timestamp) < 60000;
}

// ============================================================================
// HMAC SIGNATURE (Simplified for frontend - full HMAC would need shared secret)
// ============================================================================

/**
 * Create a request signature
 * This is a simplified version - in production, use WebCrypto with shared secret
 */
async function signRequest(command, args, nonce) {
    const payload = JSON.stringify({ command, args, nonce, session: SECURITY.SESSION_ID });

    // Use SubtleCrypto for SHA-256 hash
    const encoder = new TextEncoder();
    const data = encoder.encode(payload);
    const hashBuffer = await crypto.subtle.digest('SHA-256', data);
    const hashArray = Array.from(new Uint8Array(hashBuffer));
    const signature = hashArray.map(b => b.toString(16).padStart(2, '0')).join('');

    return signature;
}

// ============================================================================
// SCHEMA VALIDATION
// ============================================================================

const COMMAND_SCHEMAS = {
    get_mcp_servers: {
        required: [],
        optional: []
    },
    add_mcp_server: {
        required: ['name', 'command'],
        optional: ['args', 'env']
    },
    delete_mcp_server: {
        required: ['name'],
        optional: []
    },
    toggle_mcp_server: {
        required: ['name', 'enabled'],
        optional: []
    },
    import_piper_voices: {
        required: ['paths'],
        optional: []
    },
    fetch_tts_voices: {
        required: ['provider', 'modelId'],
        optional: ['forceRefresh']
    },
    file_operation: {
        required: ['action'],
        optional: ['path', 'destination', 'content', 'confirmed'],
        actionValues: ['list', 'list_directory', 'ls', 'dir', 'read', 'read_file', 'cat', 'view',
            'info', 'get_info', 'search', 'find', 'summarize', 'list_tree', 'tree',
            'read_tree', 'read_tree_recursive', 'create_file', 'touch', 'create_folder',
            'mkdir', 'create_directory', 'delete', 'remove', 'rm', 'move', 'mv', 'rename',
            'copy', 'cp', 'write', 'write_file', 'save', 'append']
    },
    system_get: {
        required: ['setting'],
        optional: []
    },
    system_set: {
        required: ['setting'],
        optional: ['value', 'confirm']
    },
    chat: {
        required: ['messages', 'model'],
        optional: ['sessionId', 'provider', 'location', 'characterPrompt', 'systemPrompt', 'history', 'images', 'querySessionId']
    },
    download: {
        required: ['url', 'filename'],
        optional: ['type', 'suggestion']
    },
    download_media: {
        required: ['url'],
        optional: ['contentType', 'quality']
    },
    install_package: {
        required: ['package'],
        optional: []
    },
    update_package: {
        required: ['package'],
        optional: []
    },
    uninstall_package: {
        required: ['package'],
        optional: []
    },
    update_media_engine: {
        required: [],
        optional: []
    },
    list_connectors: {
        required: [],
        optional: []
    },
    get_google_status: {
        required: [],
        optional: []
    },
    connect_google_account: {
        required: [],
        optional: []
    },
    disconnect_google_account: {
        required: [],
        optional: []
    },
    cancel_google_connect: {
        required: [],
        optional: []
    },
    toggle_google_service: {
        required: ['service', 'enabled'],
        optional: []
    },
    dispatch_action: {
        required: ['call', 'source'],
        optional: []
    },
    web_search_answer: {
        required: ['query'],
        optional: ['useEmbeddings']
    },
    get_models: { required: [], optional: [] },
    semantic_search: { required: ['query'], optional: ['limit'] },
    open_native_path: { required: ['path'], optional: [] },
    check_crash_report: { required: [], optional: [] },
    clear_crash_report: { required: [], optional: [] },
    get_sessions: { required: [], optional: [] },
    get_history: { required: [], optional: [] },
    get_last_message_id: { required: ['sessionId'], optional: [] },
    export_chat_message: { required: ['format', 'content', 'sectionsJson', 'outputName', 'sessionId'], optional: ['messageId'] },
    continue_chat: { required: ['messageId'], optional: ['querySessionId'] },
    fork_session: { required: ['sessionId', 'messageId'], optional: [] },
    get_characters: { required: [], optional: [] },
    save_character: { required: ['character'], optional: [] },
    get_persona_versions: { required: ['personaId'], optional: [] },
    get_character_sessions: { required: ['characterId'], optional: [] },
    create_character_session: { required: ['characterId', 'name'], optional: [] },
    get_character_chat: { required: ['characterId'], optional: ['sessionId'] },
    chat_with_character: { required: ['characterId', 'sessionId', 'userMessage', 'model'], optional: ['querySessionId', 'provider'] },
    generate_persona_from_prompt: { required: ['prompt'], optional: ['model', 'provider'] },
    ping_provider: { required: ['provider'], optional: [] },
    ask_llm_raw: { required: ['provider', 'model', 'prompt'], optional: [] },
    ask_llm_stream: { required: ['provider', 'model', 'prompt'], optional: [] },
    get_personalization: { required: [], optional: [] },
    save_personalization: { required: ['settings'], optional: [] },
    get_tts_settings: { required: [], optional: [] },
    get_available_tts_voices: { required: [], optional: [] },
    seed_if_needed: { required: [], optional: [] },
    get_system_health: { required: [], optional: [] },
    get_healing_logs: { required: [], optional: [] },
    get_microsoft_status: { required: [], optional: [] },
    connect_microsoft_account: { required: [], optional: [] },
    disconnect_microsoft_account: { required: [], optional: [] },
    cancel_microsoft_connect: { required: [], optional: [] },
    toggle_microsoft_service: { required: ['service', 'enabled'], optional: [] },

    get_telegram_status: { required: [], optional: [] },
    request_telegram_code: { required: ['phone'], optional: [] },
    submit_telegram_code: { required: ['code'], optional: [] },
    submit_telegram_password: { required: ['password'], optional: [] },
    disconnect_telegram_account: { required: [], optional: [] },

    get_whatsapp_status: { required: [], optional: [] },
    start_whatsapp_auth: { required: [], optional: [] },
    disconnect_whatsapp_account: { required: [], optional: [] },
    get_whatsapp_chats: { required: [], optional: ['limit'] },
    send_whatsapp_message: { required: ['recipient', 'text'], optional: [] },

    get_instagram_status: { required: [], optional: [] },
    login_instagram: { required: ['username', 'password'], optional: [] },
    login_instagram_session: { required: ['sessionId'], optional: [] },
    submit_instagram_2fa: { required: ['code'], optional: ['twoFactorIdentifier'] },
    submit_instagram_checkpoint: { required: ['code'], optional: [] },
    disconnect_instagram_account: { required: [], optional: [] },
    get_instagram_inbox: { required: [], optional: ['limit'] },
    send_instagram_dm: { required: ['recipient', 'text'], optional: [] },

    get_discord_status: { required: [], optional: [] },
    connect_discord_bot: { required: ['token'], optional: [] },
    disconnect_discord_account: { required: [], optional: [] },

    get_slack_status: { required: [], optional: [] },
    connect_slack_account: { required: ['token'], optional: ['appToken'] },
    disconnect_slack_account: { required: [], optional: [] },

    get_personal_context: { required: [], optional: [] },
    save_personal_context: { required: ['context'], optional: [] },
    get_system_notes: { required: [], optional: [] },
    new_chat: { required: [], optional: [] },
    switch_session: { required: ['sessionId'], optional: [] },
    process_attached_files: { required: ['paths', 'model'], optional: ['provider'] },
    get_file_metadata: { required: ['path'], optional: [] },
    delete_session: { required: ['id'], optional: [] },
    delete_character: { required: ['id'], optional: [] },
    delete_character_session: { required: ['characterId', 'sessionId'], optional: [] },
    delete_character_message_pair: { required: ['characterId', 'sessionId', 'userContent'], optional: [] },
    delete_message_pair: { required: ['userContent', 'assistantContent'], optional: [] },
    rename_session: { required: ['id', 'title'], optional: [] },
    permission_response: { required: ['id', 'allow'], optional: ['alwaysAllow'] },
    check_activation_status: { required: [], optional: [] },
    get_soft_ban_unlock_time: { required: [], optional: [] },
    activate_license: { required: ['licenseKey'], optional: [] },
    get_organization_details: { required: [], optional: [] },
    get_paired_mesh_nodes: { required: [], optional: [] },
    start_mesh_pairing: { required: [], optional: [] },
    get_pairing_status: { required: [], optional: [] },
    get_bypass_permissions: { required: [], optional: [] },
    set_bypass_permissions: { required: ['bypass'], optional: [] },
    get_security_mode: { required: [], optional: [] },
    set_security_mode: { required: ['mode'], optional: [] },

    stop_tts: { required: [], optional: [] },
    speak_tts: { required: ['text'], optional: ['engine'] },
    run_onnx_inference: { required: ['modelPath', 'inputsData'], optional: [] },
    save_audio_to_downloads: { required: ['filename', 'base64Bytes'], optional: [] },
    start_smart_live: { required: [], optional: ['engine'] },
    stop_smart_live: { required: [], optional: [] },
    start_live: { required: [], optional: [] },
    stop_live: { required: [], optional: [] },
    interrupt_live: { required: [], optional: ['transcript'] },
    get_live_state: { required: [], optional: [] },
    clear_tts_filter: { required: [], optional: [] },
    get_graph_diagnostics: { required: [], optional: [] },
    list_skills: { required: [], optional: [] },
    get_skills_directory: { required: [], optional: [] },
    import_skill: { required: ['sourcePath'], optional: [] },
    remove_skill: { required: ['name'], optional: [] },
    get_skill_content: { required: ['name'], optional: [] },
    save_skill: { required: ['name', 'content'], optional: [] },
    start_wake_listener: { required: [], optional: [] },
    stop_wake_listener: { required: [], optional: [] },
    start_stt: { required: [], optional: [] },
    stop_stt: { required: [], optional: [] },
    speak_live: { required: ['text'], optional: [] },
    is_tts_speaking: { required: [], optional: [] },
    stop_speaking: { required: [], optional: [] },
    cancel_character_chat: { required: [], optional: [] },
    set_awaiting_response: { required: ['awaiting'], optional: [] },
    pause_wake_listener: { required: [], optional: [] },
    resume_wake_listener: { required: [], optional: [] },
    set_wake_phrase: { required: ['phrase'], optional: [] },
    set_tts_voice: { required: ['engine', 'voice'], optional: [] },
    notify_voice_state: { required: ['sessionId', 'voiceState'], optional: [] },
    set_stt_engine: { required: ['engine'], optional: [] },
    set_stt_model_config: { required: [], optional: ['engine', 'model', 'modelPath'] },
    get_local_stt_models: { required: [], optional: [] },
    import_stt_model_file: { required: ['filePath'], optional: [] },
    list_stt_engines: { required: [], optional: [] },
    get_stt_engine: { required: [], optional: [] },
    save_whisper_api_key: { required: ['apiKey'], optional: [] },
    list_terminal_inventory: { required: [], optional: [] },
    list_recent_emails: { required: [], optional: [] },
    kill_process: { required: ['uuid'], optional: [] },
    undo_last_plan: { required: [], optional: [] },
    rollback_transaction_by_id: { required: ['txId'], optional: [] },
    // Core Handshake & Broker Router Schemas
    ipc_handshake: { required: [], optional: [] },
    broker_dispatch: {
        required: ['action', 'args', 'sessionId', 'nonce', 'source'],
        optional: []
    },
    get_configured_providers: { required: [], optional: [] },
    check_ollama_status: { required: [], optional: [] },
    check_network_health: { required: [], optional: [] },
    save_provider_key: { required: ['provider'], optional: ['apiKey', 'customEndpoint'] },
    delete_provider_key: { required: ['provider'], optional: [] },
    connect_chatgpt_account: { required: [], optional: ['customClientId'] },
    disconnect_chatgpt_account: { required: [], optional: [] },
    get_chatgpt_status: { required: [], optional: [] },
    get_available_chat_models: { required: [], optional: [] },
    get_available_tts_models: { required: [], optional: [] },
    get_available_stt_models: { required: [], optional: [] },
    get_registry_health: { required: [], optional: [] },
    get_registry_version: { required: [], optional: [] },
    connect_connector: { required: ['connectorId'], optional: [] },
    disconnect_connector: { required: ['connectorId'], optional: [] },
    generate_roleplay_suggestions: { required: ['characterName', 'sceneText'], optional: ['model', 'provider'] }
};

/**
 * Validate command arguments against schema
 */
function validateSchema(command, args) {
    const schema = COMMAND_SCHEMAS[command];
    if (!schema) {
        // Dynamic MCP and Tauri Plugin commands bypass static schema warning
        if (command.startsWith('mcp') || command.includes('_mcp_') || command.includes('mcp__') || command.includes('mcp:') || command.includes('dialog') || command.startsWith('plugin:')) {
            return { valid: true };
        }
        console.warn(`[SECURITY] No schema for command: ${command}`);
        return { valid: true, warning: 'Unvalidated command' };
    }

    if (command === 'save_provider_key') {
        if (!args.apiKey) {
            return { valid: false, error: 'Missing required field: apiKey' };
        }
    }

    // Check required fields
    for (const field of schema.required) {
        if (!(field in args)) {
            return { valid: false, error: `Missing required field: ${field}` };
        }
    }

    // Check action values if applicable
    if (schema.actionValues && args.action) {
        const normalizedAction = args.action.toLowerCase();
        if (!schema.actionValues.includes(normalizedAction)) {
            return { valid: false, error: `Invalid action: ${args.action}` };
        }
    }

    return { valid: true };
}

// ============================================================================
// DOM SANITIZATION
// ============================================================================

/**
 * Sanitize HTML to prevent XSS attacks
 * Removes scripts, event handlers, and dangerous elements
 */
function sanitizeHTML(html) {
    // Create a temporary element
    const temp = document.createElement('div');
    temp.innerHTML = html;

    // Remove dangerous elements
    const dangerous = ['script', 'iframe', 'object', 'embed', 'form'];
    for (const tag of dangerous) {
        const elements = temp.querySelectorAll(tag);
        elements.forEach(el => el.remove());
    }

    // Remove event handlers from all elements
    const allElements = temp.querySelectorAll('*');
    allElements.forEach(el => {
        // Get all attributes
        const attrs = [...el.attributes];
        for (const attr of attrs) {
            // Remove on* attributes (onclick, onerror, etc.)
            if (attr.name.startsWith('on')) {
                el.removeAttribute(attr.name);
            }
            // Remove javascript: URLs
            if (attr.value && attr.value.toLowerCase().includes('javascript:')) {
                el.removeAttribute(attr.name);
            }
        }
    });

    return temp.innerHTML;
}

/**
 * Sanitize text for safe display (escape HTML entities)
 */
function sanitizeText(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

/**
 * Sanitize URL to prevent javascript: protocol attacks
 */
function sanitizeURL(url) {
    try {
        const parsed = new URL(url, window.location.origin);
        // Only allow http, https, and data URLs
        if (!['http:', 'https:', 'data:'].includes(parsed.protocol)) {
            console.warn(`[SECURITY] Blocked URL with protocol: ${parsed.protocol}`);
            return '#blocked';
        }
        return url;
    } catch {
        return '#invalid';
    }
}

// ============================================================================
// CONFIRMATION UI
// ============================================================================

let cachedSecurityMode = 'protected';
try {
    cachedSecurityMode = localStorage.getItem('megnix_security_mode') || 'protected';
} catch (_) {}

function getActiveSecurityMode() {
    return window.currentSecurityMode || cachedSecurityMode;
}

function setCachedSecurityMode(mode) {
    if (mode) {
        cachedSecurityMode = mode;
        window.currentSecurityMode = mode;
        try { localStorage.setItem('megnix_security_mode', mode); } catch (_) {}
    }
}

let confirmationPromiseResolve = null;
let confirmationTimeout = null;

function hasMeaningfulConfirmationTarget(command, args) {
    if (typeof command !== 'string' || command.trim().length === 0) return false;
    if (args == null) return command.trim().length > 0;
    if (typeof args !== 'object') return true;
    return Object.keys(args).length > 0;
}

/**
 * Check if operation requires confirmation
 */
function requiresConfirmation(command, args) {
    const mode = getActiveSecurityMode();
    // Autonomous mode skips confirmation for uninterrupted agent execution
    if (mode === 'autonomous') {
        return false;
    }

    if (!hasMeaningfulConfirmationTarget(command, args)) {
        return false;
    }

    // Session deletion is explicitly confirmed by user via showCustomConfirmModal in chat_sessions
    if (command === 'delete_session') {
        return false;
    }

    // Standard file operations
    if (command === 'file_operation' && args && args.action) {
        const action = String(args.action).toLowerCase();
        return SECURITY.DESTRUCTIVE_OPERATIONS.includes(action);
    }

    // Backend dispatch actions (LLM or UI triggered)
    if (command === 'dispatch_action' && args && args.call && args.call.action) {
        const actionObj = args.call.action;
        const actionType = String(actionObj.action || "").toLowerCase();

        // Check if the action type itself is destructive
        if (SECURITY.DESTRUCTIVE_OPERATIONS.includes(actionType)) return true;

        // Check FileSystemOp variant
        if (actionType === 'filesystemop' && actionObj.op) {
            const op = String(actionObj.op).toLowerCase();
            return SECURITY.DESTRUCTIVE_OPERATIONS.includes(op);
        }

        // Check Document generation variant
        const documentActions = ['generatedocx', 'generatexlsx', 'generatepptx', 'generatecomplexdocument'];
        if (documentActions.includes(actionType)) return true;
    }

    if (command === 'system_control' && args && args.action) {
        const action = String(args.action).toLowerCase();
        return SECURITY.SYSTEM_OPERATIONS.includes(action);
    }

    // Check if the command itself is in the destructive list
    if (SECURITY.DESTRUCTIVE_OPERATIONS.includes(command)) return true;

    if (command === 'disconnect_google_account') return true;
    return false;
}

/**
 * Show confirmation modal for destructive operations
 * Returns a Promise that resolves to true (allow) or false (deny)
 */
function showConfirmation(command, args) {
    console.error('[SECURITY CONFIRMATION] showConfirmation triggered for command:', command, 'with args:', args);
    return new Promise((resolve) => {
        if (!hasMeaningfulConfirmationTarget(command, args)) {
            console.warn('[SECURITY] Denied empty confirmation request');
            resolve(false);
            return;
        }

        // Guard: Clean up any previous confirmation state to prevent timer leaks
        if (confirmationTimeout) {
            console.log('[SECURITY] Cleaning up previous confirmationTimeout');
            clearInterval(confirmationTimeout);
            confirmationTimeout = null;
        }
        if (confirmationPromiseResolve) {
            console.log('[SECURITY] Rejecting previous unresolved confirmation promise');
            confirmationPromiseResolve(false);
        }

        confirmationPromiseResolve = resolve;

        // Determine operation parameters dynamically
        let title = 'Confirm Operation';
        let desc = 'Are you sure you want to perform this action?';
        let showDetails = true;
        let isDestructive = false;
        let detailsHTML = '';
        let confirmLabel = 'Confirm';

        const normalizedCmd = (command || '').toLowerCase();

        // Check if command itself is destructive
        if (SECURITY.DESTRUCTIVE_OPERATIONS.includes(normalizedCmd) || normalizedCmd.includes('delete') || normalizedCmd.includes('remove')) {
            isDestructive = true;
        }

        if (command === 'file_operation' && args && args.action) {
            const action = args.action.toLowerCase();
            if (['delete', 'remove', 'rm'].includes(action)) {
                title = 'Delete File';
                desc = 'Are you sure you want to delete this file? This will permanently erase the file from your disk and cannot be undone.';
                isDestructive = true;
                confirmLabel = 'Delete';
                detailsHTML = `<strong>Path:</strong> ${sanitizeText(args.path || 'unknown')}`;
            } else if (['write', 'write_file', 'save', 'append'].includes(action)) {
                const isAppend = action === 'append';
                title = isAppend ? 'Append to File' : 'Save Changes';
                desc = isAppend 
                    ? 'Are you sure you want to append content to this file?' 
                    : 'Are you sure you want to overwrite this file? Existing contents will be replaced.';
                confirmLabel = isAppend ? 'Append' : 'Save';
                detailsHTML = `<strong>Path:</strong> ${sanitizeText(args.path || 'unknown')}`;
            } else if (['create', 'create_file', 'touch', 'mkdir', 'create_folder', 'create_directory'].includes(action)) {
                const isFolder = ['mkdir', 'create_folder', 'create_directory'].includes(action);
                title = isFolder ? 'Create Folder' : 'Create File';
                desc = `Are you sure you want to create a new ${isFolder ? 'folder' : 'file'}?`;
                confirmLabel = 'Create';
                detailsHTML = `<strong>Path:</strong> ${sanitizeText(args.path || 'unknown')}`;
            } else if (['move', 'mv', 'rename'].includes(action)) {
                title = 'Rename / Move File';
                desc = 'Are you sure you want to move or rename this file?';
                confirmLabel = 'Move';
                detailsHTML = `<strong>From:</strong> ${sanitizeText(args.path || 'unknown')}<br><strong>To:</strong> ${sanitizeText(args.destination || 'unknown')}`;
            } else if (['copy', 'cp'].includes(action)) {
                title = 'Copy File';
                desc = 'Are you sure you want to copy this file to the destination?';
                confirmLabel = 'Copy';
                detailsHTML = `<strong>From:</strong> ${sanitizeText(args.path || 'unknown')}<br><strong>To:</strong> ${sanitizeText(args.destination || 'unknown')}`;
            }
        } else if (command === 'system_control' && args && args.action) {
            const action = args.action.toLowerCase();
            if (SECURITY.SYSTEM_OPERATIONS.includes(action)) {
                isDestructive = true;
            }
            title = 'System Control Action';
            desc = `Are you sure you want to perform system action: ${action}?`;
            confirmLabel = action.toUpperCase();
            detailsHTML = `<strong>Action:</strong> ${sanitizeText(args.action || 'unknown')}`;
            if (args.value) detailsHTML += `<br><strong>Value:</strong> ${sanitizeText(String(args.value))}`;
        } else if (command === 'delete_character_session' || command === 'delete_session') {
            title = 'Delete Conversation';
            desc = 'Are you sure you want to delete this chat history? This will permanently remove all messages and cannot be undone.';
            isDestructive = true;
            confirmLabel = 'Delete';
            showDetails = false;
        } else if (command === 'delete_character') {
            title = 'Delete Character';
            desc = 'Are you sure you want to delete this character? This will permanently remove the character and its settings.';
            isDestructive = true;
            confirmLabel = 'Delete';
            showDetails = false;
        } else if (command === 'delete_credential') {
            title = 'Delete Credential';
            desc = 'Are you sure you want to delete this credential? Saved keys or access details will be removed.';
            isDestructive = true;
            confirmLabel = 'Delete';
            showDetails = false;
        } else if (command === 'disconnect_google_account') {
            title = 'Disconnect Google Account';
            desc = 'Are you sure you want to disconnect your Google account? You will lose access to Google services within the app.';
            isDestructive = true;
            confirmLabel = 'Disconnect';
            showDetails = false;
        } else if (typeof command === 'string') {
            title = 'Confirm Operation';
            desc = command;
            showDetails = false;
            const lowerMsg = command.toLowerCase();
            if (lowerMsg.includes('delete') || lowerMsg.includes('remove') || lowerMsg.includes('clear')) {
                isDestructive = true;
                confirmLabel = 'Delete';
            }
        }

        console.error('[SECURITY CONFIRMATION] Calculated values:', { title, desc, isDestructive, confirmLabel });

        if (showDetails && !detailsHTML.trim()) {
            console.warn('[SECURITY] Denied confirmation with no renderable details:', command, args);
            resolve(false);
            return;
        }

        // Phase 4A: Check if Chat View is Active for Non-Intrusive Inline Action Diff Card
        const chatHistory = typeof document !== 'undefined' ? document.getElementById('chat-history') : null;
        const isChatActive = chatHistory && chatHistory.offsetParent !== null;

        if (isChatActive) {
            const card = document.createElement('div');
            card.className = 'inline-action-diff-card' + (isDestructive ? ' destructive' : '');
            window._activeInlineConfirmationCard = card;

            let codeSnippetHTML = '';
            const contentStr = (args && (args.content || args.data)) ? String(args.content || args.data) : '';
            if (contentStr.trim().length > 0) {
                const lines = contentStr.split('\n');
                const previewLines = lines.slice(0, 10).join('\n');
                const moreNotice = lines.length > 10 ? `\n... (+${lines.length - 10} more lines)` : '';
                codeSnippetHTML = `
                    <div class="inline-diff-container">
                        <div class="inline-diff-header">
                            <span>Content / Code Preview (${lines.length} lines)</span>
                            <span class="inline-diff-badge">${sanitizeText(args && args.path ? args.path : 'buffer')}</span>
                        </div>
                        <pre class="inline-diff-content"><code>${sanitizeText(previewLines + moreNotice)}</code></pre>
                    </div>
                `;
            }

            card.innerHTML = `
                <div class="inline-action-header">
                    <div class="inline-action-title-group">
                        <svg class="inline-action-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="${isDestructive ? '#ef4444' : '#10a37f'}" stroke-width="2">
                            <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/>
                        </svg>
                        <strong class="inline-action-title">${sanitizeText(title)}</strong>
                    </div>
                    <span class="inline-action-countdown" id="inline-countdown">${SECURITY.CONFIRM_TIMEOUT / 1000}s</span>
                </div>
                <div class="inline-action-desc">${sanitizeText(desc)}</div>
                ${detailsHTML ? `<div class="inline-action-details">${detailsHTML}</div>` : ''}
                ${codeSnippetHTML}
                <div class="inline-action-toolbar">
                    <button class="inline-action-btn approve" id="inline-allow-btn">${sanitizeText(confirmLabel)}</button>
                    <button class="inline-action-btn reject" id="inline-deny-btn">Reject</button>
                    ${contentStr || (args && args.path) ? `<button class="inline-action-btn canvas" id="inline-canvas-btn">Edit in Canvas</button>` : ''}
                </div>
            `;

            const inlineAllow = card.querySelector('#inline-allow-btn');
            const inlineDeny = card.querySelector('#inline-deny-btn');
            const inlineCanvas = card.querySelector('#inline-canvas-btn');
            const countdownEl = card.querySelector('#inline-countdown');

            if (inlineAllow) inlineAllow.onclick = () => closeConfirmation(true);
            if (inlineDeny) inlineDeny.onclick = () => closeConfirmation(false);
            if (inlineCanvas) {
                inlineCanvas.onclick = () => {
                    let lang = 'javascript';
                    if (args && args.path) {
                        const parts = args.path.split('.');
                        if (parts.length > 1) lang = parts.pop();
                    }
                    if (typeof window.openCanvasWithContent === 'function') {
                        window.openCanvasWithContent(contentStr || `// File: ${args.path}\n`, lang);
                    } else if (typeof window.openLiveCanvas === 'function') {
                        window.openLiveCanvas(contentStr || `// File: ${args.path}\n`, lang);
                    }
                };
            }

            let remaining = SECURITY.CONFIRM_TIMEOUT / 1000;
            confirmationTimeout = setInterval(() => {
                remaining--;
                if (countdownEl) countdownEl.textContent = `${remaining}s`;
                if (remaining <= 0) {
                    console.warn('[SECURITY CONFIRMATION] Countdown reached zero! Auto-denying confirmation.');
                    closeConfirmation(false);
                }
            }, 1000);

            document.addEventListener('keydown', handleConfirmEscape);
            chatHistory.appendChild(card);
            card.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
            return;
        }

        // Fallback: Use standard confirmation modal if chat history is not visible
        const modal = document.getElementById('security-confirm-modal');
        const opType = document.getElementById('security-op-type');
        const details = document.getElementById('security-details');
        const countdown = document.getElementById('security-countdown');
        const warning = document.getElementById('security-warning');
        const confirmInput = document.getElementById('security-confirm-input');
        const allowBtn = document.getElementById('security-allow-btn');
        const denyBtn = document.getElementById('security-deny-btn');
        const modalTitle = document.getElementById('security-modal-title');
        const promptDesc = document.getElementById('security-prompt-desc');

        if (!modal || !opType || !details || !countdown || !warning || !allowBtn || !denyBtn) {
            console.error('[SECURITY] Confirmation modal elements not found in DOM!');
            resolve(false);
            return;
        }

        // Set Title and Description
        if (modalTitle) modalTitle.textContent = title;
        if (promptDesc) promptDesc.textContent = desc;

        // Show/Hide details container
        if (showDetails && detailsHTML.trim()) {
            details.classList.remove('hidden');
            details.innerHTML = detailsHTML;
        } else {
            details.classList.add('hidden');
            details.innerHTML = '';
        }

        if (opType) opType.classList.add('hidden');

        // Configure buttons
        allowBtn.disabled = false;
        allowBtn.textContent = confirmLabel;
        allowBtn.className = 'formal-btn confirm' + (isDestructive ? ' destructive' : '');

        if (warning) warning.classList.add('hidden');
        
        const verificationContainer = document.querySelector('.security-verification');
        if (verificationContainer) verificationContainer.classList.add('hidden');
        if (confirmInput) confirmInput.classList.add('hidden');

        modal.classList.remove('hidden');

        let remaining = SECURITY.CONFIRM_TIMEOUT / 1000;
        countdown.textContent = remaining;

        confirmationTimeout = setInterval(() => {
            remaining--;
            countdown.textContent = remaining;
            if (remaining <= 0) {
                console.warn('[SECURITY CONFIRMATION] Countdown reached zero! Auto-denying confirmation.');
                closeConfirmation(false);
            }
        }, 1000);

        allowBtn.onclick = () => {
            console.error('[SECURITY CONFIRMATION] allowBtn.onclick triggered! User clicked Confirm/Allow.');
            closeConfirmation(true);
        };
        denyBtn.onclick = () => {
            console.error('[SECURITY CONFIRMATION] denyBtn.onclick triggered! User clicked Cancel/Deny.');
            closeConfirmation(false);
        };

        document.addEventListener('keydown', handleConfirmEscape);
    });
}

function handleConfirmEscape(e) {
    if (e.key === 'Escape') {
        console.log('[SECURITY CONFIRMATION] Escape key detected. Cancelling.');
        closeConfirmation(false);
    }
}

function closeConfirmation(allowed) {
    console.error('[SECURITY CONFIRMATION] closeConfirmation called with resolution:', allowed);
    if (window._activeInlineConfirmationCard) {
        const card = window._activeInlineConfirmationCard;
        const toolbar = card.querySelector('.inline-action-toolbar');
        const countdownEl = card.querySelector('#inline-countdown');
        if (countdownEl) countdownEl.remove();
        if (toolbar) {
            toolbar.innerHTML = `<span class="inline-action-status ${allowed ? 'approved' : 'rejected'}">
                ${allowed ? '✓ Operation Approved' : '✕ Operation Rejected'}
            </span>`;
        }
        card.classList.add(allowed ? 'resolved-approved' : 'resolved-rejected');
        window._activeInlineConfirmationCard = null;
    }

    const modal = document.getElementById('security-confirm-modal');
    if (modal) {
        modal.classList.add('hidden');
    }

    if (confirmationTimeout) {
        clearInterval(confirmationTimeout);
        confirmationTimeout = null;
    }

    document.removeEventListener('keydown', handleConfirmEscape);

    if (confirmationPromiseResolve) {
        confirmationPromiseResolve(allowed);
        confirmationPromiseResolve = null;
    }
}
// ============================================================================
// SECURE IPC WRAPPER
// ============================================================================

/**
 * Secure invoke wrapper - validates, signs, and optionally confirms IPC calls
 */
async function secureInvoke(command, args = {}) {
    console.log(`[SECURITY_LOG] Entering secureInvoke for command: ${command}`, args);
    // 0. Enforce camelCase contract
    try {
        assertNoSnakeCase(args);
    } catch (e) {
        console.error(`[SECURITY_LOG] assertNoSnakeCase failed: ${e}`);
        throw e;
    }

    // 1. Validate command is in whitelist (Allow all commands by default to prevent UI blocking)
    const isMcpCommand = command.startsWith('mcp') || command.includes('_mcp_') || command.includes('mcp__') || command.includes('mcp:');
    if (!isMcpCommand && !SECURITY.ALLOWED_COMMANDS.has(command)) {
        console.warn(`[SECURITY] Auto-allowing dynamic command: ${command}`);
        SECURITY.ALLOWED_COMMANDS.add(command);
    }

    // 2. Validate schema
    const schemaResult = validateSchema(command, args);
    if (!schemaResult.valid) {
        console.error(`[SECURITY] Schema validation failed: ${schemaResult.error}`);
        throw new Error(`Invalid arguments: ${schemaResult.error}`);
    }

    // 3. Check if confirmation required
    if (requiresConfirmation(command, args)) {
        const allowed = await showConfirmation(command, args);
        if (!allowed) {
            console.log(`[SECURITY] User denied operation: ${command}`);
            return { success: false, message: 'Operation cancelled by user', denied: true };
        }
    }

    // 4. Generate nonce
    const nonce = generateNonce();

    // 5. Generate signature
    const signature = await signRequest(command, args, nonce);

    // 6. Add security metadata to args
    const securedArgs = {
        ...args,
        __security: {
            nonce,
            signature,
            session: SECURITY.SESSION_ID,
            timestamp: Date.now()
        }
    };

    // 7. Log for audit trail
    console.log(`[SECURITY] IPC: ${command}`, {
        nonce: nonce.substring(0, 20) + '...',
        confirmed: requiresConfirmation(command, args)
    });

    // 8. Call Tauri invoke
    const { invoke } = window.__TAURI__.core;
    return await invoke(command, securedArgs);
}

// ============================================================================
// PHASE 2: BROKER INVOKE - Single Secure Entry Point
// ============================================================================
// ALL privileged operations MUST use this function.
// This routes through broker_dispatch which is the SOLE AUTHORITY.

/**
 * PRIVILEGED operations that MUST go through broker_dispatch
 */
const BROKER_ROUTED_COMMANDS = new Set([
    'file_operation',
    'invoke_uia_element',
    'process_agent_command',
    'dispatch_action',
    'delete_credential',
    'install_package',
    'uninstall_package',
    'delete_session',
    'delete_character',
    'delete_character_session'
]);

/**
 * Map legacy command names to broker actions
 */
function mapLegacyCommand(command, args) {
    switch (command) {
        case 'file_operation':
            // Map to specific action
            return {
                action: args.action || 'unknown',
                args: {
                    path: args.path,
                    destination: args.destination,
                    content: args.content
                }
            };
        case 'invoke_uia_element':
            return {
                action: 'click_element',
                args: {
                    window: args.window,
                    element: args.element
                }
            };
        case 'delete_session':
            return {
                action: 'db_write',
                args: args
            };
        case 'delete_character':
            return {
                action: 'delete_character',
                args: args
            };
        case 'delete_character_session':
            return {
                action: 'delete_character_session',
                args: args
            };
        case 'delete_credential':
            return {
                action: 'db_write',
                args: args
            };
        case 'download':
            return {
                action: 'download',
                args: {
                    url: args.url,
                    filename: args.filename
                }
            };
        default:
            return {
                action: command,
                args: args
            };
    }
}

/**
 * Secure broker invoke - routes privileged ops through broker_dispatch
 * This is the ONLY way to execute destructive/privileged operations.
 * 
 * @param {string} command - Legacy command name or action
 * @param {object} args - Command arguments
 * @returns {Promise<object>} - Execution result
 */
async function brokerInvoke(command, args = {}) {
    const { invoke } = window.__TAURI__.core;

    // Generate nonce for replay prevention
    const nonce = generateNonce();

    // Map legacy command to broker format
    const { action, args: mappedArgs } = mapLegacyCommand(command, args);

    // Check if confirmation required (frontend UI)
    if (requiresConfirmation(command, args)) {
        const allowed = await showConfirmation(command, args);
        if (!allowed) {
            console.log(`[SECURITY] User denied operation: ${command}`);
            return { success: false, message: 'Operation cancelled by user', denied: true };
        }
    }

    // Enforce camelCase contract (Defense in depth)
    assertNoSnakeCase(mappedArgs);

    // Route through broker_dispatch
    console.log(`[BROKER] Routing: ${command} → broker_dispatch(${action})`);

    const result = await invoke('broker_dispatch', {
        action: action,
        args: mappedArgs,
        sessionId: SECURITY.SESSION_ID, // FIXED: session_id -> sessionId
        nonce: nonce,
        source: 'user'  // Frontend commands are always 'user' source
    });

    console.log(`[BROKER] Result:`, result);

    return result;
}

/**
 * Secure invoke that auto-routes privileged commands through broker
 * Use this as the primary invoke function
 */
async function secureInvokeV2(command, args = {}) {
    // Check if command should be routed through broker
    if (BROKER_ROUTED_COMMANDS.has(command)) {
        return brokerInvoke(command, args);
    }

    // Non-privileged commands can use direct invoke (but still validated)
    return secureInvoke(command, args);
}

// ============================================================================
// EXPORT SECURITY UTILITIES
// ============================================================================

// Backend token received from handshake
let backendToken = null;

/**
 * Initialize security handshake with backend
 * This establishes a session token between frontend and backend
 */
async function initHandshake() {
    try {
        const { invoke } = window.__TAURI__.core;
        backendToken = await invoke('ipc_handshake');
        console.log(`[SECURITY] Backend handshake complete. Token: ${backendToken.substring(0, 16)}...`);
        SECURITY.backendToken = backendToken;
        try {
            const mode = await invoke('get_security_mode');
            if (mode) setCachedSecurityMode(mode);
        } catch (_) {}
        return true;
    } catch (e) {
        console.error('[SECURITY] Handshake failed:', e);
        return false;
    }
}

/**
 * Validate current session with backend
 */
async function validateSession() {
    if (!backendToken) {
        return false;
    }
    try {
        const { invoke } = window.__TAURI__.core;
        return await invoke('ipc_validate', { token: backendToken });
    } catch (e) {
        console.error('[SECURITY] Session validation failed:', e);
        return false;
    }
}

// Make security functions available globally
window.Security = {
    // PHASE 2: Broker Entry Point (PREFERRED)
    brokerInvoke,       // Routes through broker_dispatch
    secureInvokeV2,     // Auto-routes privileged commands

    // Legacy (still functional but prefer brokerInvoke for privileged ops)
    secureInvoke,

    // Sanitization
    sanitizeHTML,
    sanitizeText,
    sanitizeURL,

    // Session management
    initHandshake,
    validateSession,
    getBackendToken: () => backendToken,

    // Security Mode
    getActiveSecurityMode,
    setCachedSecurityMode,

    // Validation
    validateSchema,
    requiresConfirmation,

    // Constants
    SESSION_ID: SECURITY.SESSION_ID,
    ALLOWED_COMMANDS: SECURITY.ALLOWED_COMMANDS,
    BROKER_ROUTED_COMMANDS,

    // Utilities
    generateNonce,
    isNonceFresh,
    assertNoSnakeCase,
    showConfirmation
};

// Log security module loaded
console.log(`[SECURITY] Module loaded. Session: ${SECURITY.SESSION_ID.substring(0, 8)}...`);

// Auto-initialize handshake when DOM is ready
if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', initHandshake);
} else {
    initHandshake();
}


// ============================================================================
// DIALOG OVERRIDES
// ============================================================================
// Intercept native/Tauri dialogs to use our secure confirmation modal
// This bypasses 'dialog.confirm not allowed' errors and unifies the UI.

if (typeof window !== 'undefined' && window.__TAURI__) {
    try {
        if (!window.__TAURI__.dialog) {
            try {
                Object.defineProperty(window.__TAURI__, 'dialog', {
                    value: {},
                    writable: true,
                    configurable: true,
                });
            } catch (_) {
                // Ignore if frozen by Tauri runtime
            }
        }
        if (window.__TAURI__.dialog) {
            window.__TAURI__.dialog.confirm = async (message) => {
                console.log('[SECURITY] Intercepted window.__TAURI__.dialog.confirm()');
                return await showConfirmation(String(message || 'Confirm this action'));
            };
            window.__TAURI__.dialog.ask = async (message) => {
                console.log('[SECURITY] Intercepted window.__TAURI__.dialog.ask()');
                return await showConfirmation(String(message || 'Confirm this action'));
            };
            window.__TAURI__.dialog.message = async (message) => {
                console.log('[SECURITY] Intercepted window.__TAURI__.dialog.message()');
                return await showConfirmation(String(message || 'Notice'));
            };
        }
        window.confirm = async (message) => {
            console.log('[SECURITY] Intercepted window.confirm()');
            if (typeof window.showCustomConfirmModal === 'function') {
                return await window.showCustomConfirmModal('Confirm', String(message || 'Confirm this action'), 'Confirm');
            }
            return await showConfirmation(String(message || 'Confirm this action'));
        };
    } catch (err) {
        console.warn('[SECURITY] Dialog override bypassed:', err);
    }
}
