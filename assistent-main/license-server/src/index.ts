import { Hono } from 'hono';
import { signToken, getPublicKeyArray, getPublicKeyHex } from './crypto';
import { dashboardHtml } from './dashboard';

type Bindings = {
    DB: D1Database;
    LICENSE_CACHE?: KVNamespace;
    ADMIN_SECRET?: string;
    PRIVATE_KEY?: string;
};

function isLocalRequest(c: any): boolean {
    try {
        const hostname = new URL(c.req.url).hostname;
        return hostname === '127.0.0.1' || hostname === 'localhost';
    } catch {
        return false;
    }
}

const app = new Hono<{ Bindings: Bindings }>();

// Load Shedder & Concurrency Gate Settings
let activeRequests = 0;
let waitingRequests = 0;
let shedRequests = 0;
const MAX_CONCURRENT_REQUESTS = 20; // Pool limit for local testing
const MAX_QUEUE_SIZE = 30;          // Queue limit for local testing
let lastLoggedTime = Date.now();

async function loadShedderMiddleware(c: any, next: any) {
    // Periodic Load logging (every 10 seconds if there's activity)
    const now = Date.now();
    if (now - lastLoggedTime > 10000) {
        if (activeRequests > 0 || waitingRequests > 0 || shedRequests > 0) {
            console.log(`[LOAD METRICS] active=${activeRequests} waiting=${waitingRequests} shed=${shedRequests}`);
            shedRequests = 0;
        }
        lastLoggedTime = now;
    }

    if (activeRequests >= MAX_CONCURRENT_REQUESTS) {
        if (waitingRequests >= MAX_QUEUE_SIZE) {
            shedRequests++;
            console.warn(`[LOAD SHEDDER] Queue full. Rejecting request from IP: ${c.req.header('CF-Connecting-IP') || '127.0.0.1'}`);
            c.header("Retry-After", "5");
            return c.json({
                error: "server_busy",
                reason: "Server is experiencing high load. Please try again in 5 seconds."
            }, 503);
        }

        waitingRequests++;
        try {
            const startTime = Date.now();
            let resolved = false;
            while (Date.now() - startTime < 5000) {
                await new Promise(resolve => setTimeout(resolve, 100));
                if (activeRequests < MAX_CONCURRENT_REQUESTS) {
                    resolved = true;
                    break;
                }
            }

            if (!resolved) {
                shedRequests++;
                console.warn(`[LOAD SHEDDER] Request timed out in queue. Rejecting request from IP: ${c.req.header('CF-Connecting-IP') || '127.0.0.1'}`);
                c.header("Retry-After", "5");
                return c.json({
                    error: "server_timeout",
                    reason: "Server busy. Request timed out in queue."
                }, 503);
            }
        } finally {
            waitingRequests--;
        }
    }

    activeRequests++;
    try {
        return await next();
    } finally {
        activeRequests--;
    }
}

app.use('*', loadShedderMiddleware);

// L1 Cache (isolate memory) to prevent KV / DB reads on hot paths
const l1SettingsCache = new Map<string, { value: string; expires: number }>();
const l1DeviceCache = new Map<string, { data: any; expires: number }>();

async function getGlobalSettingCached(env: Bindings, key: string): Promise<string> {
    const now = Date.now();
    const cached = l1SettingsCache.get(key);
    if (cached && now < cached.expires) {
        return cached.value;
    }

    const row: any = await env.DB.prepare("SELECT value FROM global_settings WHERE key = ?").bind(key).first();
    const value = row ? row.value : 'false';

    l1SettingsCache.set(key, { value, expires: now + 10000 }); // Cache for 10 seconds
    return value;
}

async function getCachedDevice(env: Bindings, key: string): Promise<any | null> {
    const now = Date.now();
    const l1 = l1DeviceCache.get(key);
    if (l1 && now < l1.expires) {
        return l1.data;
    }

    if (env.LICENSE_CACHE) {
        try {
            const kvVal = await env.LICENSE_CACHE.get(key);
            if (kvVal) {
                const data = JSON.parse(kvVal);
                l1DeviceCache.set(key, { data, expires: now + 10000 }); // Cache for 10 seconds in L1
                return data;
            }
        } catch (e) {
            console.error("KV read error:", e);
        }
    }
    return null;
}

async function setCachedDevice(env: Bindings, key: string, data: any) {
    const now = Date.now();
    l1DeviceCache.set(key, { data, expires: now + 10000 });

    if (env.LICENSE_CACHE) {
        try {
            await env.LICENSE_CACHE.put(key, JSON.stringify(data), { expirationTtl: 3600 }); // Cache for 1 hour in L2
        } catch (e) {
            console.error("KV write error:", e);
        }
    }
}

async function invalidateCachedDevice(env: Bindings, deviceId: string, licenseId: string) {
    const key = `device:${deviceId}:${licenseId}`;
    l1DeviceCache.delete(key);
    if (env.LICENSE_CACHE) {
        try {
            await env.LICENSE_CACHE.delete(key);
        } catch (e) {
            console.error("KV delete error:", e);
        }
    }
}

