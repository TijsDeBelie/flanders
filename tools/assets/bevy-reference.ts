import * as THREE from 'three';
import { GLTFExporter } from 'three/addons/exporters/GLTFExporter.js';
import { mergeGeometries, mergeVertices } from 'three/addons/utils/BufferGeometryUtils.js';
import init, { World, catalog, world_restore } from './src/wasm/game_core.js';
import { ArmyView } from './src/render/army';
import { buildModel, BuildingModel, buildStoneRuin, metalMat, setCharred, wallMats } from './src/render/buildings';
import { Crowd } from './src/render/crowd';
import { moatSurface } from './src/render/moatwater';
import { Paths } from './src/render/paths';
import { triangleHeight } from './src/render/rivergrid';
import { ROAD_MATERIALS, roadPixels } from './src/render/roadlook';
import { Spans } from './src/render/spans';
import { Walls } from './src/render/walls';
import type { Terrain } from './src/render/terrain';
import { treeModelTemplates } from './src/render/trees';
import { drawShipCrew, makeShip } from './src/render/ships';
import { drawRowingCrew, rowingCrew } from './src/render/boats';
import { makeBoat } from './src/render/field';
import { wallTowers } from './src/render/wallgraph';
import { buildingSimplifier } from './bevy-building-lod';
import { loadBuildingParts, NativeBuildingKit } from './native-building-kit';
import { BuildingImpostors } from './bevy-building-impostor';
import { type Definition, extrasOf, makesWay } from './bevy-extras';

const TERRAIN_HALF = 520;
const STEP = 2.5;
const GRID = 2 * TERRAIN_HALF / STEP + 1;
const WALL_OR_GROUND = new Set([2, 21, 22, 24, 32, 33, 34, 37, 38]);
const SITE = 52;

function buildingKey(kind: number, tier: number, opts: number, variant: number, damaged: boolean, joined: boolean) {
  return `building-${kind}-${tier}-${opts}-${variant}-${Number(damaged)}${joined ? '-wall' : ''}`;
}

/** Each chimney's mouth as an empty node named `smoke` (the game keeps them in `userData`, which
 *  the export clears): the native game puffs smoke from them while the building works. */
function markChimneys(model: THREE.Object3D) {
  for (const at of (model.userData.smoke ?? []) as THREE.Vector3[]) {
    const marker = new THREE.Object3D();
    marker.name = 'smoke';
    marker.position.copy(at);
    model.add(marker);
  }
}

const FITTED = ['millrace', 'rowboat', 'jettyPosts'];

/** Names for the parts the native game moves or fits to the place (moving_parts.rs), which the game keeps in `userData`: the wheels and sails of the mills, the leaves
 *  of the castle's gates (standing open), what follows the water and the ground at the shore, and what makes way for an extra. */
function markMoving(model: THREE.Object3D, kind: number) {
  for (const part of (model.userData.spin ?? []) as THREE.Object3D[]) {
    if (part.userData.gate) part.name = 'native-gate-leaf';
    else if (!part.userData.deck && !part.name) part.name = 'native-rotor';   // (flags have a name of their own)
  }
  model.traverse(node => {
    const slot = node.userData.slot as string | undefined;
    if (!slot) return;
    const until = makesWay(kind, slot);
    if (until) node.name = until;
    else if (FITTED.includes(slot)) node.name = `native-${slot}`;
    else if (slot.startsWith('port-pile-')) node.name = `native-pile:${node.userData.info.x}:${node.userData.info.z}`;
  });
}

function isDamaged(health: Float32Array, index: number) {
  const [hp, max, burning] = health.subarray(index * 3, index * 3 + 3);
  return burning > 0 || (max > 0 && hp < max * 0.4);
}

function snapshotId(bytes: Uint8Array): string {
  let hash = 0xcbf29ce484222325n;
  for (const byte of bytes) hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n);
  return hash.toString(16).padStart(16, '0');
}

