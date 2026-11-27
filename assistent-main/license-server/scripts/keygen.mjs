import { randomBytes } from 'node:crypto';
import { ed25519 } from '@noble/curves/ed25519';

const priv = randomBytes(32);
const pub = ed25519.getPublicKey(priv);

const toHex = (bytes) => Array.from(bytes).map((b) => b.toString(16).padStart(2, '0')).join('');

console.log('Generated Ed25519 Licensing Keypair:');
console.log('');
console.log(`PRIVATE_KEY=${toHex(priv)}`);
console.log(`MEGNIX_LICENSE_PUBLIC_KEY=${toHex(pub)}`);
console.log(`RUST_PUBLIC_KEY_ARRAY=[${Array.from(pub).join(', ')}]`);
console.log('');
console.log('Next steps:');
console.log('  1. Put PRIVATE_KEY in license-server/.dev.vars (local) or run: npx wrangler secret put PRIVATE_KEY');
console.log('  2. Set MEGNIX_LICENSE_PUBLIC_KEY in assistent-main/megnix_ai/src-tauri/.env (or build environment)');