// Security: Rate Limits & Ban caches
const l1RateLimitCache = new Map<string, { count: number; resetTime: number; violations: number }>();
const l1BanCache = new Map<string, number>();
const l1TrustCache = new Map<string, { score: number; status: string; softBanExpiresAt: number | null; expires: number }>();

function validateInputSchema(body: any): { valid: boolean; error?: string } {
    if (!body || typeof body !== 'object') {
        return { valid: false, error: "Invalid payload format" };
    }

    const { license_id, license_key, device_id, nickname, app_version } = body;

    // 1. Strict regex for license key (MEGNIX-XXX-XXXXXXXX)
    const licenseVal = license_id || license_key;
    if (licenseVal !== undefined) {
        if (typeof licenseVal !== 'string' || !/^MEGNIX-[A-Z0-9]+-[A-Z0-9]+$/i.test(licenseVal)) {
            return { valid: false, error: "Malformed license key" };
        }
    }

    // 2. Strict regex for device SHA256 ID
    if (device_id !== undefined) {
        if (typeof device_id !== 'string' || !/^[a-f0-9]{64}$/i.test(device_id)) {
            return { valid: false, error: "Malformed hardware footprint" };
        }
    }

    // 3. Strict regex for device nickname (alphanumeric, spaces, underscores, dashes only)
    if (nickname !== undefined) {
        if (typeof nickname !== 'string' || !/^[a-zA-Z0-9\s\-_]{1,64}$/.test(nickname)) {
            return { valid: false, error: "Forbidden characters in device nickname" };
        }
    }

    // 4. Strict regex for app version (semver like v1.0.0 or 0.1.2)
    if (app_version !== undefined) {
        if (typeof app_version !== 'string' || !/^[vV]?[0-9]+\.[0-9]+\.[0-9]+(-[a-zA-Z0-9.]+)?$/.test(app_version)) {
            return { valid: false, error: "Malformed application version" };
        }
    }

    return { valid: true };
}

function checkRateLimit(key: string, now: number): { allowed: boolean; triggerBan: boolean } {
    let limit = l1RateLimitCache.get(key);
    if (!limit || now >= limit.resetTime) {
        l1RateLimitCache.set(key, {
            count: 1,
            resetTime: now + 15,
            violations: limit ? Math.max(0, limit.violations - 1) : 0
        });
        return { allowed: true, triggerBan: false };
    }

    limit.count++;
    if (limit.count > 2) {
        limit.violations++;
        console.warn(`[RATE LIMIT] Violation registered for ${key}. Count: ${limit.count}, Violations: ${limit.violations}`);

        // Auto-ban if they violate limits 3 times consecutively
        if (limit.violations >= 3) {
            return { allowed: false, triggerBan: true };
        }
        return { allowed: false, triggerBan: false };
    }

    return { allowed: true, triggerBan: false };
}

async function getCachedBan(env: Bindings, key: string, now: number): Promise<boolean> {
    const l1Ban = l1BanCache.get(key);
    if (l1Ban) {
        if (now < l1Ban) return false; // Ban still active
        l1BanCache.delete(key);
    }

    if (env.LICENSE_CACHE) {
        try {
            const kvVal = await env.LICENSE_CACHE.get(key);
            if (kvVal) {
                const expiresAt = parseInt(kvVal, 10);
                if (now < expiresAt) {
                    l1BanCache.set(key, expiresAt);
                    return false;
                }
                await env.LICENSE_CACHE.delete(key);
            }
        } catch (e) {
            console.error("KV ban check error:", e);
        }
    }
    return true; // No ban
}

async function setCachedBan(env: Bindings, key: string, expiresAt: number) {
    l1BanCache.set(key, expiresAt);
    if (env.LICENSE_CACHE) {
        try {
            const ttl = Math.max(60, expiresAt - Math.floor(Date.now() / 1000));
            await env.LICENSE_CACHE.put(key, String(expiresAt), { expirationTtl: ttl });
        } catch (e) {
            console.error("KV ban set error:", e);
        }
    }
}

