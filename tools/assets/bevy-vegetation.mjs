import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { downloadPolyHavenModel } from './polyhaven-model.mjs';

const [output, cache] = process.argv.slice(2);
if (!output || process.argv.length > 4) {
  console.error('Usage: node tools/assets/bevy-vegetation.mjs ASSET_DIRECTORY [SOURCE_CACHE]');
  process.exit(1);
}
const trees = ['fir_sapling', 'pine_sapling_small'];
const destination = join(resolve(output), 'vegetation');
const sources = cache ? resolve(cache) : await mkdtemp(join(tmpdir(), 'flanders-trees-'));
try {
  await mkdir(destination, { recursive: true });
  await Promise.all(trees.map(asset => downloadPolyHavenModel(asset, join(sources, asset))));
  execFileSync(process.env.BLENDER ?? 'blender', [
    '--background', '--factory-startup', '--python-exit-code', '1',
    '--python', fileURLToPath(new URL('./bake-vegetation.py', import.meta.url)), '--',
    sources, join(destination, 'trees.glb'),
  ], { stdio: 'inherit' });
  await writeFile(join(destination, 'SOURCES.txt'), [
    'Oak, beech, birch and willow are original Flanders geometry.',
    ...trees.map(asset => `Poly Haven conifer scan (CC0): https://polyhaven.com/a/${asset}`),
    '',
  ].join('\n'));
} finally {
  if (!cache) await rm(sources, { recursive: true, force: true });
}
