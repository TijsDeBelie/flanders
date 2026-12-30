// Checks downloaded packages of a full release: that latest.json is signed with the update key and is of this version,
// and that every package is there and is the one in the manifest.
//
// Usage: node tools/release/bevy-release-verify.mjs VERSION DIRECTORY
//   DIRECTORY holds latest.json, latest.json.sig and the packages.
//   FLANDERS_UPDATE_PUBLIC_KEY: the public half of the update key (base64url).
import { createHash, createPublicKey, verify } from 'node:crypto';
import { readFile } from 'node:fs/promises';
import { basename, join } from 'node:path';

const SIGNED_PREFIX = 'flanders-native-update-v1\n';
const [wanted, directory, ...extra] = process.argv.slice(2);
const x = process.env.FLANDERS_UPDATE_PUBLIC_KEY?.trim();
if (!wanted || !directory || extra.length || !x) {
  throw new Error('Usage: FLANDERS_UPDATE_PUBLIC_KEY=... node tools/release/bevy-release-verify.mjs VERSION DIRECTORY');
}
const bytes = await readFile(join(directory, 'latest.json'));
const signature = Buffer.from((await readFile(join(directory, 'latest.json.sig'), 'utf8')).trim(), 'base64url');
const key = createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x }, format: 'jwk' });
if (!verify(null, Buffer.concat([Buffer.from(SIGNED_PREFIX), bytes]), key, signature)) {
  throw new Error('The release manifest is not signed with the update key.');
}
const { version, packages } = JSON.parse(bytes.toString());
if (version !== wanted) throw new Error(`The manifest is of ${version}, not of ${wanted}.`);
for (const platform of ['windows-x86_64', 'linux-x86_64', 'macos-aarch64']) {
  const entry = packages[platform];
  if (!entry || basename(entry.file) !== `flanders-${platform}.tar.gz`) throw new Error(`No package for ${platform}.`);
  const digest = createHash('sha256').update(await readFile(join(directory, basename(entry.file)))).digest('hex');
  if (digest !== entry.sha256) throw new Error(`${entry.file} is not the one in the manifest.`);
}
console.log(`The packages of ${version} are the signed ones.`);