async function getTrustState(env: Bindings, ip: string, deviceId: string, licenseId: string, now: number): Promise<{
    score: number;
    status: string;
    softBanExpiresAt: number | null;
    isRegistered: boolean;
}> {
    // 1. If we have a valid registered device, check cache and DB
    if (deviceId !== 'unknown' && /^[a-f0-9]{64}$/i.test(deviceId)) {
        const cacheKey = `device:${deviceId}:${licenseId}`;
        let cached = await getCachedDevice(env, cacheKey);

        if (cached) {
            // Auto-heal soft_ban if expired
            if (cached.status === 'soft_ban' && cached.soft_ban_expires_at && now >= cached.soft_ban_expires_at) {
                cached.status = 'active';
                cached.soft_ban_expires_at = null;
                cached.trust_score = 100;
                await env.DB.prepare("UPDATE devices SET status = 'active', trust_score = 100, soft_ban_expires_at = NULL WHERE id = ?").bind(deviceId).run();
                await setCachedDevice(env, cacheKey, cached);
            }
            return {
                score: cached.trust_score !== undefined ? cached.trust_score : 100,
                status: cached.status || 'active',
                softBanExpiresAt: cached.soft_ban_expires_at || null,
                isRegistered: true
            };
        }

        // Query DB
        const device: any = await env.DB.prepare("SELECT status, trust_score, soft_ban_expires_at, last_refresh FROM devices WHERE id = ?").bind(deviceId).first();
        if (device) {
            let status = device.status || 'active';
            let softBanExpiresAt = device.soft_ban_expires_at || null;
            let score = device.trust_score !== undefined ? device.trust_score : 100;

            // Auto-heal soft_ban if expired
            if (status === 'soft_ban' && softBanExpiresAt && now >= softBanExpiresAt) {
                status = 'active';
                softBanExpiresAt = null;
                score = 100;
                await env.DB.prepare("UPDATE devices SET status = 'active', trust_score = 100, soft_ban_expires_at = NULL WHERE id = ?").bind(deviceId).run();
            }

            cached = {
                id: deviceId,
                license_id: licenseId,
                status,
                trust_score: score,
                soft_ban_expires_at: softBanExpiresAt,
                last_refresh: device.last_refresh
            };
            await setCachedDevice(env, cacheKey, cached);

            return {
                score,
                status,
                softBanExpiresAt,
                isRegistered: true
            };
        }
    }

    // 2. If unregistered device, or no device ID, use IP/unregistered trust cache
    const key = deviceId !== 'unknown' ? `trust:device:${deviceId}` : `trust:ip:${ip}`;

    // Check L1 cache
    const cachedL1 = l1TrustCache.get(key);
    if (cachedL1 && now < cachedL1.expires) {
        // Auto-heal soft_ban if expired
        if (cachedL1.status === 'soft_ban' && cachedL1.softBanExpiresAt && now >= cachedL1.softBanExpiresAt) {
            cachedL1.status = 'active';
            cachedL1.softBanExpiresAt = null;
            cachedL1.score = 100;
        }
        return {
            score: cachedL1.score,
            status: cachedL1.status,
            softBanExpiresAt: cachedL1.softBanExpiresAt,
            isRegistered: false
        };
    }

    // Check KV
    if (env.LICENSE_CACHE) {
        try {
            const kvVal = await env.LICENSE_CACHE.get(key);
            if (kvVal) {
                const parsed = JSON.parse(kvVal);
                let status = parsed.status || 'active';
                let softBanExpiresAt = parsed.softBanExpiresAt || null;
                let score = parsed.score !== undefined ? parsed.score : 100;

                if (status === 'soft_ban' && softBanExpiresAt && now >= softBanExpiresAt) {
                    status = 'active';
                    softBanExpiresAt = null;
                    score = 100;
                }

                l1TrustCache.set(key, { score, status, softBanExpiresAt, expires: now + 10 });
                return { score, status, softBanExpiresAt, isRegistered: false };
            }
        } catch (e) {
            console.error("KV trust read error:", e);
        }
    }

    return {
        score: 100,
        status: 'active',
        softBanExpiresAt: null,
        isRegistered: false
    };
}

async function updateTrustState(
    env: Bindings,
    ip: string,
    deviceId: string,
    licenseId: string,
    newScore: number,
    newStatus: string,
    softBanExpiresAt: number | null,
    isRegistered: boolean,
    now: number
) {
    if (isRegistered && deviceId !== 'unknown') {
        // Update D1
        await env.DB.prepare("UPDATE devices SET trust_score = ?, status = ?, soft_ban_expires_at = ? WHERE id = ?")
            .bind(newScore, newStatus, softBanExpiresAt, deviceId)
            .run();

        // Update cache
        const cacheKey = `device:${deviceId}:${licenseId}`;
        let cached = await getCachedDevice(env, cacheKey);
        if (cached) {
            cached.status = newStatus;
            cached.trust_score = newScore;
            cached.soft_ban_expires_at = softBanExpiresAt;
        } else {
            cached = {
                id: deviceId,
                license_id: licenseId,
                status: newStatus,
                trust_score: newScore,
                soft_ban_expires_at: softBanExpiresAt,
                last_refresh: now
            };
        }
        await setCachedDevice(env, cacheKey, cached);
    } else {
        const key = deviceId !== 'unknown' ? `trust:device:${deviceId}` : `trust:ip:${ip}`;
        const data = { score: newScore, status: newStatus, softBanExpiresAt };

        // Update L1
        l1TrustCache.set(key, { ...data, expires: now + 10 });

        // Update KV
        if (env.LICENSE_CACHE) {
            try {
                await env.LICENSE_CACHE.put(key, JSON.stringify(data), { expirationTtl: 3600 });
            } catch (e) {
                console.error("KV trust write error:", e);
            }
        }
    }
}