function terrainFor(world: World): Terrain {
  const x0 = Math.floor((world.origin_x() - TERRAIN_HALF) / STEP) * STEP;
  const z0 = Math.floor((world.origin_y() - TERRAIN_HALF) / STEP) * STEP;
  const h = world.terrain_region(x0, z0, GRID, GRID, STEP);
  const heightAt = (x: number, z: number) => {
    const sx = (x - x0) / STEP, sz = (z - z0) / STEP;
    const i = Math.floor(sx), j = Math.floor(sz);
    if (i < 0 || j < 0 || i + 1 >= GRID || j + 1 >= GRID) return world.height_at(x, z);
    const fx = sx - i, fz = sz - j, base = j * GRID + i;
    return triangleHeight(h[base], h[base + 1], h[base + GRID], h[base + GRID + 1], fx, fz);
  };
  // The models only read height samples and a key for their one-pass road cache.
  return { heightAt, walkAt: heightAt, renderedWaterAt: () => 0, heightsHash: () => 0 } as unknown as Terrain;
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
      texture.source = new THREE.TextureSource(canvas);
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

/** Freeze the browser army's poses into meshes without requiring a glTF instancing extension. */
function addBattle(root: THREE.Group, world: World, terrain: Terrain, waterLevel: (x: number, z: number) => number) {
  const units = world.battle_units_flat();
  if (!units.length) return;
  const army = new ArmyView(terrain);
  army.friend = 0xd4af37;
  army.channelLevelAt = waterLevel;
  army.syncBattle(units, world.battle_detachment_ids(), world.battle_weights());
  army.syncSiegeWorks(world.battle_ladders_flat(), world.battle_bridges_flat(), world.battle_siege_flat());
  army.update(0.25);
  const crowd = new Crowd();
  crowd.begin();
  army.draw(crowd, { x: world.origin_x(), z: world.origin_y() });
  crowd.end();
  root.add(army.group);
  bakeCrowd(root, crowd);
}

function bakeCrowd(root: THREE.Object3D, crowd: Crowd, byMaterial = false) {
  const matrix = new THREE.Matrix4(), tint = new THREE.Color();
  const surfaces = new Map<THREE.Material, THREE.BufferGeometry[]>();
  for (const mesh of crowd.group.children) {
    if (!(mesh instanceof THREE.InstancedMesh) || !mesh.visible || !mesh.count) continue;
    const pieces: THREE.BufferGeometry[] = [];
    for (let i = 0; i < mesh.count; i++) {
      mesh.getMatrixAt(i, matrix);
      const piece = mesh.geometry.clone().applyMatrix4(matrix);
      const colors = piece.getAttribute('color');
      if (colors && mesh.instanceColor) {
        mesh.getColorAt(i, tint);
        for (let k = 0; k < colors.count; k++) colors.setXYZ(k, colors.getX(k) * tint.r, colors.getY(k) * tint.g, colors.getZ(k) * tint.b);
      }
      pieces.push(piece);
    }
    const merged = mergeGeometries(pieces);
    if (!merged) throw new Error('Could not merge the battle reference geometry');
    pieces.forEach(piece => piece.dispose());
    if (byMaterial && !Array.isArray(mesh.material)) {
      const material = mesh.material as THREE.Material;
      const list = surfaces.get(material) ?? [];
      list.push(merged.index ? merged.toNonIndexed() : merged);
      surfaces.set(material, list);
      if (merged.index) merged.dispose();
    } else {
      root.add(new THREE.Mesh(merged, mesh.material));
    }
  }
  for (const [material, pieces] of surfaces) {
    const merged = pieces.length > 1 ? mergeGeometries(pieces) : pieces[0];
    if (merged) {
      root.add(new THREE.Mesh(merged, material));
      if (pieces.length > 1) pieces.forEach(piece => piece.dispose());
    } else {
      for (const piece of pieces) root.add(new THREE.Mesh(piece, material));
    }
  }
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
    if (kind === SITE || WALL_OR_GROUND.has(kind) || Math.max(Math.abs(x - originX), Math.abs(z - originZ)) > TERRAIN_HALF) continue;
    const inWall = linkedTowers.has(i), variant = Math.floor(Math.abs(x * 7.3 + z * 13.1)) % 4;
    const damaged = isDamaged(health, i);
    const key = [kind, tier, options[i], variant, inWall, damaged].join('/');
    let template = templates.get(key);
    if (!template) {
      template = buildModel(kind, tier, 0xd4af37, variant, options[i], undefined, true, [], 0, inWall);
      if (damaged) setCharred(template, true, variant);
      markChimneys(template);
      markMoving(template, kind);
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
  addBattle(root, world, terrain, water.levelAt);
  return serializeScenes([scene]);
}

/** The buildings that have a model here. The game itself makes the prison, and what is still being built. */
const withModels = () => (JSON.parse(catalog()) as Definition[]).filter(({ id }) => id < SITE);

/** Unpositioned templates can be reused by native saves and new worlds. */
export async function exportModels(world: World): Promise<ArrayBuffer> {
  const contents = new Map<string, THREE.Scene>();
  const simplify = await buildingSimplifier();
  /** The model as a scene, and a lighter one for far away where that saves anything. */
  const put = (name: string, model: THREE.Group, kind: number) => {
    markChimneys(model);
    markMoving(model, kind);
    model.traverse(node => { node.userData = {}; });
    const scene = new THREE.Scene();
    scene.name = name;
    scene.add(model);
    contents.set(name, scene);
    const lod = simplify(model);
    if (lod) {
      const distant = new THREE.Scene();
      distant.name = `${name}-lod`;
      distant.add(lod);
      contents.set(distant.name, distant);
    }
  };
  const add = (kind: number, tier: number, variant: number, damaged: boolean, joined = false) => {
    if (kind === SITE || WALL_OR_GROUND.has(kind)) return;
    const key = buildingKey(kind, tier, 0, variant, damaged, joined);
    if (contents.has(key)) return;
    const model = buildModel(kind, tier, 0xd4af37, variant, 0, undefined, true, [], 0, joined, true);
    if (kind === 1 && tier === 0 && variant === 0 && !damaged) {
      const marker = new THREE.Object3D();
      marker.name = 'native-crop-beds';
      model.add(marker);
    }
    if (damaged) setCharred(model, true, variant);
    put(key, model, kind);
  };
  for (const def of withModels()) {
    const variants = [0, 1, 3, 15, 26].includes(def.id) ? 4 : 1;
    for (let tier = 0; tier <= def.maxTier; tier++) {
      for (let variant = 0; variant < variants; variant++) {
        add(def.id, tier, variant, false);
        if (def.id === 3) add(def.id, tier, variant, false, true);
      }
      if (WALL_OR_GROUND.has(def.id) || !def.opts.length) continue;
      const building = new BuildingModel(def.id, tier, 0xd4af37, 0);
      for (const { bit, beside, scene } of extrasOf(def, tier)) put(scene, building.extra(bit, beside), def.id);
    }
  }
  const flat = world.buildings_flat(), health = world.building_health();
  for (let i = 0; i < flat.length / 10; i++) {
    const [kind, tier, x, z] = flat.subarray(i * 10, i * 10 + 4);
    const variant = Math.floor(Math.abs(x * 7.3 + z * 13.1)) % 4;
    const damaged = isDamaged(health, i);
    add(kind, tier, variant, damaged);
    if (kind === 3) add(kind, tier, variant, damaged, true);
  }
  const flatGround = { walkAt: () => 0, heightAt: () => 0, renderedWaterAt: () => -0.5 } as unknown as Terrain;
  const crowd = new Crowd();
  for (const side of [0, 1]) for (let kind = 0; kind < 8; kind++) {
    const scene = new THREE.Scene();
    scene.name = `unit-${side}-${kind}`;
    const army = new ArmyView(flatGround);
    army.friend = 0xd4af37;
    army.syncBattle(Float32Array.of(side, kind, 0, 0, 100, 100, 1, 0, Math.PI / 2, 0, 0, 0, 0, 0));
    army.update(0.25);
    crowd.begin();
    army.draw(crowd, { x: 0, z: 0 });
    crowd.end();
    scene.add(army.group);
    bakeCrowd(scene, crowd, true);
    contents.set(scene.name, scene);
  }
  for (const tree of treeModelTemplates()) {
    const scene = new THREE.Scene();
    scene.name = tree.name;
    scene.add(tree);
    contents.set(scene.name, scene);
  }
  const ship = new THREE.Scene();
  ship.name = 'lake-ship';
  ship.add(makeShip());
  crowd.begin();
  drawShipCrew(crowd, 0, 0, 0, Math.PI / 2, 0);
  crowd.end();
  bakeCrowd(ship, crowd, true);
  contents.set(ship.name, ship);
  const cog = new THREE.Scene();
  cog.name = 'moored-cog';
  cog.add(makeShip(true));
  contents.set(cog.name, cog);
  for (let i = 0; i < 4; i++) {
    const scene = new THREE.Scene();
    scene.name = `rowboat-${i}`;
    const hull = makeBoat();
    hull.scale.setScalar(0.55);
    scene.add(hull);
    const poses = Array.from({ length: 4 }, (_, step) => {
      const pose = new THREE.Group();
      crowd.begin();
      drawRowingCrew(crowd, rowingCrew(i), 0, 0, 0, Math.PI / 2, step * Math.PI / 4);
      crowd.end();
      bakeCrowd(pose, crowd, true);
      return [...pose.children] as THREE.Mesh[];
    });
    for (const [part, mesh] of poses[0].entries()) {
      mesh.geometry.morphAttributes.position = poses.slice(1).map(pose => pose[part].geometry.getAttribute('position'));
      mesh.geometry.morphAttributes.normal = poses.slice(1).map(pose => pose[part].geometry.getAttribute('normal'));
      mesh.updateMorphTargets();
      scene.add(mesh);
    }
    poses.slice(1).flat().forEach(mesh => mesh.geometry.dispose());
    contents.set(scene.name, scene);
  }
  for (const [style, source] of [...wallMats(), metalMat()].entries()) {
    const material = source.clone();
    material.name = `wall-material-${style}`;
    const scene = new THREE.Scene();
    scene.name = `wall-surface-${style}`;
    scene.add(new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), material));
    contents.set(scene.name, scene);
  }
  return serializeScenes([...contents.values()]);
}

