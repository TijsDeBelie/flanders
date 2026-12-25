// Checks a downloaded asset pack: that its manifest is signed with the update key, and that the archive is the one
// in the manifest. Prints the stamp a packaged game keeps beside its assets (asset_pack.rs `STAMP`).
//
// Usage: node tools/release/bevy-assets-verify.mjs DIRECTORY
//   DIRECTORY holds flanders-assets.tar.gz, assets.json and assets.json.sig.
//   FLANDERS_UPDATE_PUBLIC_KEY: the public half of the update key (base64url).
import { createHash, createPublicKey, verify } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { pipeline } from 'node:stream/promises';

const SIGNED_PREFIX = 'flanders-assets-v1\n';
const fail = (why) => {
  console.error(why);
  process.exit(1);
};
const [directory, ...extra] = process.argv.slice(2);
if (!directory || extra.length) fail('Usage: node tools/release/bevy-assets-verify.mjs DIRECTORY');
const x = process.env.FLANDERS_UPDATE_PUBLIC_KEY?.trim();
if (!x) fail('Set FLANDERS_UPDATE_PUBLIC_KEY to the public half of the update key.');
const manifest = await readFile(join(directory, 'assets.json'));
const signature = Buffer.from((await readFile(join(directory, 'assets.json.sig'), 'utf8')).trim(), 'base64url');
const key = createPublicKey({ key: { kty: 'OKP', crv: 'Ed25519', x }, format: 'jwk' });
if (!verify(null, Buffer.concat([Buffer.from(SIGNED_PREFIX), manifest]), key, signature)) {
  fail('The asset manifest is not signed with the update key.');
}
const { sha256, version } = JSON.parse(manifest.toString());
const hash = createHash('sha256');
await pipeline(createReadStream(join(directory, 'flanders-assets.tar.gz')), hash);
if (hash.digest('hex') !== sha256 || !Number.isSafeInteger(version)) {
  fail('The asset pack is not the one in its manifest. When it is just being published, run this again.');
}
process.stdout.write(`${sha256}\n${version}\nsigned\n`);