async function enforceSecurityRules(c: any, body: any): Promise<Response | null> {
    const clientHeader = c.req.header('X-Megnix-Client');
    if (!clientHeader || clientHeader !== 'desktop') {
        console.warn(`[SECURITY] Blocked request from unauthorized client signature: ${clientHeader || 'none'}`);
        return c.json({ error: "Unauthorized access" }, 401) as any;
    }

    const ip = c.req.header('CF-Connecting-IP') || '127.0.0.1';
    const deviceId = body?.device_id || body?.deviceId || 'unknown';
    const licenseId = body?.license_id || body?.licenseKey || 'unknown';
    const now = Math.floor(Date.now() / 1000);

    const ipBanKey = `ban:ip:${ip}`;

    // Get current trust state
    const trustState = await getTrustState(c.env, ip, deviceId, licenseId, now);

    if (trustState.isRegistered) {
        // Legitimate registered device - device status takes priority over IP ban
        if (trustState.status === 'hard_ban') {
            return c.json({
                error: "hard_ban",
                reason: "Device permanently banned due to severe abuse."
            }, 403);
        }

        if (trustState.status === 'soft_ban' && trustState.softBanExpiresAt && now < trustState.softBanExpiresAt) {
            console.warn(`[SECURITY] Blocked request from soft-banned registered device: ${deviceId}`);
            return c.json({
                error: "soft_ban",
                reason: "Temporary verification restriction active.",
                unlocks_at: trustState.softBanExpiresAt
            }, 403);
        }

        // Legitimate device: ignore IP-level ban check!
    } else {
        // Unregistered device or IP check: verify IP ban first
        const ipBanValid = await getCachedBan(c.env, ipBanKey, now);
        if (!ipBanValid) {
            console.warn(`[SECURITY] Blocked request from banned IP: ${ip}`);

            // Get existing IP ban expiration to avoid sliding it forward on every single ping
            let ipBanExpiration = now + 3600;
            const l1Ban = l1BanCache.get(ipBanKey);
            if (l1Ban) {
                ipBanExpiration = l1Ban;
            } else if (c.env.LICENSE_CACHE) {
                try {
                    const kvVal = await c.env.LICENSE_CACHE.get(ipBanKey);
                    if (kvVal) {
                        ipBanExpiration = parseInt(kvVal, 10);
                    }
                } catch (e) {
                    console.error("KV read error:", e);
                }
            }

            return c.json({
                error: "soft_ban",
                reason: "Security block active due to sustained rate violations or injection attempts.",
                unlocks_at: ipBanExpiration
            }, 403);
        }

        // Check if unregistered device ID itself is soft-banned
        if (trustState.status === 'soft_ban' && trustState.softBanExpiresAt && now < trustState.softBanExpiresAt) {
            console.warn(`[SECURITY] Blocked request from soft-banned unregistered device: ${deviceId}`);
            return c.json({
                error: "soft_ban",
                reason: "Temporary verification restriction active.",
                unlocks_at: trustState.softBanExpiresAt
            }, 403);
        }
    }

    // 2. Strict Input Schema Validation
    const schemaCheck = validateInputSchema(body);
    if (!schemaCheck.valid) {
        console.error(`[SECURITY ALERT] Schema validation failed from IP: ${ip}, Device: ${deviceId}. Error: ${schemaCheck.error}`);

        // Deduct 5 points
        const newScore = Math.max(0, trustState.score - 5);
        let newStatus = 'active';
        let softBanExpiresAt: number | null = null;

        if (newScore < 80) {
            newStatus = 'soft_ban';
            softBanExpiresAt = now + 3600;
        } else if (newScore < 90) {
            newStatus = 'quarantined';
        }

        await updateTrustState(c.env, ip, deviceId, licenseId, newScore, newStatus, softBanExpiresAt, trustState.isRegistered, now);

        if (newStatus === 'soft_ban') {
            // Also legacy ban the IP for safety
            await setCachedBan(c.env, ipBanKey, now + 3600);
            return c.json({
                error: "soft_ban",
                reason: `Security violation: ${schemaCheck.error}`,
                unlocks_at: softBanExpiresAt
            }, 403);
        }

        return c.json({
            error: "bad_request",
            reason: `Security violation: ${schemaCheck.error}`
        }, 400);
    }

    // 3. Rate-limiting check
    const ipRateKey = `rate:ip:${ip}`;
    const ipCheck = checkRateLimit(ipRateKey, now);

    let deviceCheck = { allowed: true, triggerBan: false };
    if (deviceId !== 'unknown') {
        const deviceRateKey = `rate:device:${deviceId}`;
        deviceCheck = checkRateLimit(deviceRateKey, now);
    }

    if (!ipCheck.allowed || !deviceCheck.allowed) {
        // Deduct 5 points
        const newScore = Math.max(0, trustState.score - 5);
        let newStatus = 'active';
        let softBanExpiresAt: number | null = null;

        if (newScore < 80) {
            newStatus = 'soft_ban';
            softBanExpiresAt = now + 3600;
        } else if (newScore < 90) {
            newStatus = 'quarantined';
        }

        await updateTrustState(c.env, ip, deviceId, licenseId, newScore, newStatus, softBanExpiresAt, trustState.isRegistered, now);

        if (newStatus === 'soft_ban') {
            // Also legacy ban the IP for safety
            await setCachedBan(c.env, ipBanKey, now + 3600);
            return c.json({
                error: "soft_ban",
                reason: "Temporary verification restriction active due to sustained rate violations.",
                unlocks_at: softBanExpiresAt
            }, 403);
        }

        return c.json({
            error: "rate_limit",
            reason: "Too many requests. Limit is 2 requests per 15 seconds."
        }, 429);
    }

    return null;
}

