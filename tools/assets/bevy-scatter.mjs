// Fetch the CC0 scenery glTFs and the files referenced by each glTF.
import { mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { downloadPolyHavenModel } from './polyhaven-model.mjs';

const [output] = process.argv.slice(2);
if (!output || process.argv.length !== 3) {
  console.error('Usage: node tools/assets/bevy-scatter.mjs ASSET_DIRECTORY');
  process.exit(1);
}

// Ground scatter, then the dressing props that stand round stores, markets and workshops (props.rs).
const assets = [
  'boulder_01', 'rock_moss_set_01', 'fern_02', 'tree_stump_01',
  'shrub_02', 'shrub_03', 'dry_branches_medium_01', 'dandelion_01', 'shrub_01', 'stone_01',
  'wooden_crate_01', 'wooden_crate_02', 'wooden_barrels_01', 'wine_barrel_01', 'wooden_bucket_01', 'wicker_basket_01',
];
const root = join(resolve(output), 'scenery');
await mkdir(root, { recursive: true });

for (const asset of assets) {
  await downloadPolyHavenModel(asset, join(root, asset));
  console.log(`Prepared ${asset}`);
}

await writeFile(join(root, 'SOURCES.txt'), [
  'Scatter and prop models by Poly Haven (CC0).',
  ...assets.map(asset => `https://polyhaven.com/a/${asset}`),
  '',
].join('\n'));
