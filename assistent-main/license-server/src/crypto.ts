import { ed25519 } from '@noble/curves/ed25519';

// Deterministic development keypair used ONLY on localhost/127.0.0.1 when PRIVATE_KEY is unset.
// Production deployments MUST configure PRIVATE_KEY via `wrangler secret put PRIVATE_KEY`.
const DEV_PRIVATE_KEY = new Uint8Array(32).fill(1);

function hexToBytes(hex: string): Uint8Array {
    const clean = hex.trim();
    if (!/^[0-9a-fA-F]{64}$/.test(clean)) {
        throw new Error('PRIVATE_KEY must be a 64-character hex-encoded 32-byte Ed25519 private key.');
    }
    const bytes = new Uint8Array(32);
    for (let i = 0; i < 32; i++) {
        bytes[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
    }
    return bytes;
}

function bytesToHex(bytes: Uint8Array): string {
    return Array.from(bytes)
        .map((b) => b.toString(16).padStart(2, '0'))
        .join('');
}

function resolvePrivateKey(privateKeyHex?: string, isLocalDev = false): Uint8Array {
    if (privateKeyHex && privateKeyHex.trim().length > 0) {
        return hexToBytes(privateKeyHex);
    }
    if (isLocalDev) {
        return DEV_PRIVATE_KEY;
    }
    throw new Error('PRIVATE_KEY secret is not configured. Run `wrangler secret put PRIVATE_KEY` before deploying.');
}

export async function signToken(
    payload: object,
    privateKeyHex?: string,
    isLocalDev = false
): Promise<string> {
    const privKey = resolvePrivateKey(privateKeyHex, isLocalDev);
    const payloadStr = JSON.stringify(payload);
    const msgBytes = new TextEncoder().encode(payloadStr);

    // Sign using Ed25519
    const signature = ed25519.sign(msgBytes, privKey);

    // Convert signature bytes to base64
    const signatureB64 = btoa(String.fromCharCode(...signature));

    const signedToken = {
        payload,
        signature_b64: signatureB64
    };

    return JSON.stringify(signedToken);
}

export function getPublicKeyHex(privateKeyHex?: string, isLocalDev = false): string {
    const privKey = resolvePrivateKey(privateKeyHex, isLocalDev);
    return bytesToHex(ed25519.getPublicKey(privKey));
}

// Helper to print the matching public key byte array for Rust
export function getPublicKeyArray(privateKeyHex?: string, isLocalDev = false): string {
    const privKey = resolvePrivateKey(privateKeyHex, isLocalDev);
    const pubKey = ed25519.getPublicKey(privKey);
    return `[${Array.from(pubKey).join(', ')}]`;
}