// Simple API Key Middleware for Admin Routes
app.use('/admin/*', async (c, next) => {
    const key = c.req.query('key');
    const configuredSecret = c.env.ADMIN_SECRET?.trim();
    if (!configuredSecret && !isLocalRequest(c)) {
        return c.text('Server misconfigured: ADMIN_SECRET is not set.', 500);
    }
    const expectedKey = configuredSecret || 'dev-secret';
    if (!key || key.trim() !== expectedKey) {
        return c.text('Unauthorized', 401);
    }
    await next();
});

app.get('/', (c) => c.text('Megnix AI Operational Platform Online'));

app.get('/api/version', (c) => {
    return c.json({
        latest: "0.1.0",
        minimum: "0.1.0",
        maintenance: false
    });
});

app.get('/health', (c) => {
    return c.json({ status: "ok" });
});

// ---------------------------------------------------------
// DASHBOARD UI ROUTE
// ---------------------------------------------------------
app.get('/admin/dashboard', (c) => {
    return c.html(dashboardHtml);
});

// ---------------------------------------------------------
// ADMIN ROUTES
// ---------------------------------------------------------

app.get('/admin/api/devices', async (c) => {
    const { results } = await c.env.DB.prepare("SELECT * FROM devices ORDER BY last_refresh DESC").all();
    return c.json({ devices: results });
});

app.get('/admin/api/licenses', async (c) => {
    const { results } = await c.env.DB.prepare("SELECT * FROM licenses ORDER BY created_at DESC").all();
    return c.json({ licenses: results });
});

app.post('/admin/api/device/:id/status', async (c) => {
    const id = c.req.param('id');
    const body = await c.req.json();
    const { status, ban_duration_hours, reason_code, admin_note } = body;

    const now = Math.floor(Date.now() / 1000);
    let expiresAt = null;

    if (status === 'soft_ban' && ban_duration_hours) {
        expiresAt = now + (ban_duration_hours * 3600);
    }

    // Determine corresponding trust score
    let score = 100;
    if (status === 'soft_ban') {
        score = 60;
    } else if (status === 'quarantined') {
        score = 85;
    } else if (status === 'hard_ban') {
        score = 0;
    }

    // Soft-state change including trust score setting
    await c.env.DB.prepare("UPDATE devices SET status = ?, soft_ban_expires_at = ?, trust_score = ? WHERE id = ?")
        .bind(status, expiresAt, score, id)
        .run();

    // Invalidate cached state
    const device: any = await c.env.DB.prepare("SELECT license_id FROM devices WHERE id = ?").bind(id).first();
    if (device) {
        await invalidateCachedDevice(c.env, id, device.license_id);
    }

    // Audit Log
    const adminId = "admin_dashboard";
    const ip = c.req.header('CF-Connecting-IP') || 'unknown';
    const logId = "AUDIT-" + Math.random().toString(36).substring(2, 10);

    await c.env.DB.prepare(
        "INSERT INTO audit_logs (id, admin_id, action, target_id, reason_code, admin_note, ip_hash, timestamp) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
    ).bind(logId, adminId, `change_status_${status}`, id, reason_code, admin_note, ip, now).run();

    return c.json({ success: true, new_status: status });
});

app.post('/admin/api/device/:id/transfer', async (c) => {
    const id = c.req.param('id');
    const body = await c.req.json();
    const { reason_code, admin_note } = body;

    const device: any = await c.env.DB.prepare("SELECT * FROM devices WHERE id = ?").bind(id).first();
    if (!device) return c.json({ error: "Device not found" }, 404);

    // Enforce Cooldown: Max 2 transfers allowed globally (for V1).
    if (device.transfer_count >= 2) {
        return c.json({ error: "Transfer limit reached. Manual unlock required." }, 403);
    }

    // Unbind device from the license (Revoke device)
    await c.env.DB.prepare("UPDATE devices SET status = 'revoked', transfer_count = transfer_count + 1 WHERE id = ?").bind(id).run();

    // Invalidate cached state
    await invalidateCachedDevice(c.env, id, device.license_id);

    // Log the operational event
    const now = Math.floor(Date.now() / 1000);
    const adminId = "admin_dashboard";
    const ip = c.req.header('CF-Connecting-IP') || 'unknown';

    await c.env.DB.prepare(
        "INSERT INTO operational_events (id, device_id, admin_id, event_type, reason, timestamp) VALUES (?, ?, ?, ?, ?, ?)"
    ).bind("EV-" + Math.random().toString(36), id, adminId, 'device_transfer', reason_code, now).run();

    // Audit Log
    await c.env.DB.prepare(
        "INSERT INTO audit_logs (id, admin_id, action, target_id, reason_code, admin_note, ip_hash, timestamp) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
    ).bind("AUDIT-" + Math.random().toString(36), adminId, 'transfer_device', id, reason_code, admin_note, ip, now).run();

    return c.json({ success: true, message: "Device unbound. License slot freed." });
});

