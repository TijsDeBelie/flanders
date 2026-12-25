// Prepares every file of the asset pack to be published on its own, so a game that already has a pack only
// downloads the files that changed (crates/flanders-bevy/src/asset_pack.rs).
//
// Usage: node tools/release/bevy-assets-files.mjs ASSETS_DIRECTORY OUTPUT_DIRECTORY
//   writes OUTPUT_DIRECTORY/<sha256 of the file>.gz for each file, and the list of them as
//   OUTPUT_DIRECTORY/files-<sha256 of the list>.json. The manifest names that list (bevy-assets-manifest.mjs),
//   so its signature covers every file.
import { createHash } from 'node:crypto';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { join, relative, sep } from 'node:path';
import { promisify } from 'node:util';
import { gzip } from 'node:zlib';

const [assets, output, ...extra] = process.argv.slice(2);
if (!assets || !output || extra.length) {
  console.error('Usage: node tools/release/bevy-assets-files.mjs ASSETS_DIRECTORY OUTPUT_DIRECTORY');
  process.exit(1);
}
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');
const pack = promisify(gzip);
await mkdir(output, { recursive: true });
const entries = (await readdir(assets, { recursive: true, withFileTypes: true })).filter((entry) => entry.isFile());
const files = [];
for (const entry of entries) {
  const path = join(entry.parentPath, entry.name);
  const bytes = await readFile(path);
  const sha256 = digest(bytes);
  const packed = await pack(bytes);
  await writeFile(join(output, `${sha256}.gz`), packed);
  files.push({ path: relative(assets, path).split(sep).join('/'), sha256, size: bytes.length, packed: packed.length });
}
if (!files.length) {
  console.error(`No files in ${assets}.`);
  process.exit(1);
}
files.sort((a, b) => (a.path < b.path ? -1 : 1));
const list = Buffer.from(JSON.stringify({ files }) + '\n');
await writeFile(join(output, `files-${digest(list)}.json`), list);
const total = files.reduce((sum, file) => sum + file.packed, 0);
console.log(`${files.length} files, ${(total / 1e6).toFixed(0)} MB packed`);
