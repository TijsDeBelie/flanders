// Makes the key pair that signs native updates.
//
// Usage: node tools/release/bevy-update-key.mjs PRIVATE_KEY_FILE
// Writes the private key (keep it secret: store it as the repository's FLANDERS_UPDATE_KEY
// Actions secret, then delete the file or keep it somewhere safe) and prints the public key.
// Release builds derive the public key from the secret themselves; the printed one is for
// your records.
import { generateKeyPairSync } from 'node:crypto';
import { writeFile } from 'node:fs/promises';

const [file, ...extra] = process.argv.slice(2);
if (!file || extra.length) {
  console.error('Usage: node tools/release/bevy-update-key.mjs PRIVATE_KEY_FILE');
  process.exit(1);
}
const { privateKey, publicKey } = generateKeyPairSync('ed25519');
await writeFile(file, privateKey.export({ type: 'pkcs8', format: 'pem' }), { flag: 'wx', mode: 0o600 });
console.log(`Private key written to ${file}`);
console.log(`Public key: ${publicKey.export({ format: 'jwk' }).x}`);
