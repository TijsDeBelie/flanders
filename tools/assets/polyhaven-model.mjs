import { mkdir, rename, stat, writeFile } from 'node:fs/promises';
import { dirname, resolve, sep } from 'node:path';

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

export async function downloadPolyHavenModel(asset, directory) {
  const available = await (await fetchFile(`https://api.polyhaven.com/files/${asset}`)).json();
  const gltf = available.gltf['1k'].gltf;
  await Promise.all(Object.entries(gltf.include).map(([name, entry]) => download(entry, directory, name)));
  await download(gltf, directory, 'model.gltf');
}
