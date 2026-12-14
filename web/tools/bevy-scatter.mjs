// Fetch the CC0 scenery glTFs and the files referenced by each glTF.
import { mkdir, rename, stat, writeFile } from 'node:fs/promises';
import { dirname, join, resolve, sep } from 'node:path';

const [output] = process.argv.slice(2);
if (!output || process.argv.length !== 3) {
  console.error('Usage: node web/tools/bevy-scatter.mjs ASSET_DIRECTORY');
  process.exit(1);
}

const assets = ['boulder_01', 'rock_moss_set_01', 'fern_02', 'tree_stump_01'];
const root = join(resolve(output), 'scenery');
await mkdir(root, { recursive: true });

async function fetchFile(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${response.status} ${url}`);
  return response;
}

async function download(entry, directory, name) {
  const path = resolve(directory, name);
  if (!path.startsWith(`${directory}${sep}`)) {
    throw new Error(`Invalid asset path ${name}`);
  }
  const cached = await stat(path).catch(() => undefined);
  if (cached?.isFile() && cached.size === entry.size) return;
  await mkdir(dirname(path), { recursive: true });
  const bytes = Buffer.from(await (await fetchFile(entry.url)).arrayBuffer());
  if (bytes.length !== entry.size) throw new Error(`Unexpected size for ${entry.url}`);
  await writeFile(`${path}.part`, bytes);
  await rename(`${path}.part`, path);
}

for (const asset of assets) {
  const available = await (await fetchFile(`https://api.polyhaven.com/files/${asset}`)).json();
  const gltf = available.gltf['1k'].gltf;
  const directory = join(root, asset);
  await Promise.all(Object.entries(gltf.include).map(([name, entry]) => download(entry, directory, name)));
  await download(gltf, directory, 'model.gltf');
  console.log(`Prepared ${asset}`);
}

await writeFile(join(root, 'SOURCES.txt'), [
  'Ground scatter models by Poly Haven (CC0).',
  ...assets.map(asset => `https://polyhaven.com/a/${asset}`),
  '',
].join('\n'));