/** Gives `to` the meshes of `from` that are the same, so that they are in the file once. */
function shareMeshes(from: THREE.Object3D, to: THREE.Object3D) {
  const meshes: THREE.BufferGeometry[] = [];
  from.traverse(node => { if (node instanceof THREE.Mesh) meshes.push(node.geometry); });
  const same = (a: THREE.BufferGeometry, b: THREE.BufferGeometry) => {
    const names = Object.keys(a.attributes);
    return names.length === Object.keys(b.attributes).length && !a.index && !b.index && names.every(name => {
      const [x, y] = [a.getAttribute(name)?.array, b.getAttribute(name)?.array];
      return x && y && x.length === y.length && x.every((value, i) => value === y[i]);
    });
  };
  to.traverse(node => {
    if (node instanceof THREE.Mesh) node.geometry = meshes.find(mesh => same(mesh, node.geometry)) ?? node.geometry;
  });
}

async function exportNativeBuildings(world: World, file: File, landmarksOnly = false, kindOnly?: number) {
  const parts = await loadBuildingParts(file);
  const levels = [new NativeBuildingKit(parts, 0), new NativeBuildingKit(parts, 1)];
  const impostors = new BuildingImpostors();
  const contents = new Map<string, THREE.Scene>();
  for (const [level, kit] of kindOnly === undefined ? levels.entries() : []) {
    const scene = new THREE.Scene();
    scene.name = `landmark-stone-ruin-${level}`;
    scene.add(buildStoneRuin(kit));
    contents.set(scene.name, scene);
  }
  const add = (kind: number, tier: number, variant: number, damaged: boolean, joined = false) => {
    const key = buildingKey(kind, tier, 0, variant, damaged, joined);
    for (const [level, kit] of levels.entries()) {
      const name = `${key}-kit-${level}`;
      if (contents.has(name)) continue;
      const scene = new THREE.Scene();
      scene.name = name;
      const model = buildModel(kind, tier, 0xd4af37, variant, 0, undefined, true, [], 0, joined, true, kit);
      if (damaged) setCharred(model, true, variant);
      markChimneys(model);
      markMoving(model, kind);
      scene.add(model);
      contents.set(name, scene);
      if (level === 1 && variant === 0 && !damaged) {
        const far = new THREE.Scene();
        far.name = `${key}-kit-far`;
        far.add(impostors.bake(model));
        contents.set(far.name, far);
      }
    }
  };
  const addExtras = (definition: Definition, tier: number) => {
    if (WALL_OR_GROUND.has(definition.id) || !definition.opts.length) return;
    const models = levels.map(kit => new BuildingModel(definition.id, tier, 0xd4af37, 0, undefined, true, [], 0, false, true, kit));
    models[1].standAs(models[0]);
    for (const { bit, beside, scene: name } of extrasOf(definition, tier)) {
      const extras = models.map(model => model.extra(bit, beside));
      shareMeshes(extras[0], extras[1]);
      for (const [level, extra] of extras.entries()) {
        const scene = new THREE.Scene();
        scene.name = `${name}-kit-${level}`;
        markChimneys(extra);
        markMoving(extra, definition.id);
        scene.add(extra);
        contents.set(scene.name, scene);
      }
    }
  };
  if (landmarksOnly) {
    for (const [kind, tier] of [[15, 2], [31, 0], [31, 2]]) add(kind, tier, 0, false);
    impostors.dispose();
    return serializeScenes([...contents.values()]);
  }
  const definitions = withModels();
  if (kindOnly !== undefined) {
    const definition = definitions.find(({ id }) => id === kindOnly);
    if (!definition) throw new Error(`Unknown building kind ${kindOnly}`);
    for (let tier = 0; tier <= definition.maxTier; tier++) {
      add(kindOnly, tier, 0, false);
      addExtras(definition, tier);
    }
    impostors.dispose();
    return serializeScenes([...contents.values()]);
  }
  // Large buildings can share the same per-instance surface variation as ordinary houses.
  for (const definition of definitions) {
    const { id, maxTier } = definition;
    for (let tier = 0; tier <= maxTier; tier++) {
      add(id, tier, 0, false);
      if (id === 3) add(id, tier, 0, false, true);
      addExtras(definition, tier);
    }
  }
  const buildings = world.buildings_flat(), health = world.building_health();
  for (let i = 0; i < buildings.length / 10; i++) {
    const [kind, tier, x, z] = buildings.subarray(i * 10, i * 10 + 4);
    if (kind === SITE || WALL_OR_GROUND.has(kind) || !isDamaged(health, i)) continue;
    const variant = Math.floor(Math.abs(x * 7.3 + z * 13.1)) % 4;
    add(kind, tier, variant, true);
    if (kind === 3) add(kind, tier, variant, true, true);
  }
  impostors.dispose();
  return serializeScenes([...contents.values()]);
}