app.get('/admin/api/settings', async (c) => {
    const { results } = await c.env.DB.prepare("SELECT * FROM global_settings").all();
    return c.json({ settings: results });
});

app.post('/admin/api/settings/toggle', async (c) => {
    const body = await c.req.json();
    const { key } = body;
    const setting: any = await c.env.DB.prepare("SELECT value FROM global_settings WHERE key = ?").bind(key).first();
    if (!setting) return c.json({ error: "Setting not found" }, 404);
    const newValue = setting.value === 'true' ? 'false' : 'true';
    await c.env.DB.prepare("UPDATE global_settings SET value = ? WHERE key = ?").bind(newValue, key).run();
    l1SettingsCache.delete(key); // Invalidate settings cache
    return c.json({ success: true, key, value: newValue });
});

app.post('/admin/generate', async (c) => {
    let tier = "LIFETIME";
    let max_devices = 1;
    try {
        const body = await c.req.json();
        if (body.tier) tier = body.tier;
        if (body.max_devices) max_devices = parseInt(body.max_devices);
    } catch (_) { }

    let middleSegment = "PRO";
    if (tier === "LIFETIME") {
        middleSegment = "LIFETIME";
    } else if (tier.includes("PRO")) {
        middleSegment = "PRO";
    } else {
        middleSegment = tier.substring(0, 3).toUpperCase();
    }

    const licenseId = "MEGNIX-" + middleSegment + "-" + Math.random().toString(36).substring(2, 10).toUpperCase();
    const now = Math.floor(Date.now() / 1000);

    await c.env.DB.prepare(
        "INSERT INTO licenses (id, tier, max_devices, created_at, status) VALUES (?, ?, ?, ?, ?)"
    ).bind(licenseId, tier, max_devices, now, 'active').run();

    return c.json({ license_key: licenseId });
});

app.post('/admin/api/license/:id/status', async (c) => {
    const id = c.req.param('id');
    const body = await c.req.json();
    const { status } = body;
    await c.env.DB.prepare("UPDATE licenses SET status = ? WHERE id = ?").bind(status, id).run();
    return c.json({ success: true, id, status });
});

app.post('/admin/api/license/:id/delete', async (c) => {
    const id = c.req.param('id');
    let reason = "License key and its bound devices deleted permanently.";
    try {
        const body = await c.req.json();
        if (body.reason) reason = body.reason;
    } catch (_) { }

    // Fetch license and device details for the audit log metadata before deletion
    const license: any = await c.env.DB.prepare("SELECT * FROM licenses WHERE id = ?").bind(id).first();
    const boundDevices: any = await c.env.DB.prepare("SELECT id, nickname, app_version FROM devices WHERE license_id = ?").bind(id).all();

    const tier = license ? license.tier : "Unknown";
    const created_at = license ? license.created_at : 0;
    const devicesList = boundDevices && boundDevices.results ? boundDevices.results : [];

    const meta = {
        reason: reason,
        tier: tier,
        created_at: created_at,
        devices: devicesList
    };
    const noteString = JSON.stringify(meta);

    // Query devices associated with this license to invalidate their cache
    const devices: any = await c.env.DB.prepare("SELECT id FROM devices WHERE license_id = ?").bind(id).all();
    if (devices && devices.results) {
        for (const device of devices.results) {
            await invalidateCachedDevice(c.env, device.id, id);
        }
    }

    // Use D1 batch to atomically clear events, devices, and then the license key itself
    await c.env.DB.batch([
        c.env.DB.prepare("DELETE FROM security_events WHERE device_id IN (SELECT id FROM devices WHERE license_id = ?)").bind(id),
        c.env.DB.prepare("DELETE FROM operational_events WHERE device_id IN (SELECT id FROM devices WHERE license_id = ?)").bind(id),
        c.env.DB.prepare("DELETE FROM devices WHERE license_id = ?").bind(id),
        c.env.DB.prepare("DELETE FROM licenses WHERE id = ?").bind(id)
    ]);

    const now = Math.floor(Date.now() / 1000);
    const logId = "AUDIT-" + Math.random().toString(36).substring(2, 10);
    await c.env.DB.prepare(
        "INSERT INTO audit_logs (id, admin_id, action, target_id, reason_code, admin_note, ip_hash, timestamp) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
    ).bind(logId, "admin_dashboard", "delete_license", id, "support_override", noteString, "unknown", now).run();

    return c.json({ success: true, message: "License key deleted permanently." });
});

