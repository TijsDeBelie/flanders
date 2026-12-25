// Writes and signs the manifest of a native release (latest.json and latest.json.sig).
//
// Usage: node tools/release/bevy-release-manifest.mjs VERSION PACKAGE_DIRECTORY
//   FLANDERS_UPDATE_KEY: the Ed25519 private key (PKCS#8 PEM) that signs updates.
//
// Every package in the directory is named flanders-<platform>.tar.gz; the game picks the one
// for its own platform (std::env::consts OS-ARCH) and checks it against the SHA-256 here.
// The signature covers SIGNED_PREFIX + the manifest's bytes (update.rs).
import { createHash, createPrivateKey, sign } from 'node:crypto';
import { readdir, readFile, stat, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const SIGNED_PREFIX = 'flanders-native-update-v1\n';
const [version, directory, ...extra] = process.argv.slice(2);
if (!version || !directory || extra.length || !/^\d+(\.\d+){1,3}(-rc\.\d+)?$/.test(version)) {
  console.error('Usage: node tools/release/bevy-release-manifest.mjs VERSION PACKAGE_DIRECTORY');
  process.exit(1);
}
const pem = process.env.FLANDERS_UPDATE_KEY;
if (!pem) {
  console.error('Set FLANDERS_UPDATE_KEY to the update signing key.');
  process.exit(1);
}
const key = createPrivateKey(pem);
const packages = {};
for (const file of (await readdir(directory)).sort()) {
  const match = /^flanders-(.+)\.tar\.gz$/.exec(file);
  if (!match) continue;
  const bytes = await readFile(join(directory, file));
  packages[match[1]] = {
    file,
    sha256: createHash('sha256').update(bytes).digest('hex'),
    size: (await stat(join(directory, file))).size,
  };
}
if (!Object.keys(packages).length) throw new Error(`No flanders-*.tar.gz packages in ${directory}`);
const manifest = Buffer.from(JSON.stringify({ version, packages }, null, 2) + '\n');
const signature = sign(null, Buffer.concat([Buffer.from(SIGNED_PREFIX), manifest]), key).toString('base64url');
await writeFile(join(directory, 'latest.json'), manifest);
await writeFile(join(directory, 'latest.json.sig'), signature + '\n');
console.log(manifest.toString());
