import * as THREE from 'three';
import { GLTFExporter } from 'three/addons/exporters/GLTFExporter.js';
import { mergeVertices } from 'three/addons/utils/BufferGeometryUtils.js';
import init, { World, catalog, world_restore } from '../src/wasm/game_core.js';
import { buildModel, setCharred } from '../src/render/buildings';
import { moatSurface } from '../src/render/moatwater';
import { Paths } from '../src/render/paths';
import { ROAD_MATERIALS, roadPixels } from '../src/render/roadlook';
import { Spans } from '../src/render/spans';
import { Walls } from '../src/render/walls';
import type { Terrain } from '../src/render/terrain';
import { wallTowers } from '../src/render/wallgraph';

const TERRAIN_HALF = 520;
const STEP = 2;
const GRID = 2 * TERRAIN_HALF / STEP + 1;
const WALL_OR_GROUND = new Set([2, 21, 22, 24, 32, 33, 34, 37, 38]);

function snapshotId(bytes: Uint8Array): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of bytes) hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
  return hash.toString(16).padStart(16, '0');
}

function terrainFor(world: World): Terrain {
  const x0 = world.origin_x() - TERRAIN_HALF, z0 = world.origin_y() - TERRAIN_HALF;
  const h = world.terrain_region(x0, z0, GRID, GRID, STEP);
  const heightAt = (x: number, z: number) => {
    const sx = (x - x0) / STEP, sz = (z - z0) / STEP;
    const i = Math.floor(sx), j = Math.floor(sz);
    if (i < 0 || j < 0 || i + 1 >= GRID || j + 1 >= GRID) return world.height_at(x, z);
    const fx = sx - i, fz = sz - j, base = j * GRID + i;
    const near = THREE.MathUtils.lerp(h[base], h[base + 1], fx);
    const far = THREE.MathUtils.lerp(h[base + GRID], h[base + GRID + 1], fx);
    return THREE.MathUtils.lerp(near, far, fz);
  };
  // The models only read height samples and a key for their one-pass road cache.
  return { heightAt, heightsHash: () => 0 } as unknown as Terrain;
}

/** glTF's normal-map conversion reads from a canvas. Preserve the game's original RGBA bytes. */
function prepareMaterials(root: THREE.Object3D) {
  const textures = new Map<THREE.Texture, THREE.Texture>();
  const materials = new Map<THREE.Material, THREE.Material>();
  const convert = (material: THREE.Material) => {
    if (!(material instanceof THREE.MeshStandardMaterial) || !(material.normalMap instanceof THREE.DataTexture)) return material;
    const ready = materials.get(material);
    if (ready) return ready;
    const normal = material.normalMap;
    let texture = textures.get(normal);
    if (!texture) {
      const { width, height, data } = normal.image;
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      if (!(data instanceof Uint8Array)) throw new Error('Expected an RGBA8 normal map');
      canvas.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(data), width, height), 0, 0);
      texture = new THREE.Texture().copy(normal);
      texture.source = new THREE.Source(canvas);
      textures.set(normal, texture);
    }
    const copy = material.clone();
    copy.normalMap = texture;
    materials.set(material, copy);
    return copy;
  };
  root.traverse(node => {
    if (node instanceof THREE.Mesh) node.material = Array.isArray(node.material) ? node.material.map(convert) : convert(node.material);
  });
}

/** Use the original paving images with fixed material layers in the glTF. */
function prepareRoads(paths: Paths) {
  const surfaces = ROAD_MATERIALS.map(name => {
    const size = 256;
    const map = new THREE.DataTexture(roadPixels(name, size), size, size);
    map.wrapS = THREE.MirroredRepeatWrapping;
    map.wrapT = THREE.RepeatWrapping;
    map.colorSpace = THREE.SRGBColorSpace;
    map.magFilter = THREE.LinearFilter;
    map.minFilter = THREE.LinearMipmapLinearFilter;
    return new THREE.MeshStandardMaterial({ map, vertexColors: true, transparent: true, side: THREE.DoubleSide });
  });
  paths.group.traverse(node => {
    if (!(node instanceof THREE.Mesh) || !Array.isArray(node.material)) return;
    const geometry = node.geometry;
    const layers = geometry.getAttribute('aRoad');
    const original = geometry.index;
    if (!layers || !original || geometry.groups.length !== 2) return;
    const paving = geometry.groups[0].count;
    const groups = Array.from({ length: surfaces.length + 1 }, () => [] as number[]);
    for (let i = 0; i < original.count; i += 3) {
      const a = original.getX(i), b = original.getX(i + 1), c = original.getX(i + 2);
      const layer = i < paving
        ? THREE.MathUtils.clamp(Math.round((layers.getZ(a) + layers.getZ(b) + layers.getZ(c)) / 3), 0, surfaces.length - 1)
        : surfaces.length;
      groups[layer].push(a, b, c);
    }
    geometry.clearGroups();
    geometry.deleteAttribute('aRoad');
    let start = 0;
    groups.forEach((indices, i) => {
      if (indices.length) geometry.addGroup(start, indices.length, i);
      start += indices.length;
    });
    geometry.setIndex(groups.flat());
    node.material = [...surfaces, node.material[1]];
  });
}