app.post('/admin/api/device/:id/delete', async (c) => {
    const id = c.req.param('id');

    // Invalidate cached state
    const device: any = await c.env.DB.prepare("SELECT license_id FROM devices WHERE id = ?").bind(id).first();
    if (device) {
        await invalidateCachedDevice(c.env, id, device.license_id);
    }

    // Use D1 batch to clear security events, operational events, and the device itself
    await c.env.DB.batch([
        c.env.DB.prepare("DELETE FROM security_events WHERE device_id = ?").bind(id),
        c.env.DB.prepare("DELETE FROM operational_events WHERE device_id = ?").bind(id),
        c.env.DB.prepare("DELETE FROM devices WHERE id = ?").bind(id)
    ]);

    const now = Math.floor(Date.now() / 1000);
    const logId = "AUDIT-" + Math.random().toString(36).substring(2, 10);
    await c.env.DB.prepare(
        "INSERT INTO audit_logs (id, admin_id, action, target_id, reason_code, admin_note, ip_hash, timestamp) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
    ).bind(logId, "admin_dashboard", "delete_device", id, "support_override", "Device pruned manually from dashboard.", "unknown", now).run();

    return c.json({ success: true, message: "Device pruned successfully." });
});

app.get('/admin/api/licenses/deleted', async (c) => {
    const { results } = await c.env.DB.prepare(
        "SELECT * FROM audit_logs WHERE action = 'delete_license' ORDER BY timestamp DESC"
    ).all();

    const deletedLicenses = (results || []).map((row: any) => {
        let parsed = {
            reason: row.admin_note,
            tier: "Unknown",
            created_at: 0,
            devices: []
        };
        try {
            const data = JSON.parse(row.admin_note);
            if (data && typeof data === 'object') {
                parsed = {
                    reason: data.reason || row.admin_note,
                    tier: data.tier || "Unknown",
                    created_at: data.created_at || 0,
                    devices: data.devices || []
                };
            }
        } catch (_) { }

        return {
            license_id: row.target_id,
            deleted_at: row.timestamp,
            reason: parsed.reason,
            tier: parsed.tier,
            created_at: parsed.created_at,
            devices: parsed.devices
        };
    });

    return c.json({ deleted_licenses: deletedLicenses });
});

app.get('/admin/public-key', (c) => {
    const localDev = isLocalRequest(c);
    return c.json({
        hex: getPublicKeyHex(c.env.PRIVATE_KEY, localDev),
        rust_array: getPublicKeyArray(c.env.PRIVATE_KEY, localDev)
    });
});

// ---------------------------------------------------------
// CLIENT ROUTES (RUST APP)
// ---------------------------------------------------------

app.post('/api/license/activate', async (c) => {
    const body = await c.req.json();

    // Enforce rate limits and security checks
    const securityCheck = await enforceSecurityRules(c, body);
    if (securityCheck) return securityCheck;

    const { license_key, device_id, nickname = 'Unknown', app_version = 'v0' } = body;

    if (!license_key || !device_id) {
        return c.json({ error: "Missing license_key or device_id" }, 400);
    }

    // Emergency Control Check
    const pauseSetting: any = await c.env.DB.prepare("SELECT value FROM global_settings WHERE key = 'pause_activations'").first();
    if (pauseSetting && pauseSetting.value === 'true') {
        return c.json({ error: "Activations are temporarily paused by the administrator." }, 503);
    }

    const license: any = await c.env.DB.prepare("SELECT * FROM licenses WHERE id = ?").bind(license_key).first();
    if (!license || license.status !== 'active') {
        return c.json({ error: "Invalid or inactive license key" }, 403);
    }

    const licenseBoundDevice: any = await c.env.DB.prepare("SELECT * FROM devices WHERE license_id = ?").bind(license_key).first();

    if (licenseBoundDevice && licenseBoundDevice.hw_fingerprint !== device_id) {
        return c.json({ error: "License already bound to another device. Please use the device transfer feature." }, 403);
    }

    const existingDevice: any = await c.env.DB.prepare("SELECT * FROM devices WHERE id = ?").bind(device_id).first();

    const now = Math.floor(Date.now() / 1000);

    const status = existingDevice ? existingDevice.status : 'active';
    const trustScore = existingDevice ? (existingDevice.trust_score !== undefined ? existingDevice.trust_score : 100) : 100;
    const softBanExpiresAt = existingDevice ? existingDevice.soft_ban_expires_at : null;

    if (!existingDevice) {
        await c.env.DB.prepare(
            "INSERT INTO devices (id, license_id, hw_fingerprint, nickname, app_version, last_refresh, trust_score, status) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
        ).bind(device_id, license_key, device_id, nickname, app_version, now, 100, 'active').run();

        // Log Operational Event
        await c.env.DB.prepare("INSERT INTO operational_events (id, device_id, admin_id, event_type, reason, timestamp) VALUES (?, ?, ?, ?, ?, ?)")
            .bind("EV-" + Math.random().toString(36), device_id, 'system', 'activation', 'initial_activation', now).run();
    } else {
        // Evict old license cache mapping before updating
        if (existingDevice.license_id !== license_key) {
            await invalidateCachedDevice(c.env, device_id, existingDevice.license_id);
        }
        await c.env.DB.prepare("UPDATE devices SET license_id = ?, last_refresh = ?, nickname = ?, app_version = ? WHERE id = ?")
            .bind(license_key, now, nickname, app_version, device_id).run();
    }

    const expiresAt = now + (90 * 24 * 60 * 60);
    const payload = { license_id: license_key, device_id, issued_at: now, expires_at: expiresAt };

    // Cache the device status immediately to avoid database queries on subsequent refreshes
    const cacheKey = `device:${device_id}:${license_key}`;
    await setCachedDevice(c.env, cacheKey, {
        id: device_id,
        license_id: license_key,
        status: status,
        trust_score: trustScore,
        soft_ban_expires_at: softBanExpiresAt,
        last_refresh: now
    });

    const signedToken = await signToken(payload, c.env.PRIVATE_KEY, isLocalRequest(c));
    return new Response(signedToken, {
        headers: {
            "Content-Type": "text/plain",
            "X-Device-Status": status
        }
    });
});