async function serializeScenes(scenes: THREE.Scene[]): Promise<ArrayBuffer> {
  const exporterRoot = new THREE.Group();
  for (const scene of scenes) exporterRoot.add(scene);
  exporterRoot.traverse(node => { node.userData = {}; });
  prepareMaterials(exporterRoot);
  const welded = new Map<THREE.BufferGeometry, THREE.BufferGeometry>();
  exporterRoot.traverse(node => {
    if (!(node instanceof THREE.Mesh) || node.geometry.index || node.geometry.morphAttributes.position?.length) return;
    const source = node.geometry;
    let mesh = welded.get(source);
    if (!mesh) {
      mesh = mergeVertices(source, 1e-6);
      welded.set(source, mesh);
    }
    node.geometry = mesh;
  });
  const result = await new GLTFExporter().parseAsync(scenes, { binary: true });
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
  const mode = values.get('mode');
  const models = mode === 'models';
  const native = mode === 'buildings' || mode === 'landmarks' || mode === 'building';
  status.textContent = models || native ? 'Building the model library…' : 'Building the reference scene…';
  let world: World | undefined;
  try {
    await init();
    const bytes = file instanceof File && file.size ? new Uint8Array(await file.arrayBuffer()) : undefined;
    world = bytes ? world_restore(bytes) : World.new_royal_city(BigInt(String(values.get('seed'))));
    if (!world) throw new Error('Invalid Rust snapshot');
    const kit = values.get('kit');
    if (native && (!(kit instanceof File) || !kit.size)) throw new Error('Choose the baked Blender parts');
    const kind = mode === 'building' ? Number(values.get('kind')) : undefined;
    const data = native && kit instanceof File ? await exportNativeBuildings(world, kit, mode === 'landmarks', kind)
      : models ? await exportModels(world) : await exportReference(world);
    const url = URL.createObjectURL(new Blob([data], { type: 'model/gltf-binary' }));
    const anchor = document.createElement('a');
    anchor.download = native ? 'flanders-buildings.glb' : models ? 'flanders-models.glb' : `flanders-${snapshotId(bytes ?? world.snapshot())}.glb`;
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