export async function exportReference(world: World): Promise<ArrayBuffer> {
  const flat = world.buildings_flat(), options = world.options_flat(), health = world.building_health();
  const linkedTowers = wallTowers(flat);
  const terrain = terrainFor(world);
  const originX = world.origin_x(), originZ = world.origin_y();
  const scene = new THREE.Scene();
  const root = new THREE.Group();
  scene.add(root);
  root.position.set(-originX, 0, -originZ);
  const templates = new Map<string, THREE.Group>();
  for (let i = 0; i < flat.length / 10; i++) {
    const [kind, tier, x, z, rot, pad] = flat.subarray(i * 10, i * 10 + 6);
    if (WALL_OR_GROUND.has(kind) || Math.max(Math.abs(x - originX), Math.abs(z - originZ)) > TERRAIN_HALF) continue;
    const inWall = linkedTowers.has(i), variant = Math.floor(Math.abs(x * 7.3 + z * 13.1)) % 4;
    const damaged = health[i * 3 + 2] > 0 || (health[i * 3 + 1] > 0 && health[i * 3] < health[i * 3 + 1] * 0.4);
    const key = [kind, tier, options[i], variant, inWall, damaged].join('/');
    let template = templates.get(key);
    if (!template) {
      template = buildModel(kind, tier, 0xd4af37, variant, options[i], undefined, true, [], 0, inWall);
      if (damaged) setCharred(template, true, variant);
      // The game's model objects contain circular animation references outside glTF.
      template.traverse(node => { node.userData = {}; });
      templates.set(key, template);
    }
    const model = template.clone();
    model.position.set(x, pad, z);
    model.rotation.y = rot * Math.PI / 4;
    root.add(model);
  }

  const walls = new Walls(terrain);
  const paths = new Paths(terrain);
  const spans = new Spans(terrain);
  walls.update(flat, world.terrain_version(), options, world.gates_shut_flat());
  paths.update(flat, world.road_lines_flat(), (JSON.parse(catalog()) as { r: number }[]).map(d => d.r), world.birth_flat());
  spans.update(world.bridge_spans_flat());
  root.add(walls.group, paths.group, spans.group);
  prepareRoads(paths);
  const carvedRivers: boolean[] = [];
  for (let i = 0; i < flat.length; i += 10) {
    if (flat[i] === 24 || flat[i] === 32) carvedRivers.push(flat[i] === 32);
  }
  const water = moatSurface(world.moat_water_flat(), STEP, carvedRivers);
  if (water.indices.length) {
    const geometry = new THREE.BufferGeometry();
    geometry.setAttribute('position', new THREE.Float32BufferAttribute(water.positions, 3));
    geometry.setIndex(water.indices);
    geometry.computeVertexNormals();
    root.add(new THREE.Mesh(geometry, new THREE.MeshStandardMaterial({ color: 0x426466, roughness: 0.52, side: THREE.DoubleSide })));
  }
  root.traverse(node => { node.userData = {}; });
  prepareMaterials(root);
  const welded = new Map<THREE.BufferGeometry, THREE.BufferGeometry>();
  root.traverse(node => {
    if (!(node instanceof THREE.Mesh) || node.geometry.index) return;
    const source = node.geometry;
    let mesh = welded.get(source);
    if (!mesh) {
      mesh = mergeVertices(source, 1e-6);
      welded.set(source, mesh);
    }
    node.geometry = mesh;
  });
  const result = await new GLTFExporter().parseAsync(scene, { binary: true });
  if (!(result instanceof ArrayBuffer)) throw new Error('Expected binary glTF output');
  return result;
}

const form = document.querySelector('form')!;
const status = document.querySelector('[role=status]')!;
form.onsubmit = async event => {
  event.preventDefault();
  const submit = form.querySelector('button')!;
  const values = new FormData(form);
  const file = values.get('snapshot');
  submit.disabled = true;
  status.textContent = 'Building the reference scene…';
  let world: World | undefined;
  try {
    await init();
    const bytes = file instanceof File && file.size ? new Uint8Array(await file.arrayBuffer()) : undefined;
    world = bytes ? world_restore(bytes) : World.new_royal_city(BigInt(String(values.get('seed'))));
    if (!world) throw new Error('Invalid Rust snapshot');
    const data = await exportReference(world);
    const url = URL.createObjectURL(new Blob([data], { type: 'model/gltf-binary' }));
    const anchor = document.createElement('a');
    anchor.download = `flanders-${snapshotId(bytes ?? world.snapshot())}.glb`;
    anchor.href = url;
    anchor.click();
    setTimeout(() => URL.revokeObjectURL(url), 120_000);
    status.textContent = `Exported ${anchor.download} (${(data.byteLength / 1048576).toFixed(1)} MiB).`;
  } catch (error) {
    status.textContent = String(error);
  } finally {
    world?.free();
    submit.disabled = false;
  }
};