app.post('/api/license/refresh', async (c) => {
    const body = await c.req.json();

    // Enforce rate limits and security checks
    const securityCheck = await enforceSecurityRules(c, body);
    if (securityCheck) return securityCheck;

    const { license_id, device_id, nickname = 'Unknown', app_version = 'v0' } = body;

    if (!license_id || !device_id) {
        return c.json({ error: "Missing license_id or device_id" }, 400);
    }

    // Emergency Control Check via cached settings
    const disableRefreshes = await getGlobalSettingCached(c.env, 'disable_refreshes');
    if (disableRefreshes === 'true') {
        return c.json({ error: "Refreshes disabled globally. Tokens will remain frozen." }, 503);
    }

    const now = Math.floor(Date.now() / 1000);
    const cacheKey = `device:${device_id}:${license_id}`;

    // Attempt cache read
    let cachedDevice = await getCachedDevice(c.env, cacheKey);

    if (!cachedDevice) {
        // Cache miss: query the SQLite database
        const device: any = await c.env.DB.prepare("SELECT * FROM devices WHERE id = ? AND license_id = ?").bind(device_id, license_id).first();
        if (!device) return c.json({ error: "Unrecognized device identity" }, 403);

        cachedDevice = {
            id: device.id,
            license_id: device.license_id,
            status: device.status,
            trust_score: device.trust_score !== undefined ? device.trust_score : 100,
            soft_ban_expires_at: device.soft_ban_expires_at,
            last_refresh: device.last_refresh
        };

        // Cache the parsed device state
        await setCachedDevice(c.env, cacheKey, cachedDevice);
    }

    // Fine-grained Status Checks
    if (cachedDevice.status === 'hard_ban') {
        return c.json({ error: "hard_ban", reason: "Device permanently banned due to severe abuse." }, 403);
    }

    if (cachedDevice.status === 'soft_ban') {
        if (cachedDevice.soft_ban_expires_at && now < cachedDevice.soft_ban_expires_at) {
            return c.json({
                error: "soft_ban",
                reason: "Temporary verification restriction active.",
                unlocks_at: cachedDevice.soft_ban_expires_at
            }, 403);
        } else {
            // Ban expired. Auto-heal: update DB and cache immediately
            await c.env.DB.prepare("UPDATE devices SET status = 'active', trust_score = 100, soft_ban_expires_at = NULL WHERE id = ?").bind(device_id).run();
            cachedDevice.status = 'active';
            cachedDevice.trust_score = 100;
            cachedDevice.soft_ban_expires_at = null;
            await setCachedDevice(c.env, cacheKey, cachedDevice);
        }
    }

    // Write-throttling logic: Only update SQL database last_refresh once every 15 minutes (900s)
    if (now - cachedDevice.last_refresh > 900) {
        // Recover trust score if it is less than 100
        let newScore = cachedDevice.trust_score !== undefined ? cachedDevice.trust_score : 100;
        let newStatus = cachedDevice.status || 'active';
        if (newScore < 100) {
            newScore = Math.min(100, newScore + 5);
            if (newScore >= 90 && newStatus === 'quarantined') {
                newStatus = 'active';
            }
        }

        const finalScore = newScore;
        const finalStatus = newStatus;

        c.executionCtx.waitUntil((async () => {
            await c.env.DB.prepare("UPDATE devices SET last_refresh = ?, nickname = ?, app_version = ?, trust_score = ?, status = ? WHERE id = ?")
                .bind(now, nickname, app_version, finalScore, finalStatus, device_id)
                .run();

            // Sync cache with latest timestamp
            cachedDevice.last_refresh = now;
            cachedDevice.trust_score = finalScore;
            cachedDevice.status = finalStatus;
            await setCachedDevice(c.env, cacheKey, cachedDevice);
            console.log(`[DB Write Throttled] Updated last_refresh, trust_score (${finalScore}), status (${finalStatus}) in DB for device: ${device_id}`);
        })());
    }

    const expiresAt = now + (90 * 24 * 60 * 60);
    const payload = { license_id, device_id, issued_at: now, expires_at: expiresAt };

    const signedToken = await signToken(payload, c.env.PRIVATE_KEY, isLocalRequest(c));
    return new Response(signedToken, {
        headers: {
            "Content-Type": "text/plain",
            "X-Device-Status": cachedDevice.status || "active"
        }
    });
});

export default app;
