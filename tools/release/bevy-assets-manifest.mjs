// Writes and signs the manifest of the asset pack (assets.json and assets.json.sig).
//
// Usage: node tools/release/bevy-assets-manifest.mjs ARCHIVE OUTPUT_DIRECTORY
//   FLANDERS_UPDATE_KEY: the Ed25519 private key (PKCS#8 PEM) that also signs game updates.
//
// The game checks the signature with its embedded public key before it replaces an installed
// pack, and takes the expected SHA-256 only from this manifest. The signature covers
// SIGNED_PREFIX + the manifest's bytes (asset_pack.rs), a prefix no other signed file uses.
import { createHash, createPrivateKey, sign } from 'node:crypto';
import { readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const SIGNED_PREFIX = 'flanders-assets-v1\n';
const [archive, directory, ...extra] = process.argv.slice(2);
if (!archive || !directory || extra.length) {
  console.error('Usage: node tools/release/bevy-assets-manifest.mjs ARCHIVE OUTPUT_DIRECTORY');
  process.exit(1);
}
const pem = process.env.FLANDERS_UPDATE_KEY;
if (!pem) {
  console.error('Set FLANDERS_UPDATE_KEY to the update signing key.');
  process.exit(1);
}
// One scale only: the workflow run number, which grows with every publish. No fallback to
// another scale, which could move the version backwards past what games already hold.
// The offset keeps it above any timestamp (seconds since 1970) an earlier signer may have used.
const run = Number(process.env.ASSETS_VERSION);
const version = 2_000_000_000 + run;
if (!Number.isSafeInteger(run) || run <= 0) {
  console.error('Set ASSETS_VERSION to the positive workflow run number.');
  process.exit(1);
}
const bytes = await readFile(archive);
const manifest = Buffer.from(
  JSON.stringify({ sha256: createHash('sha256').update(bytes).digest('hex'), size: bytes.length, version }, null, 2) + '\n',
);
const signature = sign(null, Buffer.concat([Buffer.from(SIGNED_PREFIX), manifest]), createPrivateKey(pem)).toString('base64url');
await writeFile(join(directory, 'assets.json'), manifest);
await writeFile(join(directory, 'assets.json.sig'), signature + '\n');
console.log(manifest.toString());
