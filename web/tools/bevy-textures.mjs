// Downloads the CC0 photo-scanned PBR texture sets that the native game's High
// and Ultra presets lay over the painted building textures and the ground, and
// use for the villagers' and soldiers' clothes, leather and iron.
//
// Usage: node web/tools/bevy-textures.mjs ASSET_DIRECTORY [1k|2k|4k] [BUILDING_MAP_SIZE]
//
// Every set comes from Poly Haven (https://polyhaven.com), whose textures are
// CC0: free to use, change and ship without attribution. The game still lists
// them in assets/textures/SOURCES.txt. Each set is three JPEG maps: the
// albedo, an OpenGL normal map and the packed AO/roughness/metal ("arm") map,
// whose channels match glTF's occlusion and metallic-roughness layout.
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/** Painted texture name (from web/src/render/painted.ts) → Poly Haven asset. */
export const TEXTURE_SETS = {
  stone: 'stone_wall',
  darkstone: 'castle_wall_slates',
  brick: 'brick_wall_02',
  cobble: 'cobblestone_floor_01',
  wood: 'brown_planks_03',
  darkwood: 'dark_wooden_planks',
  thatch: 'thatch_roof_angled',
  tile: 'clay_roof_tiles_02',
  slate: 'roof_slates_02',
  plaster: 'plastered_wall',
  mud: 'clay_plaster',
  // The ground: grass, bare earth and rock, blended by the terrain's own colours.
  'ground-grass': 'sparse_grass',
  'ground-earth': 'brown_mud_02',
  'ground-rock': 'rock_ground',
  'ground-mud': 'mud_forest',
  'ground-sand': 'coast_sand_01',
  'ground-gravel': 'rocky_trail',
  'ground-snow': 'snow_02',
  // Villagers and soldiers (figure.rs): their clothes, hose, leather and iron.
  'figure-linen': 'rough_linen',
  'figure-wool': 'caban',
  'figure-leather': 'brown_leather',
  'figure-iron': 'metal_plate',
};

const MAPS = { albedo: 'Diffuse', normal: 'nor_gl', arm: 'arm' };

const [output, commonSize = '2k', buildingSize = commonSize, ...extra] = process.argv.slice(2);
const sizes = ['1k', '2k', '4k'];
if (!output || !sizes.includes(commonSize) || !sizes.includes(buildingSize) || extra.length) {
  console.error('Usage: node web/tools/bevy-textures.mjs ASSET_DIRECTORY [1k|2k|4k] [BUILDING_MAP_SIZE]');
  process.exit(1);
}

async function download(url, file) {
  for (let attempt = 1; ; attempt++) {
    try {
      const response = await fetch(url);
      if (!response.ok) throw new Error(`${response.status} ${response.statusText}`);
      const temporary = `${file}.part`;
      await writeFile(temporary, Buffer.from(await response.arrayBuffer()));
      await rename(temporary, file);
      return;
    } catch (error) {
      if (attempt >= 4) throw new Error(`Could not download ${url}: ${error.message}`);
      await new Promise(resolve => setTimeout(resolve, 1000 * 2 ** attempt));
    }
  }
}

const root = join(output, 'textures');
await mkdir(root, { recursive: true });
const sources = [
  'High-resolution textures for the native game\'s High and Ultra presets.',
  'All are from Poly Haven (https://polyhaven.com) and are CC0 (public domain).',
  '',
];
for (const [name, asset] of Object.entries(TEXTURE_SETS)) {
  const files = await (await fetch(`https://api.polyhaven.com/files/${asset}`)).json();
  const building = !name.startsWith('ground-') && !name.startsWith('figure-');
  const size = building ? buildingSize : commonSize;
  const directory = join(root, name);
  await mkdir(directory, { recursive: true });
  const stamp = join(directory, 'source.txt');
  const wanted = `${asset} ${size}`;
  const existing = await readFile(stamp, 'utf8').catch(() => '');
  if (existing.trim() !== wanted) {
    for (const [map, key] of Object.entries(MAPS)) {
      const entry = files[key]?.[size]?.jpg;
      if (!entry) throw new Error(`Poly Haven has no ${size} ${key} map for ${asset}`);
      await download(entry.url, join(directory, `${map}.jpg`));
    }
    await writeFile(stamp, `${wanted}\n`);
    console.log(`Downloaded ${asset} (${size}) as ${name}`);
  }
  const needsDepth = ['stone', 'darkstone', 'brick', 'cobble', 'tile', 'slate', 'thatch'].includes(name);
  const height = files.Displacement?.[building ? '1k' : size]?.jpg;
  if ((name.startsWith('ground-') || needsDepth) && height) {
    const file = join(directory, 'height.jpg');
    const available = existing.trim() === wanted && await readFile(file).then(() => true, () => false);
    if (!available) await download(height.url, file);
  }
  sources.push(`${name}: https://polyhaven.com/a/${asset} (${size})`);
}
await writeFile(join(root, 'SOURCES.txt'), `${sources.join('\n')}\n`);
console.log(`Texture sets are in ${root}`);
