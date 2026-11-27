DROP TABLE IF EXISTS audit_logs;
DROP TABLE IF EXISTS operational_events;
DROP TABLE IF EXISTS security_events;
DROP TABLE IF EXISTS devices;
DROP TABLE IF EXISTS licenses;
DROP TABLE IF EXISTS global_settings;

CREATE TABLE global_settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

-- Insert default emergency controls
INSERT INTO global_settings (key, value) VALUES ('pause_activations', 'false');
INSERT INTO global_settings (key, value) VALUES ('disable_refreshes', 'false');
INSERT INTO global_settings (key, value) VALUES ('min_client_version', 'v0.0.0');

CREATE TABLE licenses (
    id TEXT PRIMARY KEY,
    tier TEXT NOT NULL,
    max_devices INTEGER DEFAULT 1,
    status TEXT DEFAULT 'active', -- active, suspended, revoked
    admin_notes TEXT DEFAULT '',
    schema_version TEXT DEFAULT 'v1',
    created_at INTEGER NOT NULL
);

CREATE TABLE devices (
    id TEXT PRIMARY KEY,
    license_id TEXT NOT NULL,
    hw_fingerprint TEXT NOT NULL,
    nickname TEXT DEFAULT 'Unknown PC',
    app_version TEXT DEFAULT 'unknown',
    trust_score INTEGER DEFAULT 100,
    status TEXT DEFAULT 'active', -- active, soft_ban, hard_ban, cooldown, quarantined
    soft_ban_expires_at INTEGER,
    last_refresh INTEGER NOT NULL,
    transfer_count INTEGER DEFAULT 0,
    FOREIGN KEY(license_id) REFERENCES licenses(id)
);

CREATE TABLE security_events (
    id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL,
    event_type TEXT NOT NULL, -- e.g., hwid_drift, token_replay
    score_delta INTEGER NOT NULL,
    timestamp INTEGER NOT NULL,
    FOREIGN KEY(device_id) REFERENCES devices(id)
);

CREATE TABLE operational_events (
    id TEXT PRIMARY KEY,
    device_id TEXT NOT NULL,
    admin_id TEXT NOT NULL,
    event_type TEXT NOT NULL, -- e.g., device_transfer, manual_reset
    reason TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    FOREIGN KEY(device_id) REFERENCES devices(id)
);

CREATE TABLE audit_logs (
    id TEXT PRIMARY KEY,
    admin_id TEXT NOT NULL,
    action TEXT NOT NULL,
    target_id TEXT NOT NULL,
    reason_code TEXT NOT NULL,
    admin_note TEXT DEFAULT '',
    ip_hash TEXT NOT NULL,
    timestamp INTEGER NOT NULL
);
