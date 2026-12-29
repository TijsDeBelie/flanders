import * as THREE from 'three';
import { WIND } from './clouds';
import { packFlag, ROOFS, type Flag } from '../flag';
import { flagTexture } from './flagtex';
import { drawnUp } from '../defence';
import { Particles, type EffectView } from './fx';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';
import { PEN_HALF_DEPTH, PEN_HALF_WIDTH } from '../pasture';
import { makeBoat } from './field';
import { tileableNoise } from './water';
import { painted, PAINTERS } from './painted';
import { batteryParts } from './battery';
import { clump, finishFoliage, merge, treeModel, trunk } from './treemodels';
import { growIvy, type IvyFace } from './ivy';
import { chamferBox, bevelFor } from './chamfer';
import { DEPENDS, REPLACES } from './extras';
import { layTexture } from './laytexture';
import { addSnow, keepSnow, type PatchFn } from './snow';
import { groundMaterial } from './groundtex';
import { wallTowers } from './wallgraph';
import { deckHeight, planSpan } from './spanplan';

// ---------- procedural textures & materials ----------
const TILE = 2; // one texture repeat covers 2 world units
const NATIVE_BEVEL = 0.02; // the widest bevel on a box of the native building kit: enough to catch the light, too narrow to round a corner
function tex(paint: (g: CanvasRenderingContext2D, s: number) => void, s = 256) {
  const c = document.createElement('canvas'); c.width = c.height = s;
  paint(c.getContext('2d', { willReadFrequently: true })!, s);
  const t = new THREE.CanvasTexture(c); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 8;
  t.userData.canvas = c;
  return t;
}
const speckle = (g: CanvasRenderingContext2D, s: number, n: number, a: number) => {
  for (let i = 0; i < n; i++) { const v = Math.random() > 0.5 ? 255 : 0; g.fillStyle = `rgba(${v},${v},${v},${Math.random() * a})`; g.fillRect(Math.random() * s, Math.random() * s, 1 + Math.random() * 2, 1 + Math.random() * 2); }
};
const wave = (n: number) => Math.cos(n * Math.PI * 2);
type Grain = (u: number, v: number, wear: number, grit: number) => number;

function grainTile(colour: [number, number, number], grain: Grain) {
  return tex((g, size) => {
    const weather = tileableNoise(size, [[4, 0.7, false], [12, 0.3, false]], 6151);
    const grit = tileableNoise(size, [[45, 0.7, false], [90, 0.3, false]], 7901);
    const image = g.getImageData(0, 0, size, size);
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
      const i = y * size + x;
      const light = grain((x + 0.5) / size, (y + 0.5) / size, weather[i] - 0.5, grit[i] - 0.5);
      for (let c = 0; c < 3; c++) image.data[i * 4 + c] = colour[c] * light;
      image.data[i * 4 + 3] = 255;
    }
    g.putImageData(image, 0, 0);
  });
}

/** Derive a tangent-space normal map from a painted texture: dark mortar, grooves and gaps become recesses, light parts stand proud. */
function normalFrom(c: HTMLCanvasElement, strength: number) {
  const s = c.width, src = c.getContext('2d', { willReadFrequently: true })!.getImageData(0, 0, s, s).data, h = new Float32Array(s * s);
  for (let i = 0; i < s * s; i++) h[i] = (src[i * 4] * 0.3 + src[i * 4 + 1] * 0.59 + src[i * 4 + 2] * 0.11) / 255;
  const out = new Uint8Array(s * s * 4);
  for (let y = 0; y < s; y++) for (let x = 0; x < s; x++) {
    const l = h[y * s + ((x + s - 1) % s)], r = h[y * s + ((x + 1) % s)], u = h[((y + s - 1) % s) * s + x], d = h[((y + 1) % s) * s + x];
    let nx = (l - r) * strength, ny = (d - u) * strength, nz = 1; const len = Math.hypot(nx, ny, nz); nx /= len; ny /= len; nz /= len;
    out.set([(nx * 0.5 + 0.5) * 255, (ny * 0.5 + 0.5) * 255, (nz * 0.5 + 0.5) * 255, 255], (y * s + x) * 4);
  }
  const t = new THREE.DataTexture(out, s, s, THREE.RGBAFormat); t.wrapS = t.wrapT = THREE.RepeatWrapping;
  t.magFilter = THREE.LinearFilter; t.minFilter = THREE.LinearMipmapLinearFilter; t.generateMipmaps = true; t.anisotropy = 8; t.needsUpdate = true;
  return t;
}
let _m: ReturnType<typeof makeMats> | null = null;
function makeMats() {
  const std = (map: THREE.Texture | null, extra: THREE.MeshStandardMaterialParameters = {}) => new THREE.MeshStandardMaterial({ map, normalMap: map ? normalFrom(map.userData.canvas, 3.2) : null, normalScale: new THREE.Vector2(1, 1), vertexColors: true, roughness: 0.92, metalness: 0, ...extra });
  const col = (c: number, extra: THREE.MeshStandardMaterialParameters = {}) => new THREE.MeshStandardMaterial({ color: c, vertexColors: true, roughness: 0.9, ...extra });
  // the walls and roofs: hand-painted, piece by piece (see painted.ts)
  const pt = (name: keyof typeof PAINTERS, extra: THREE.MeshStandardMaterialParameters = {}) => { const t = painted(name); return new THREE.MeshStandardMaterial({ map: t.map, normalMap: t.normal, normalScale: new THREE.Vector2(1, 1), vertexColors: true, roughness: 0.92, metalness: 0, ...extra }); };
  return {
    wood: pt('wood', { normalScale: new THREE.Vector2(0.8, 0.8) }),
    darkwood: pt('darkwood', { normalScale: new THREE.Vector2(0.8, 0.8) }),
    plaster: pt('plaster'),
    timber: pt('timber'),
    flemish: pt('flemish'),
    mud: pt('mud'),
    cobble: pt('cobble'),
    stoneMat: col(0xbdb4a0),
    shutter: col(0x3f6a4a), shutterRed: col(0x8a2f26), shutterBlue: col(0x2f4f7a),
    stone: pt('stone'),
    darkstone: pt('darkstone'),
    brick: pt('brick'),
    thatch: pt('thatch', { normalScale: new THREE.Vector2(0.75, 0.75) }),
    tile: pt('tile'),
    slate: pt('slate'),
    copper: pt('copper', { roughness: 0.72, metalness: 0.1 }),
    castmetal: pt('castmetal', { roughness: 0.42, metalness: 0.55, normalScale: new THREE.Vector2(0.6, 0.6) }),
    canvas: (['canvasRed', 'canvasBlue', 'canvasGreen', 'canvasGold'] as const).map(n => pt(n, { roughness: 0.95, side: THREE.DoubleSide })),
    trampled: std(grainTile([96, 75, 56], (_u, _v, wear, grit) => 0.96 + 0.62 * wear + 0.25 * grit)),
    wallow: std(grainTile([85, 68, 54], (u, v, wear, grit) => 0.97 + 0.43 * wear + 0.10 * grit + 0.05 * wave(u * 2 - v * 3)), { roughness: 0.67 }),
    field: pt('field', { roughness: 1 }),
    wheat: pt('wheat', { roughness: 1 }), greens: pt('greens', { roughness: 1 }), furrows: pt('furrows', { roughness: 1 }),
    // garden and yard materials for the design options: furrowed soil, leafy foliage, straw and bark, so beds, bushes and stacks read as real things up close
    soil: std(tex((g, s) => { g.fillStyle = '#4b3523'; g.fillRect(0, 0, s, s); for (let i = 0; i < 8; i++) { g.fillStyle = i % 2 ? 'rgba(15,8,4,.4)' : 'rgba(135,100,68,.32)'; g.fillRect(0, i * s / 8, s, s / 8 - 5); } speckle(g, s, 1600, 0.3); }), { roughness: 1 }),
    leaf: std(tex((g, s) => { g.fillStyle = '#4f8a3c'; g.fillRect(0, 0, s, s); for (let i = 0; i < 300; i++) { g.fillStyle = Math.random() > 0.5 ? `rgba(160,205,95,${0.16 + 0.22 * Math.random()})` : `rgba(18,58,24,${0.2 + 0.22 * Math.random()})`; g.beginPath(); g.ellipse(Math.random() * s, Math.random() * s, 2 + Math.random() * 7, 1 + Math.random() * 4, Math.random() * 3, 0, 7); g.fill(); } }), { roughness: 1 }),
    straw: std(tex((g, s) => { g.fillStyle = '#d4b258'; g.fillRect(0, 0, s, s); for (let i = 0; i < 420; i++) { g.strokeStyle = Math.random() > 0.5 ? 'rgba(255,235,150,.35)' : 'rgba(120,85,25,.3)'; g.lineWidth = 1.2; const x = Math.random() * s, y = Math.random() * s; g.beginPath(); g.moveTo(x, y); g.lineTo(x + (Math.random() - 0.5) * 10, y + 8 + Math.random() * 18); g.stroke(); } }), { roughness: 1 }),
    bark: std(tex((g, s) => { g.fillStyle = '#7d5a37'; g.fillRect(0, 0, s, s); for (let i = 0; i < 70; i++) { g.fillStyle = Math.random() > 0.5 ? 'rgba(40,24,10,.38)' : 'rgba(190,150,100,.22)'; g.fillRect(Math.random() * s, 0, 1 + Math.random() * 3, s); } speckle(g, s, 500, 0.2); })),
    dove: col(0xf4f1e8, { roughness: 0.8 }),
    bloom: [0xd9404f, 0xf2c14e, 0xf4f1e8, 0xc862b8].map(c => col(c, { roughness: 0.8 })),
    glass: col(0x203040, { roughness: 0.2, metalness: 0.3 }),
    door: col(0x3a2616),
    iron: col(0x2b2b2e, { metalness: 0.6, roughness: 0.5 }),
    gold: col(0xe9bb3a, { metalness: 0.9, roughness: 0.25, emissive: 0x6a4a00, emissiveIntensity: 0.5 }),
    goldPile: col(0xf5c518, { metalness: 0.8, roughness: 0.3, emissive: 0x8a6400, emissiveIntensity: 0.7 }),
    ironPile: col(0x8a4a30, { roughness: 0.8 }),
    clay: col(0xb5693a, { roughness: 0.75 }),
    earth: col(0x4a3a2a, { roughness: 1 }),
    mound: col(0x5a4630, { roughness: 1 }),
    glow: col(0xff8a2a, { emissive: 0xff6a10, emissiveIntensity: 2.4 }),
    hay: col(0xd9b95a),
    log: col(0x8a6842),
    foliage: Object.assign(col(0xc4ccbc, { roughness: 0.95 }), { userData: { leaves: true } }),   // the forest's trees (treemodels.ts) carry their colour in the vertices
    rock: col(0x8d8a85, { roughness: 1 }),
    lead: col(0x7a8390, { metalness: 0.5 }),
    stained: col(0x4a7ad8, { emissive: 0x2244aa, emissiveIntensity: 0.9 }),
    stained2: col(0xd84a5a, { emissive: 0xaa2233, emissiveIntensity: 0.9 }),
  };
}
/** Which shared materials weather at the foot of a wall (snow.ts's GRIME): moss on stone and brick, grime on wood and plaster. Set before the snow patch reads it. */
const GRIME: Record<string, 'dirt' | 'moss'> = { stone: 'moss', darkstone: 'moss', brick: 'moss', flemish: 'moss', stoneMat: 'moss', wood: 'dirt', darkwood: 'dirt', plaster: 'dirt', timber: 'dirt', mud: 'dirt' };
const weathered = <T extends Record<string, unknown>>(mats: T): T => { for (const [k, v] of Object.entries(mats)) if (GRIME[k] && v instanceof THREE.Material) v.userData.grime = GRIME[k]; return mats; };
const M = () => (_m ??= withSnow(weathered(makeMats())));
/** Gives a texture the name by which the native game finds the photo that takes its place. */
const named = <T extends THREE.Texture>(name: string, map: T) => { map.name = name; return map; };
let landmarkMaterials: ReturnType<typeof makeLandmarkMats> | undefined;
const landmarkMats = () => landmarkMaterials ??= makeLandmarkMats();
function makeLandmarkMats() {
  const relief = (map: THREE.Texture, color: number, strength: number) => new THREE.MeshStandardMaterial({
    map, color, normalMap: normalFrom(map.userData.canvas, strength), roughness: 0.94, vertexColors: true,
  });
  const gravel = grainTile([191, 176, 142], (_u, _v, wear, grit) => 0.95 + wear * 0.37 + grit * 0.62);
  const ripple = grainTile([95, 116, 105], (u, v, wear) =>
    0.9 + 0.12 * Math.sin(Math.hypot(u - .48, v - .5) * 114 + wear * 3));
  const basin = new THREE.MeshStandardMaterial({
    color: 0x53756b, roughness: 0.22, metalness: 0.08, vertexColors: true,
    normalMap: normalFrom(ripple.userData.canvas, 0.72),
  });
  const ember = new THREE.MeshStandardMaterial({
    color: 0x55251c, emissive: 0x9b2c0f, emissiveIntensity: 1.65, roughness: 1, vertexColors: true,
  });
  const sootBrick = M().brick.clone();
  sootBrick.color.set(0x9b8176);
  const kilnCoal = ember.clone();
  kilnCoal.emissiveIntensity = 1.12;
  const fireDoor = M().wood.clone();
  fireDoor.color.set(0xa94e3d);
  return {
    gravel: relief(named('gravel', gravel), 0xfffff5, 1.8),
    soil: relief(named('soil', grainTile([96, 80, 57], (_u, _v, wear, grit) => 0.91 + 0.44 * wear + 0.53 * grit)), 0xffffff, 2.0),
    clayBank: relief(grainTile([119, 88, 63], (u, v, wear, grit) =>
      .88 + .31 * wear + .29 * grit + .12 * wave(v * 8 + u * .36)), 0xffffff, 1.55),
    clampEarth: relief(grainTile([76, 63, 48], (u, v, wear, grit) =>
      .88 + .54 * wear + .53 * grit + .036 * wave(u * 7 - v * 3)), 0xffffff, 2.45),
    limestone: relief(named('limestone', grainTile([157, 145, 122], (u, v, wear, grit) =>
      .88 + .33 * wear + .25 * grit + .028 * wave(u * 4 + v * 3))), 0xffffff, 1.35),
    pastureSod: relief(grainTile([101, 111, 66], (u, v, wear, grit) =>
      .88 + .53 * wear + .38 * grit + .029 * wave(u * 5 + v * 7)), 0xffffff, 1.0),
    rawIron: relief(grainTile([99, 73, 59], (u, v, wear, grit) =>
      .88 + .35 * wear + .35 * grit + .14 * wave(u * 3 - v * 5)), 0xffffff, 2.2),
    basin,
    muddyWater: new THREE.MeshStandardMaterial({
      color: 0x574638, roughness: .34, vertexColors: true, normalMap: basin.normalMap,
    }),
    ember,
    sootBrick,
    kilnCoal,
    fireDoor,
    wet: new THREE.MeshStandardMaterial({ color: 0x84806b, roughness: 0.53, vertexColors: true }),
    rawGold: new THREE.MeshStandardMaterial({ color: 0xa1844a, roughness: 0.59, metalness: 0.42, vertexColors: true }),
    chapelGlass: new THREE.MeshStandardMaterial({
      color: 0x425d72, emissive: 0x253828, emissiveIntensity: .34, roughness: .32, vertexColors: true,
    }),
    ashlar: M().stone,
    leaf: new THREE.MeshStandardMaterial({ color: 0xffffff, roughness: 0.86, vertexColors: true, side: THREE.DoubleSide }),
  };
}
/** The shared materials take snow in winter too (walls and fences draw with them without passing through `B.add`). */
function withSnow<T extends Record<string, THREE.Material | THREE.Material[]>>(mats: T): T { for (const m of Object.values(mats)) snowOn(m); return mats; }
/** Burlap sacks (the market's weigh house, goods piles). */
const SACK = new THREE.MeshStandardMaterial({ color: 0xb39a6c, roughness: 1, flatShading: true });
/** Wall materials by tier: palisade, timber, stone, battlemented stone. */
/** Kinds drawn by something else (walls, fences and gates by the Walls mesh, moats by the terrain): an empty placeholder keeps the indices lined up. */
const PLAIN = new Set([2, 21, 22, 24, 32, 33, 34, 37, 38]);
export const wallMats = (): THREE.MeshStandardMaterial[] => [M().wood, M().timber, M().stone, M().stone];
/** Cast and worked metal (a neutral grey that vertex colours make bronze or iron): the guns and ironwork on the walls. */
/** The ivy's leaves (ivy.ts): the forest's foliage, which carries its colour in the vertices and turns in autumn. */
export const ivyMat = (): THREE.MeshStandardMaterial => M().foliage;
/** The wall stairs' dressed stone: darker and finer than the wall's own masonry. */
export const stairMat = (): THREE.MeshStandardMaterial => M().darkstone;
export const metalMat = (): THREE.MeshStandardMaterial => M().castmetal;
/** A speck of every shared building material, for the warm-up behind the loading screen: their shaders are compiled there, so the first smithy, copper
 *  roof or cannon built later does not stall a frame while its shader compiles. Add it to the scene for the compile, then take it out. */
export function warmBuildingMaterials(): THREE.Group {
  const g = new THREE.Group(), geo = new THREE.BufferGeometry(), seen = new Set<THREE.Material>();
  geo.setAttribute('position', new THREE.Float32BufferAttribute([0, 0, 0, 0.01, 0, 0, 0, 0.01, 0], 3));
  geo.setAttribute('normal', new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1, 0, 0, 1], 3));
  geo.setAttribute('uv', new THREE.Float32BufferAttribute([0, 0, 1, 0, 0, 1], 2));
  geo.setAttribute('color', new THREE.Float32BufferAttribute([1, 1, 1, 1, 1, 1, 1, 1, 1], 3));
  const add = (v: unknown) => { if (!(v instanceof THREE.Material) || seen.has(v)) return; seen.add(v); const m = new THREE.Mesh(geo, v); m.frustumCulled = false; g.add(m); };
  for (const v of Object.values(M())) if (Array.isArray(v)) v.forEach(add); else add(v);
  glassVariants.forEach(add);
  return g;
}

/** Snow in winter (snow.ts) on every opaque surface of a building that does not glow (lit windows, fires and coloured glass stay clear). */
function snowOn(mat: THREE.Material | THREE.Material[]) {
  for (const m of Array.isArray(mat) ? mat : [mat]) { const s = m as THREE.MeshStandardMaterial; const glow = s.emissive ? s.emissive.getHex() !== 0 && (s.emissiveIntensity ?? 0) >= 0.8 : false; if (!m.transparent && (s.isMeshStandardMaterial || (m as THREE.MeshLambertMaterial).isMeshLambertMaterial) && !glow && m !== _m?.glass) addSnow(m); }
}
// ---------- geometry helpers ----------
function uvBox(g: THREE.BoxGeometry, w: number, h: number, d: number) {
  const uv = g.attributes.uv, ext = [[d, h], [d, h], [w, d], [w, d], [w, h], [w, h]];
  for (let f = 0; f < 6; f++) for (let v = 0; v < 4; v++) { const i = f * 4 + v; uv.setXY(i, uv.getX(i) * ext[f][0] / TILE, uv.getY(i) * ext[f][1] / TILE); }
}

/** Optional authored geometry for the native asset export. */
export interface BuildingParts {
  readonly level: 0 | 1;
  masonry(parent: THREE.Object3D, w: number, h: number, d: number, material: THREE.Material, brick: boolean): void;
  halfTimber(parent: THREE.Object3D, w: number, h: number, d: number, panel: THREE.Material, beam: THREE.Material): void;
  roof(parent: THREE.Object3D, length: number, halfSpan: number, rise: number, material: THREE.Material, edge: THREE.Material, finish: 'thatch' | 'tile' | 'shingle'): void;
  door(parent: THREE.Object3D, w: number, h: number, d: number, frame: THREE.Material, iron: THREE.Material): void;
  window(parent: THREE.Object3D, w: number, h: number, frame: THREE.Material): void;
}

type WallOpening = readonly [centre: number, bottom: number, width: number, height: number];

class B {
  nativeCropRows = false;
  nativeParts?: BuildingParts;
  g = new THREE.Group();
  smoke: THREE.Vector3[] = [];
  spin: THREE.Object3D[] = [];
  /** Parts that swing (a drawbridge deck): kept out of the merged mesh. */
  deck: THREE.Object3D[] = [];
  nativeGroups: THREE.Object3D[] = [];
  /** Named groups of parts that an optional upgrade may take the place of (the roof a spire replaces), each with what an upgrade needs to know about it. */
  slots = new Map<string, THREE.Group>();
  slot(name: string, info: Record<string, number | string>, build: () => void) {
    const outer = this.g, g = new THREE.Group(); g.userData.slot = name; g.userData.info = info;
    this.g = g; build(); this.g = outer; outer.add(g); this.slots.set(name, g);
  }
  /** The flags of the other cities (the embassy flies one for each). */
  foreign: Flag[] = [];
  /** A tower standing in a wall: only its top is built (see `tower`). */
  inWall = false;
  /** The boxes made now are pieces of one wall: their edges stay square, for a bevel would show as a dark seam where two of them meet. */
  flush = false;
  constructor(public t: number, public banner: number, public flagDesign?: Flag, public roof = 0) {}
  /** Bake cheap ambient occlusion into vertex colours: darker near the ground and on undersides (eaves, overhangs), lighter on top. */
  private shade(geo: THREE.BufferGeometry, baseY: number) {
    if (geo.attributes.color || !geo.attributes.position) return;
    const p = geo.attributes.position, n = geo.attributes.normal, c = new Float32Array(p.count * 3);
    for (let i = 0; i < p.count; i++) {
      const wy = baseY + p.getY(i), t = Math.min(1, Math.max(0, wy / 1.6)), ny = n ? n.getY(i) : 0;
      let ao = 0.64 + 0.36 * t * t * (3 - 2 * t);
      if (ny < -0.45) ao *= 0.58; else if (ny > 0.6) ao *= 1.07;
      c[i * 3] = c[i * 3 + 1] = c[i * 3 + 2] = ao;
    }
    geo.setAttribute('color', new THREE.BufferAttribute(c, 3));
  }
  private add<T extends THREE.Object3D>(o: T, x: number, y: number, z: number) { o.position.set(x, y, z); o.traverse(c => { const m = c as THREE.Mesh; m.castShadow = true; m.receiveShadow = true; if (m.isMesh) { this.shade(m.geometry, y); if (this.roof && m.material === M().tile) m.material = roofTile(this.roof); snowOn(m.material); } }); this.g.add(o); return o; }
  private markDecal(parent: THREE.Object3D, name: string, local: THREE.Vector3, rotation: THREE.Euler, size: THREE.Vector3) {
    const marker = new THREE.Object3D();
    marker.name = name;
    marker.position.copy(local).applyQuaternion(parent.quaternion).add(parent.position);
    marker.quaternion.setFromEuler(rotation).premultiply(parent.quaternion);
    marker.scale.copy(size);
    this.g.add(marker);
  }
  /** A battery's gun (battery.ts): its timber parts in `wood`, its iron and bronze in `metal`, each tinted by its own colour, scaled by `k`, facing +x. */
  weapon(gun: boolean, wood: THREE.Material, metal: THREE.Material, x: number, y: number, z: number, k: number) {
    for (const part of batteryParts(gun)) {
      const geo = part.geo.clone(), n = geo.attributes.position.count, c = new Float32Array(n * 3);
      for (let i = 0; i < n; i++) c.set(part.col, i * 3);
      geo.setAttribute('color', new THREE.BufferAttribute(c, 3));
      this.add(new THREE.Mesh(geo, part.metal ? metal : wood), x, y, z).scale.setScalar(k);
    }
  }
  box(w: number, h: number, d: number, mat: THREE.Material, x = 0, y = 0, z = 0, ry = 0) {
    // soft edges on anything big enough to show them (see chamfer.ts); small trim stays a plain box
    // (the native game is also walked through at eye height, where a wide bevel on a wall reads as a rounded corner: its edges stay sharp)
    const soft = bevelFor(w, h, d), r = this.flush ? 0 : this.nativeParts ? Math.min(NATIVE_BEVEL, soft) : soft;
    const geo = r > 0 ? chamferBox(w, h, d, r, TILE) : new THREE.BoxGeometry(w, h, d);
    if (!r) uvBox(geo as THREE.BoxGeometry, w, h, d);
    // (a half-timbered panel is one whole picture, from corner to corner)
    if (this.nativeParts && mat !== M().timber && !M().canvas.includes(mat as THREE.MeshStandardMaterial)) layTexture(geo, TILE, [w, h, d], [x, y + h / 2, z], mat === M().wood || mat === M().darkwood);
    const m = this.add(new THREE.Mesh(geo, mat), x, y + h / 2, z);
    m.rotation.y = ry;
    if (this.nativeParts) {
      const family = M();
      const masonry: THREE.Material[] = [family.stone, family.darkstone, family.brick, family.stoneMat];
      if (mat === family.door && Math.min(w, d) < 0.3 && h > 0.7) {
        const frame = new THREE.Group();
        frame.position.copy(m.position);
        frame.quaternion.copy(m.quaternion);
        this.g.add(frame);
        this.nativeParts.door(frame, w, h, d, family.darkwood, family.iron);
        const sideways = w < d;
        const outward = sideways ? Math.sign(x) || 1 : Math.sign(z) || 1;
        const at = new THREE.Vector3(sideways ? 0.55 * outward : 0, -h / 2 + 0.04, sideways ? 0 : 0.55 * outward);
        this.markDecal(m, 'native-decal-wear', at, new THREE.Euler(Math.PI / 2, 0, sideways ? Math.PI / 2 : 0), new THREE.Vector3(Math.max(w, d) + 0.3, 1.4, 0.33));
        const pivot = new THREE.Group();
        pivot.name = 'native-door-hinge';
        pivot.rotation.y = ry + (sideways ? Math.PI / 2 : 0) + (outward < 0 ? Math.PI : 0);
        const offset = new THREE.Vector3(-0.5 * Math.max(w, d), 0, 0);
        pivot.position.copy(m.position).add(offset.clone().applyQuaternion(pivot.quaternion));
        m.position.copy(offset).negate();
        m.rotation.y = ry - pivot.rotation.y;
        pivot.add(m);
        this.g.add(pivot);
        this.nativeGroups.push(pivot);
      } else if (w >= 0.55 && d >= 0.55 && h >= 0.32 && masonry.includes(mat)) {
        this.nativeParts.masonry(m, w, h, d, mat, mat === family.brick);
        if (y < 0.25 && w > 2.5 && d > 2.5) {
          for (const turn of [0, Math.PI / 2, Math.PI, -Math.PI / 2]) {
            const aligned = Math.abs(Math.cos(turn)) > 0.5;
            const at = new THREE.Vector3(0, -h / 2 + 0.2, (aligned ? d : w) / 2).applyAxisAngle(new THREE.Vector3(0, 1, 0), turn);
            this.markDecal(m, 'native-decal-moss', at, new THREE.Euler(0, turn, 0), new THREE.Vector3(Math.min(7, aligned ? w : d), 0.6, 0.19));
          }
        }
      } else if (w >= 1.6 && d >= 1.6 && h >= 1.4 && mat === family.timber) {
        this.nativeParts.halfTimber(m, w, h, d, family.plaster, family.darkwood);
      }
    }
    return m;
  }
  /** A hollow ground floor with an opening matching the front leaf. */
  room(w: number, h: number, d: number, mat: THREE.Material, x: number, y: number, z: number, doorW: number, doorH: number) {
    if (!this.nativeParts) { this.box(w, h, d, mat, x, y, z); return; }
    const wall = 0.25;
    for (const side of [-1, 1]) this.box(wall, h, d - 2 * wall, mat, x + side * (w - wall) / 2, y, z);
    this.box(w, h, wall, mat, x, y, z - (d - wall) / 2);
    const jamb = (w - doorW) / 2, front = z + (d - wall) / 2;
    for (const side of [-1, 1]) this.box(jamb, h, wall, mat, x + side * (doorW + jamb) / 2, y, front);
    this.box(doorW, h - doorH, wall, mat, x, y + doorH, front);
    this.box(w - wall, 0.10, d - wall, M().cobble, x, y - 0.07, z);
  }
  /** Full-depth wall piers and lintels around one or more openings on a facade. */
  piercedWall(width: number, height: number, thickness: number, mat: THREE.Material, x: number, y: number, z: number, openings: readonly WallOpening[]) {
    const edges = new Set<number>([-width / 2, width / 2]);
    for (const [centre, , span] of openings) {
      edges.add(centre - span / 2);
      edges.add(centre + span / 2);
    }
    const sorted = [...edges].sort((a, b) => a - b);
    this.flush = !!this.nativeParts;
    for (let i = 1; i < sorted.length; i++) {
      const [left, right] = [sorted[i - 1], sorted[i]];
      if (right - left < 1e-4) continue;
      const mid = (left + right) / 2;
      const gaps = openings.filter(([centre, , span]) => Math.abs(mid - centre) < span / 2)
        .sort((a, b) => a[1] - b[1]);
      let base = 0;
      for (const [, bottom, , rise] of gaps) {
        if (bottom > base) this.box(right - left, bottom - base, thickness, mat, x + mid, y + base, z);
        base = Math.max(base, bottom + rise);
      }
      if (base < height) this.box(right - left, height - base, thickness, mat, x + mid, y + base, z);
    }
    this.flush = false;
  }
  /** The back wall of a native building, its middle at `z`: windows between posts or buttresses, so that it is no bare sheet. A workshop whose fire or smoke is behind
   *  this wall is not `glazed`: it has slatted vents under the eaves. (Everything stays close to the wall: a design option may stand behind the building.) */
  rearWall(width: number, height: number, thickness: number, mat: THREE.Material, x: number, y: number, z: number, glazed = true) {
    const m = M(), outer = this.g, wall = new THREE.Group();
    wall.position.set(x, 0, z);
    wall.rotation.y = Math.PI;
    outer.add(wall);
    this.g = wall;
    const masonry = mat === m.stone || mat === m.brick, trim = masonry ? m.stoneMat : m.darkwood;
    const bays = Math.max(width < 2.4 ? 1 : 2, Math.round(width / 2.1)), pitch = width / bays, face = thickness / 2;
    const span = glazed ? .56 : .50, tall = glazed ? Math.min(.92, height * .34) : .28;
    const sill = glazed ? Math.min(1.12, height * .41) : height - tall - .42;
    const lights = Array.from({ length: bays }, (_, i) => (i + .5) * pitch - width / 2);
    const square = this.nativeParts?.level !== 0;   // (the light model spares the bevels here)
    this.piercedWall(width, height, thickness, mat, 0, y, 0, lights.map(at => [at, sill, span, tall] as const));
    this.flush = square;
    for (const at of lights) {
      if (glazed) this.window(at, y + sill + tall / 2, face - .13, 0, span - .06, tall - .06);
      else {
        this.box(span, tall, .03, m.iron, at, y + sill, -face + .03);
        const slats = square ? 1 : 4;
        this.flush = true;   // (nobody sees a bevel on a slat)
        for (let slat = 0; slat < slats; slat++) this.box(span, .022, .10, m.darkwood, at, y + sill + .035 + slat * .264 / slats, face - .06).rotation.x = .55;
        this.flush = square;
      }
      this.box(span + .19, .08, thickness * .5 + .09, trim, at, y + sill - .07, face - thickness * .25 + .045);
      this.box(span + .23, masonry ? .17 : .11, .11, trim, at, y + sill + tall, face);
      if (glazed && !masonry) this.shutters(at, y + sill + tall / 2, face + .035, m.wood, 0, span / 2 + .13);
    }
    if (masonry) {
      this.box(width + .03, .085, .10, m.stoneMat, 0, y + (glazed ? sill - .34 : height * .34), face);
      if (width > 5) for (let i = 1; i < bays; i++) {
        const at = i * pitch - width / 2, tip = height * .66;
        this.box(.37, y + tip, .25, m.stone, at, 0, face + .10);
        this.box(.42, .10, .31, m.stoneMat, at, y + tip - .02, face + .10).rotation.x = .32;
      }
      const vine = width / 2 - pitch / 2 - span / 2 - .22;
      this.climber(vine, .02, face + .07, y + Math.min(2.1, height * .8), .25, 660 + width);
      if (!square) for (const side of [-1, 1]) this.underplant(side * (width / 2 - .32), .02, face + .17, .23, .22, 418 + side + width, 0xa3a36a, side < 0);
    } else {
      this.flush = true;   // (nor on a post let into the wall)
      for (let i = 0; i <= bays; i++) {
        const at = Math.max(-width / 2 + .08, Math.min(width / 2 - .08, i * pitch - width / 2));
        this.box(.15, height, .13, m.darkwood, at, y, face + .01);
        for (const side of glazed || !square ? [-1, 1] : []) {
          if ((side < 0 && i === 0) || (side > 0 && i === bays)) continue;
          this.brace(at + side * .06, y + sill - .12, at + side * Math.min(.52, pitch * .3), y + .10, face + .005, .09, m.wood);
        }
      }
      for (const [at, thick] of [[y, .12], [y + height - .15, .15]]) this.box(width, thick, .14, m.darkwood, 0, at, face + .01);
    }
    this.flush = false;
    this.g = outer;
  }
  tileSurface(material: THREE.Material, horizontal: number, vertical: number) {
    this.g.traverse(node => {
      if (!(node instanceof THREE.Mesh) || node.material !== material) return;
      const uv = node.geometry.getAttribute('uv');
      if (!uv) return;
      for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * horizontal, uv.getY(i) * vertical);
    });
  }
  /** A squared timber spanning two joints on the elevation. */
  brace(x0: number, y0: number, x1: number, y1: number, z: number, section: number, material: THREE.Material) {
    const beam = this.box(Math.hypot(x1 - x0, y1 - y0), section, section, material,
      (x0 + x1) / 2, (y0 + y1 - section) / 2, z);
    beam.rotation.z = Math.atan2(y1 - y0, x1 - x0);
  }
  furnish(build: () => void) {
    if (!this.nativeParts) return;
    const exterior = this.g, room = new THREE.Group();
    room.name = 'native-interior';
    this.g = room;
    build();
    this.g = exterior;
    bake(room, new Set());
    exterior.add(room);
    this.nativeGroups.push(room);
  }
  table(x: number, z: number, length: number, width: number, top: number) {
    const wood = M().darkwood;
    this.box(length, 0.11, width, wood, x, top, z);
    for (const dx of [-length / 2 + 0.15, length / 2 - 0.15]) {
      for (const dz of [-width / 2 + 0.07, width / 2 - 0.07]) {
        this.box(0.10, top, 0.10, wood, x + dx, 0, z + dz);
      }
    }
  }
  /** One dressed block in a circular stone course. The same geometry builds arcs and rims. */
  voussoir(
    x: number, y: number, z: number, inner: number, outer: number, a: number, b: number,
    depth: number, material: THREE.Material, flat = false, tint = 1,
  ) {
    const shape = new THREE.Shape();
    shape.moveTo(inner * Math.cos(a), inner * Math.sin(a));
    shape.lineTo(outer * Math.cos(a), outer * Math.sin(a));
    shape.absarc(0, 0, outer, a, b, false);
    shape.lineTo(inner * Math.cos(b), inner * Math.sin(b));
    shape.absarc(0, 0, inner, b, a, true);
    shape.closePath();
    const geo = new THREE.ExtrudeGeometry(shape, {
      depth, curveSegments: 3, bevelEnabled: this.nativeParts?.level === 0,
      bevelThickness: 0.014, bevelSize: 0.014, bevelSegments: 1,
    });
    const uv = geo.attributes.uv;
    // ExtrudeGeometry maps the end caps in XY and unwraps each swept face.
    // Preserve those projections so the stone sides have a tangent basis.
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) / TILE, uv.getY(i) / TILE);
    if (flat) geo.rotateX(-Math.PI / 2);
    else geo.translate(0, 0, -depth / 2);
    const part = this.add(new THREE.Mesh(geo, material), x, y, z);
    const colour = geo.getAttribute('color');
    for (let i = 0; i < colour.count; i++) colour.setXYZ(i, colour.getX(i) * tint, colour.getY(i) * tint, colour.getZ(i) * tint);
    return part;
  }
  arcadeArch(x: number, y: number, z: number, radius: number, depth: number, masonry = M().stone) {
    const count = this.nativeParts?.level === 0 ? 13 : 9;
    const width = Math.max(0.17, radius * 0.23);
    for (let i = 0; i < count; i++) {
      const tone = 0.83 + (((i * 13 + Math.round((x + 25) * 7)) % 19) / 19) * 0.29;
      const outer = radius + width * (0.94 + 0.13 * Math.sin(i * 2.8));
      this.voussoir(x, y, z, radius, outer, Math.PI * i / count + 0.014, Math.PI * (i + 1) / count - 0.014, depth, masonry, false, tone);
    }
  }
  /** One wall above an arch and between the tops of its two piers. */
  archSpandrel(x: number, spring: number, z: number, radius: number, width: number, height: number,
    depth: number, material: THREE.Material) {
    const opening = new THREE.Shape();
    opening.moveTo(-width / 2, 0);
    opening.lineTo(-radius, 0);
    opening.absarc(0, 0, radius, Math.PI, 0, true);
    opening.lineTo(width / 2, 0);
    opening.lineTo(width / 2, height);
    opening.lineTo(-width / 2, height);
    opening.closePath();
    const geo = new THREE.ExtrudeGeometry(opening, { bevelEnabled: false, depth, curveSegments: 12 });
    const uv = geo.attributes.uv;
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) / TILE, uv.getY(i) / TILE);
    return this.add(new THREE.Mesh(geo.translate(0, 0, -depth / 2), material), x, spring, z);
  }
  rubble(x: number, y: number, z: number, width: number, height: number, depth: number, seed: number) {
    const geo = chamferBox(width, height, depth, Math.min(height, depth, width) * 0.22, TILE);
    const pos = geo.attributes.position;
    for (let i = 0; i < pos.count; i++) {
      const px = pos.getX(i), py = pos.getY(i), pz = pos.getZ(i);
      const shift = Math.sin(px * 13.5 + py * 19.2 + pz * 7.3 + seed * 5.1);
      pos.setXYZ(i, px + shift * width * 0.08, py + shift * height * 0.12, pz - shift * depth * 0.09);
    }
    geo.computeVertexNormals();
    const stone = this.add(new THREE.Mesh(geo, seed % 5 === 0 ? M().darkstone : M().stone), x, y + height * 0.5, z);
    stone.rotation.set(0.047 * Math.sin(seed), 0.104 * Math.cos(seed * 3.17), 0.055 * Math.cos(seed * 4.12));
    const colour = geo.getAttribute('color');
    const tone = 0.84 + 0.20 * (0.5 + 0.5 * Math.sin(seed * 4.87));
    for (let i = 0; i < colour.count; i++) colour.setXYZ(i, colour.getX(i) * tone, colour.getY(i) * tone, colour.getZ(i) * tone);
  }
  scarredRock(x: number, y: number, z: number, width: number, height: number, depth: number, seed: number,
    material = M().rock) {
    const level = this.nativeParts?.level === 0 ? 2 : 1;
    const geo = new THREE.IcosahedronGeometry(1, level);
    const { position, uv } = geo.attributes;
    for (let i = 0; i < position.count; i++) {
      const px = position.getX(i), py = position.getY(i), pz = position.getZ(i);
      const fracture = 1 + .132 * Math.sin(px * 5.2 + pz * 6.1 + py * 3.8 + seed * 9.2);
      const bench = Math.max(-.55, Math.min(.60, py * fracture)) * height;
      position.setXYZ(i, px * width * .54 * fracture + bench * .11, bench, pz * depth * .54 * fracture);
      uv.setXY(i, (px * .7 + pz * .38) * width / TILE, (py * height - pz * depth * .26) / TILE);
    }
    geo.computeVertexNormals();
    const stone = this.add(new THREE.Mesh(geo, material), x, y + height * .54, z);
    const colour = geo.getAttribute('color');
    for (let i = 0; i < colour.count; i++) {
      const strata = Math.sin(position.getY(i) * 28 + position.getX(i) * 1.8 + seed) * .056;
      const wear = .96 + strata + .033 * Math.sin(position.getZ(i) * 49 + position.getX(i) * 26);
      colour.setXYZ(i, colour.getX(i) * wear, colour.getY(i) * wear, colour.getZ(i) * wear);
    }
    stone.rotation.y = Math.sin(seed * 1.53) * .78;
    return stone;
  }
  /** Tamped earth over the wood pile, with a depression at the flue. */
  clampCover(x: number, z: number, radius: number, y: number, material: THREE.Material) {
    const profile = [
      [.17, 1.01], [.20, 1.13], [.28, 1.13], [.42, 1.10], [.58, 1.00],
      [.72, .87], [.84, .71], [.94, .46], [1, .16], [.97, .06], [.64, .02], [.03, .02],
    ].reverse().map(([r, h]) => new THREE.Vector2(r * radius, h * radius));
    const geo = new THREE.LatheGeometry(profile, this.nativeParts?.level === 0 ? 56 : 26);
    const { position, uv } = geo.attributes;
    const coloration = new Float32Array(position.count * 3);
    for (let i = 0; i < position.count; i++) {
      const px = position.getX(i), py = position.getY(i), pz = position.getZ(i);
      const angle = Math.atan2(px, pz);
      const rough = Math.sin(angle * 7 + py * 4) + .56 * Math.cos(angle * 13 - py * 10);
      const broad = .95 + .059 * Math.sin(angle * 5 + py * 2);
      const r = Math.hypot(px, pz) / radius;
      const bump = (.028 + .016 * r) * rough;
      position.setXYZ(i, px * (broad + bump), py + bump * radius * r, pz * (broad + bump));
      uv.setXY(i, uv.getX(i) * Math.max(2, Math.round(radius * 2 * Math.PI / TILE)), py / TILE);
      const turf = Math.max(0, Math.sin(px * 9.1 + pz * 6.7) * Math.cos(pz * 12.1 - py * 7.3)) * (.95 - .60 * py / radius);
      const soot = THREE.MathUtils.smoothstep(r, .075, .58);
      const tone = .64 + .28 * soot + .045 * rough;
      coloration.set([tone * (1 - turf * .14), tone * (1 + turf * .08), tone * (1 - turf * .18)], i * 3);
    }
    geo.setAttribute('color', new THREE.BufferAttribute(coloration, 3));
    geo.computeVertexNormals();
    return this.add(new THREE.Mesh(geo, material), x, y, z);
  }
  /** Layered leaf and flower surfaces in a single mesh. Branches are kept in the wood batch. */
  /** A plant trained up a wall that faces +z: a woody stem from the ground with leaves all the way along it. */
  climber(x: number, foot: number, z: number, height: number, spread: number, seed: number) {
    const light = !!this.nativeParts && this.nativeParts.level !== 0, before = this.flush;
    const bends = light ? 2 : 5, shoots = light ? 1 : Math.round(height / .45);
    const lean = (up: number) => x + Math.sin(up * 5.1 + seed) * spread * .42 * up;
    this.flush = true;
    for (let i = 0; i < bends; i++) {
      const from = i / bends, to = (i + 1) / bends;
      this.brace(lean(from), foot + height * .94 * from, lean(to), foot + height * .94 * to + .02, z - .02, .046 - .022 * from, M().bark);
      if (!light && i > 0) this.brace(lean(from), foot + height * .94 * from, lean(from) + (i % 2 ? 1 : -1) * spread * .8, foot + height * (from + .13), z - .015, .02, M().bark);
    }
    this.flush = before;
    for (let i = 0; i < shoots; i++) {
      const up = (i + .5) / shoots;
      this.underplant(light ? x : lean(up), foot + height * i / shoots, z, spread * (1 - .3 * up), height * 1.04 / shoots, seed + i, 0xb7af81, false, light ? 1.25 : .82);
    }
  }
  underplant(x: number, y: number, z: number, spread: number, height: number, seed: number, blossoms: number, dry = false, leaf = height) {
    const pos: number[] = [], uv: number[] = [], colour: number[] = [];
    const green = new THREE.Color(dry ? 0x9b8653 : 0x587242);
    const light = new THREE.Color(dry ? 0xd7b978 : 0x95ab59);
    const bloom = new THREE.Color(blossoms);
    const twigs = this.nativeParts?.level === 0 ? 92 : 36;
    const rnd = (i: number, k: number) => {
      const n = Math.sin(i * 17.781 + k * 67.21 + seed * 31.4) * 43758.547;
      return n - Math.floor(n);
    };
    for (let i = 0; i < twigs; i++) {
      const a = i * 2.399963, r = Math.sqrt(rnd(i, 2)) * spread;
      const h = height * (0.11 + 0.89 * rnd(i, 1)) * (1 - 0.36 * (r / spread) ** 2);
      const p = new THREE.Vector3(Math.cos(a) * r, h, Math.sin(a) * r);
      const flowering = !dry && h > height * 0.47 && rnd(i, 3) < 0.19;
      const l = leaf * (flowering ? 0.12 : 0.12 + 0.13 * rnd(i, 4));
      const w = l * (dry ? 0.22 : flowering ? 0.76 : 0.46);
      const stem = new THREE.Vector3(Math.cos(a) * l, l * 0.7, Math.sin(a) * l);
      const side = new THREE.Vector3(-Math.sin(a) * w, w * (rnd(i, 5) - 0.35), Math.cos(a) * w);
      const tip = p.clone().add(stem);
      const middle = p.clone().lerp(tip, 0.52);
      const c = flowering ? bloom : green.clone().lerp(light, rnd(i, 6)).multiplyScalar(0.69 + 0.42 * h / height);
      const points = [p, middle.clone().sub(side), tip, p, tip, middle.clone().add(side)];
      const tex = [[0.5, 0], [0, 0.5], [0.5, 1], [0.5, 0], [0.5, 1], [1, 0.5]];
      for (let n = 0; n < points.length; n++) {
        pos.push(...points[n].toArray());
        uv.push(...tex[n]); colour.push(c.r, c.g, c.b);
      }
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(uv, 2));
    geo.setAttribute('color', new THREE.Float32BufferAttribute(colour, 3));
    geo.computeVertexNormals();
    this.add(new THREE.Mesh(geo, landmarkMats().leaf), x, y, z);
  }
  /** Gable roof: ridge along local X, w = ridge length, d = span across. It has a thick lip at the eaves, rafter tails
   *  poking out underneath and a ridge beam that sticks out past the gable ends, so it reads as a real overhanging roof. */
  gable(w: number, d: number, h: number, mat: THREE.Material, x = 0, y = 0, z = 0, o = 0.35) {
    const lip = mat === M().thatch ? 0.42 : 0.24, e = d / 2 + o;   // a thick eave: the roofs read chunky from the game's camera
    const sh = new THREE.Shape(); sh.moveTo(-e, -lip); sh.lineTo(e, -lip); sh.lineTo(e, 0); sh.lineTo(0, h); sh.lineTo(-e, 0); sh.closePath();
    const geo = new THREE.ExtrudeGeometry(sh, { depth: w + o * 2, bevelEnabled: false });
    geo.translate(0, 0, -(w + o * 2) / 2); geo.rotateY(Math.PI / 2);
    const { uv, position, normal } = geo.attributes;
    const slopeLength = Math.hypot(e, h);
    for (let i = 0; i < uv.count; i++) {
      if (normal.getY(i) > 0.05) uv.setXY(i, position.getX(i) / TILE, position.getY(i) * slopeLength / (h * TILE));
      else uv.setXY(i, uv.getX(i) / TILE, uv.getY(i) / TILE);
    }
    const grp = new THREE.Group(), wood = M().darkwood;
    grp.add(new THREE.Mesh(geo, mat));
    if (o >= 0.3 && w >= 2) {
      const tail = new THREE.BoxGeometry(0.13, 0.17, 0.55);
      for (let k = -w / 2 + 0.35; k <= w / 2 - 0.3; k += 0.8) for (const sd of [-1, 1]) { const t = new THREE.Mesh(tail, wood); t.position.set(k, -lip - 0.06, sd * (e - 0.28)); t.rotation.x = sd * 0.25; grp.add(t); }
      const ridge = new THREE.Mesh(chamferBox(w + o * 2 + 0.7, 0.2, 0.2, 0.05, TILE), wood); ridge.position.set(0, h + 0.03, 0); grp.add(ridge);
      for (const sd of [-1, 1]) { const knob = new THREE.Mesh(new THREE.BoxGeometry(0.2, 0.2, 0.2), wood); knob.position.set(sd * (w / 2 + o + 0.38), h + 0.03, 0); grp.add(knob); }
    }
    if (this.nativeParts) {
      const m = M();
      const finish = mat === m.thatch ? 'thatch' : mat === m.tile ? 'tile' : mat === m.slate ? 'shingle' : undefined;
      if (finish) this.nativeParts.roof(grp, w + o * 2, e, h, mat, wood, finish);
    }
    return this.add(grp, x, y, z);
  }
  /** Gable roof whose ridge runs along local Z (gable ends face front and back). */
  gableZ(len: number, span: number, h: number, mat: THREE.Material, x = 0, y = 0, z = 0, o = 0.35) {
    const m = this.gable(len, span, h, mat, x, y, z, o); m.rotation.y = Math.PI / 2; return m;
  }
  /** Sloped roof faces with separate end walls, so the gable material never wraps onto the roof. */
  pitchedCover(length: number, span: number, rise: number, x: number, y: number, z: number,
    overhang: number, finish: 'thatch' | 'tile' | 'shingle', infill?: THREE.Material, alongZ = false,
    endOverhang = overhang) {
    const m = M(), cover = finish === 'thatch' ? m.thatch : finish === 'tile' ? m.tile : m.slate;
    const group = new THREE.Group(), extent = length + endOverhang * 2, run = span / 2 + overhang;
    const angle = Math.atan2(rise, run), slope = Math.hypot(run, rise);
    for (const side of [-1, 1]) {
      const base = new THREE.BoxGeometry(extent, finish === 'thatch' ? .19 : .085, slope);
      uvBox(base, extent, .14, slope);
      if (this.nativeParts && side < 0) base.rotateY(Math.PI);   // the rows of the texture run up to the ridge on both sides
      const plane = new THREE.Mesh(base, cover);
      plane.position.set(0, rise / 2, side * run / 2);
      plane.rotation.x = side * angle;
      group.add(plane);
      const fascia = new THREE.Mesh(chamferBox(extent, .13, .105, .017, TILE), m.darkwood);
      fascia.position.set(0, -.057, side * run);
      group.add(fascia);
      for (let at = -length / 2 + .25; at < length / 2; at += .60) {
        const tail = new THREE.Mesh(chamferBox(.095, .135, .37, .017, TILE), m.wood);
        tail.rotation.x = side * angle;
        tail.position.set(at, -.082, side * (run - .15));
        group.add(tail);
      }
      if (finish === 'thatch') {
        for (let at = -extent / 2 + .10, i = 0; at < extent / 2; at += .205, i++) {
          const length = .20 + .092 * (.5 + .5 * Math.sin(i * 3.19));
          const fringe = new THREE.Mesh(chamferBox(.215, .105, length, .044, TILE), m.thatch);
          fringe.rotation.x = side * (angle + .06 * Math.sin(i * 1.8));
          fringe.position.set(at, -.018 + .026 * Math.sin(i * 2.45), side * (run + .018));
          group.add(fringe);
        }
      }
      if (infill) {
        const endRise = rise * (span / 2) / run;
        // The small return below the sloped faces is set back at each wall end.
        const triangle = new THREE.Shape();
        triangle.moveTo(-span / 2, -.10); triangle.lineTo(span / 2, -.10);
        triangle.lineTo(span / 2, rise - endRise - .06);
        triangle.lineTo(0, rise - .06); triangle.lineTo(-span / 2, rise - endRise - .06);
        triangle.closePath();
        const geo = new THREE.ExtrudeGeometry(triangle, { depth: .14, bevelEnabled: false });
        const uv = geo.attributes.uv;
        for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) / TILE, uv.getY(i) / TILE);
        const gable = new THREE.Mesh(geo, infill);
        gable.rotation.y = Math.PI / 2;
        gable.position.x = side * length / 2 - .07;
        group.add(gable);
      }
    }
    if (finish === 'thatch') {
      const ridge = new THREE.Mesh(chamferBox(extent + .06, .235, .31, .092, TILE), m.thatch);
      ridge.position.y = rise + .043;
      group.add(ridge);
    } else {
      this.nativeParts?.roof(group, extent, run, rise, cover, m.darkwood, finish);
    }
    if (alongZ) group.rotation.y = Math.PI / 2;
    return this.add(group, x, y, z);
  }
  /** Flemish crow-stepped gable: a wall of stacked, narrowing blocks capped by a pinnacle. */
  stepGable(w: number, thick: number, y: number, pos: number, mat: THREE.Material, steps = 4, off = 0, ax: 'x' | 'z' = 'z') {
    const sh = 0.55;
    for (let i = 0; i < steps; i++) {
      const ww = w * (1 - (i + 0.6) / (steps + 0.8));
      if (ax === 'z') this.box(ww, sh, thick, mat, off, y + i * sh, pos); else this.box(thick, sh, ww, mat, pos, y + i * sh, off);
    }
    if (ax === 'z') this.box(0.28, 0.5, 0.28, M().stoneMat, off, y + steps * sh - 0.05, pos); else this.box(0.28, 0.5, 0.28, M().stoneMat, pos, y + steps * sh - 0.05, off);
  }
  stoneMat: THREE.Material = new THREE.MeshStandardMaterial({ color: 0xd8cfba, roughness: 0.9 });
  shutters(x: number, y: number, z: number, mat: THREE.Material, ry = 0, gap = 0.5) {
    for (const s of [-1, 1]) { const m = this.add(new THREE.Mesh(new THREE.BoxGeometry(0.22, 0.7, 0.06), mat), x + Math.cos(ry) * s * gap, y, z - Math.sin(ry) * s * gap); m.rotation.y = ry; }
  }
  /** A horizontal log lying along 'x' or 'z', centred at (x, y, z). `end` adds a lighter cut face at both ends. */
  logH(len: number, r: number, mat: THREE.Material, x: number, y: number, z: number, axis: 'x' | 'z' = 'x') {
    const geo = new THREE.CylinderGeometry(r, r, len, 9); const uv = geo.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * r * 3 / TILE, uv.getY(i) * len / TILE);
    const m = this.add(new THREE.Mesh(geo, mat), x, y, z); if (axis === 'x') m.rotation.z = Math.PI / 2; else m.rotation.x = Math.PI / 2; return m;
  }
  cutLog(length: number, radius: number, x: number, y: number, z: number, angle: number, seed: number) {
    const m = M(), pile = new THREE.Group();
    // (from further off nobody counts its year rings; the sawn faces close it, so it needs no ends of its own)
    const light = !!this.nativeParts && this.nativeParts.level !== 0, sides = light ? 9 : 14;
    const barrel = new THREE.CylinderGeometry(radius * .94, radius, length, sides, light ? 1 : 3, true).rotateX(Math.PI / 2);
    const { position, uv } = barrel.attributes;
    for (let i = 0; i < position.count; i++) {
      const px = position.getX(i), py = position.getY(i), pz = position.getZ(i);
      const warp = 1 + .051 * Math.sin(Math.atan2(py, px) * 5 + seed);
      position.setXYZ(i, px * warp + pz * .012 * Math.sin(seed), py * warp, pz);
      uv.setXY(i, uv.getX(i) * radius * Math.PI, uv.getY(i) * length / TILE);
    }
    barrel.computeVertexNormals();
    pile.add(new THREE.Mesh(barrel, m.bark));
    for (const end of [-1, 1]) {
      const crosscut = new THREE.Group();
      crosscut.position.z = end * (length / 2 + .002);
      if (end < 0) crosscut.rotation.y = Math.PI;
      crosscut.add(new THREE.Mesh(new THREE.CircleGeometry(radius * (light ? .97 : .95), light ? 9 : 16), m.hay));
      for (let band = 1; band <= (light ? 0 : 4); band++) {
        const inner = radius * (.15 + band * .15);
        const ring = new THREE.Mesh(new THREE.RingGeometry(inner, inner + radius * .026, 16), m.log);
        ring.position.set(Math.sin(seed) * .019 * (5 - band), -.012, .0011 * band);
        ring.scale.x = .86 + .031 * band;
        crosscut.add(ring);
      }
      pile.add(crosscut);
    }
    pile.rotation.y = angle;
    return this.add(pile, x, y, z);
  }
  cyl(rt: number, rb: number, h: number, mat: THREE.Material, x = 0, y = 0, z = 0, seg = 14) {
    // the texture runs round the circumference (it used 3r, so round towers' stones were twice as wide as the walls'), a whole number of times where it can so the seam matches
    const k = Math.max(rt, rb) * 2 * Math.PI / TILE, around = k >= 1 ? Math.round(k) : k;
    const geo = new THREE.CylinderGeometry(rt, rb, h, seg); const uv = geo.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * around, uv.getY(i) * h / TILE);
    return this.add(new THREE.Mesh(geo, mat), x, y + h / 2, z);
  }
  pavedDisc(radius: number, height: number, mat: THREE.Material, x: number, y: number, z: number, segments: number, irregularity = 0) {
    const disc = this.cyl(radius, radius + 0.06, height, mat, x, y, z, segments);
    const { position, normal, uv } = disc.geometry.attributes;
    for (let i = 0; i < position.count; i++) {
      const px = position.getX(i), pz = position.getZ(i);
      const a = Math.atan2(pz, px);
      const edge = 1 + irregularity * (0.50 * Math.cos(a * 3) + 0.32 * Math.sin(a * 5) + 0.18 * Math.cos(a * 7));
      position.setX(i, px * edge);
      position.setZ(i, pz * edge);
      if (Math.abs(normal.getY(i)) > 0.8) uv.setXY(i, px * edge / TILE, pz * edge / TILE);
    }
    return disc;
  }
  workedField(width: number, depth: number, x: number, z: number, material: THREE.Material) {
    const geo = new THREE.PlaneGeometry(width, depth, 24, 16).rotateX(-Math.PI / 2);
    const { position, uv } = geo.attributes;
    for (let i = 0; i < position.count; i++) {
      const px = position.getX(i), pz = position.getZ(i);
      const edge = Math.max(Math.abs(px) * 2 / width, Math.abs(pz) * 2 / depth);
      const band = Math.max(0, 1 - edge ** 5);
      const ripple = Math.sin(px * 19.2 + Math.sin(pz * .38) * .58);
      position.setXYZ(i, px + .055 * Math.sin(pz * 1.77), -.018 + band * (.079 + .014 * ripple),
        pz + .046 * Math.sin(px * 2.71));
      uv.setXY(i, px / TILE, pz / TILE);
    }
    geo.computeVertexNormals();
    return this.add(new THREE.Mesh(geo, material), x, 0, z);
  }
  cone(r: number, h: number, mat: THREE.Material, x = 0, y = 0, z = 0, seg = 14) {
    const geo = new THREE.ConeGeometry(r, h, seg); const uv = geo.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * r * 3 / TILE, uv.getY(i) * h / TILE);
    return this.add(new THREE.Mesh(geo, mat), x, y + h / 2, z);
  }
  pyramid(w: number, d: number, h: number, mat: THREE.Material, x = 0, y = 0, z = 0) {
    const geo = new THREE.ConeGeometry(1, h, 4); geo.rotateY(Math.PI / 4); geo.scale(w / 1.4142, 1, d / 1.4142);
    const uv = geo.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * w / TILE, uv.getY(i) * h / TILE);
    return this.add(new THREE.Mesh(geo, mat), x, y + h / 2, z);
  }
  dome(r: number, mat: THREE.Material, x = 0, y = 0, z = 0, sy = 1) {
    const geo = new THREE.SphereGeometry(r, 18, 10, 0, Math.PI * 2, 0, Math.PI / 2); geo.scale(1, sy, 1);
    return this.add(new THREE.Mesh(geo, mat), x, y, z);
  }
  /** A haystack: straw built up in rounds against a pole, combed down to a point so that the rain runs off, with loose straw at its foot. */
  haystack(x: number, z: number, seed: number) {
    const m = M(), sides = 16, tall = 1.84 + .12 * Math.sin(seed * 2.3), turn = seed * 1.9;
    // (how far out it stands at each height: each round of straw hangs a little over the one below)
    const rounds: [number, number][] = [[.62, 0], [.71, .20], [.665, .215], [.755, .47], [.70, .485], [.735, .74], [.66, .76], [.645, 1.0], [.555, 1.02], [.48, 1.27], [.39, 1.29], [.27, 1.55], [.19, 1.57], [.05, tall]];
    const stack = new THREE.LatheGeometry(rounds.map(([r, y]) => new THREE.Vector2(r, y)), sides), at = stack.attributes.position;
    for (let i = 0; i < at.count; i++) {
      const side = Math.floor(i / rounds.length) % sides, y = at.getY(i), a = side / sides * Math.PI * 2;
      const uneven = 1 + .045 * Math.sin(a * 3 + seed * 5) + .035 * Math.sin(a * 7 + y * 9 + seed) + (side % 2 ? .022 : -.022);
      const lean = .05 * y * y / tall;
      at.setXYZ(i, at.getX(i) * uneven + lean * Math.cos(turn), y - (side % 2 && y > .1 && y < 1.5 ? .028 : 0), at.getZ(i) * uneven + lean * Math.sin(turn));
    }
    const uv = stack.attributes.uv; for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * 4.4 / TILE, uv.getY(i) * 2.1 / TILE);
    stack.computeVertexNormals(); this.add(new THREE.Mesh(stack, m.straw), x, 0, z);
    const lean = .05 * tall;
    this.cyl(.028, .036, .62, m.darkwood, x + lean * Math.cos(turn), tall - .30, z + lean * Math.sin(turn), 6);
    this.cyl(.075, .115, .10, m.straw, x + lean * Math.cos(turn), tall - .055, z + lean * Math.sin(turn), 9);
    // Ends of straw that stick out under the rounds, and what fell off beside it.
    for (let i = 0; i < 22; i++) {
      const a = i * 2.4 + seed, [r, y] = ([[.70, .23], [.74, .50], [.71, .77], [.60, 1.03], [.43, 1.30]] as const)[i % 5];
      const tuft = this.cone(.036, .19 + .05 * Math.sin(i * 3.7), i % 3 ? m.straw : m.hay, x + Math.cos(a) * r, y - .13, z + Math.sin(a) * r, 3);
      tuft.rotation.set(Math.PI + Math.sin(a) * -.55, 0, Math.cos(a) * .55);
    }
    for (let i = 0; i < 9; i++) {
      const a = i * 1.7 + seed * 3, r = .74 + .17 * Math.abs(Math.sin(i * 2.9 + seed));
      this.box(.26 + .10 * Math.sin(i * 1.3), .022, .034, i % 2 ? m.straw : m.hay, x + Math.cos(a) * r, .008, z + Math.sin(a) * r, a * 2.3);
    }
  }
  /** One of the forest's trees (0 conifer, 1 oak, 2 birch), `s` times its forest size (about 6.5 tall), turned by `ry`. */
  tree(type: number, s: number, x = 0, y = 0, z = 0, ry = 0) { const t = this.add(new THREE.Mesh(treeModel(type).clone(), M().foliage), x, y, z); t.scale.setScalar(s); t.rotation.y = ry; return t; }
  yew(x: number, z: number, seed: number, scale: number) {
    const palette = [0x354939, 0x426147, 0x527253];
    const parts = [{ geo: clump(.672, 0, 1.65, 0, 1, 1.77, seed), color: palette[0] }];
    const count = this.nativeParts?.level === 0 ? 20 : 11;
    for (let i = 0; i < count; i++) {
      const angle = i * 2.399963, height = .62 + 2.28 * i / count;
      const reach = .58 * Math.sin(Math.PI * (.172 + .74 * i / count));
      const size = .40 + .105 * Math.sin(i * 7.49 + seed);
      parts.push({
        geo: clump(size, reach * Math.sin(angle), height, reach * Math.cos(angle), 1, 1.09, seed + i),
        color: palette[i % palette.length],
      });
    }
    const geometry = merge([
      trunk(2.31, .117, .048, 0x53432d, .093),
      ...finishFoliage(parts, new THREE.Vector3(0, 1.54, 0), 1.49, .525, 3.07, .53),
    ]);
    this.add(new THREE.Mesh(geometry, M().foliage), x, .011, z).scale.setScalar(scale);
  }
  /** Ivy grown on a face of the model (ivy.ts). */
  ivy(face: IvyFace, seed: number) {
    const out = { pos: [] as number[], nrm: [] as number[], col: [] as number[] };
    if (!growIvy(out, face, seed)) return null;
    const geo = new THREE.BufferGeometry();
    geo.setAttribute('position', new THREE.Float32BufferAttribute(out.pos, 3));
    geo.setAttribute('normal', new THREE.Float32BufferAttribute(out.nrm, 3));
    geo.setAttribute('color', new THREE.Float32BufferAttribute(out.col, 3));
    geo.setAttribute('uv', new THREE.Float32BufferAttribute(new Float32Array(out.pos.length / 3 * 2), 2));
    return this.add(new THREE.Mesh(geo, M().foliage), 0, 0, 0);
  }
  sphere(r: number, mat: THREE.Material, x = 0, y = 0, z = 0) { return this.add(new THREE.Mesh(new THREE.IcosahedronGeometry(r, 1), mat), x, y, z); }
  window(x: number, y: number, z: number, ry = 0, w = 0.5, h = 0.65) {
    const m = this.add(new THREE.Mesh(new THREE.BoxGeometry(w, h, 0.12), M().glass), x, y, z); m.rotation.y = ry;
    if (this.nativeParts) m.name = 'native-window';
    this.nativeParts?.window(m, w, h, M().darkwood);
    const f = this.add(new THREE.Mesh(new THREE.BoxGeometry(w + 0.16, h + 0.16, 0.08), M().darkwood), x, y, z); f.rotation.y = ry;
    f.translateZ(-0.02);
    const sill = this.add(new THREE.Mesh(new THREE.BoxGeometry(w + 0.34, 0.08, 0.26), M().stoneMat), x, y - h / 2 - 0.12, z); sill.rotation.y = ry; sill.translateZ(0.07);
    const lintel = this.add(new THREE.Mesh(new THREE.BoxGeometry(w + 0.26, 0.1, 0.16), M().darkwood), x, y + h / 2 + 0.13, z); lintel.rotation.y = ry; lintel.translateZ(0.03);
  }
  /** Beam ends sticking out of a wall at floor level, as on a jettied timber house. */
  joists(width: number, y: number, zFace: number, n = 5, side = 1) {
    for (let i = 0; i < n; i++) { const x = -width / 2 + (i + 0.5) * (width / n); this.box(0.17, 0.2, 0.6, M().darkwood, x, y, side * zFace); }
  }
  /** Stone quoins: corner blocks laid alternately long and short, standing slightly proud of the wall. */
  quoins(w: number, d: number, h: number, y0 = 0.4) {
    const mat = M().stoneMat;
    for (let k = 0; k < Math.floor(h / 0.62); k++) for (const sx of [-1, 1]) for (const sz of [-1, 1]) {
      const long = (k + (sx > 0 ? 1 : 0) + (sz > 0 ? 1 : 0)) % 2 === 0;
      this.box(long ? 0.78 : 0.42, 0.56, long ? 0.42 : 0.78, mat, sx * (w / 2 + 0.02), y0 + k * 0.62, sz * (d / 2 + 0.02));
    }
  }
  /** The four sails of a small mill, turning about (x, y, z) and facing +z: a stock each with a boarded sail along one side. */
  sails(x: number, y: number, z: number, length: number) {
    const rotor = new THREE.Group(), linen = new THREE.MeshStandardMaterial({ color: 0xd9cdb2, roughness: 0.95 });
    for (let i = 0; i < 4; i++) {
      const arm = new THREE.Group();
      for (const [w, h, d, mat, dx, dy] of [[0.09, length, 0.07, M().darkwood, 0, length / 2], [0.34, length * 0.72, 0.03, linen, 0.2, length * 0.62]] as const) {
        const part = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), mat);
        part.position.set(dx, dy, 0); part.castShadow = part.receiveShadow = true; arm.add(part);
      }
      arm.rotation.z = 0.5 + i * Math.PI / 2;
      rotor.add(arm);
    }
    rotor.position.set(x, y, z);
    this.g.add(rotor); this.spin.push(rotor);
  }
  flag(x: number, y: number, z: number, h = 2.2, width = 1.1) { this.flagOf(this.flagDesign, x, y, z, h, width); }
  /** A pole with a flag of the given design (the plain banner colour when there is none). */
  flagOf(design: Flag | undefined, x: number, y: number, z: number, h = 2.2, width = 1.1) {
    this.cyl(0.05, 0.05, h, M().darkwood, x, y, z, 6);
    const height = width * 2 / 3;
    const cloth = new THREE.Mesh(new THREE.PlaneGeometry(width, height).translate(width * 0.5, 0, 0), design ? new THREE.MeshStandardMaterial({ map: flagTexture(design), side: THREE.DoubleSide, roughness: 0.8 }) : new THREE.MeshStandardMaterial({ color: this.banner, side: THREE.DoubleSide, roughness: 0.8 }));
    cloth.name = 'village-flag'; cloth.userData.fixed = true; this.add(cloth, x, y + h - height * 0.5 - 0.05, z);
    this.spin.push(cloth); // waves
  }
  chimney(x: number, y: number, z: number, h = 1.4, mat: THREE.Material = M().stone) { this.box(0.6, h, 0.6, mat, x, y, z); this.smoke.push(new THREE.Vector3(x, y + h + 0.1, z)); }
  /** A fish suspended by its tail from a drying rack. */
  hungFish(x: number, y: number, z: number, length: number, material: THREE.Material, angle: number) {
    const profile = [[.003, .0], [.067, .071], [.116, .242], [.105, .411], [.071, .568],
      [.026, .758], [.054, .891], [.033, .907], [.013, .846], [.003, .84]]
      .map(([r, h]) => new THREE.Vector2(r * length, h * length));
    const body = new THREE.LatheGeometry(profile, 10);
    body.scale(.58, 1, 1.39);
    const fish = this.add(new THREE.Mesh(body, material), x, y, z);
    fish.rotation.y = angle;
    this.cyl(.009, .009, .117, M().straw, x, y + length * .846, z, 7);
    this.sphere(.0125, M().iron, x + .036 * Math.cos(angle), y + length * .141, z - .036 * Math.sin(angle));
  }
  battlements(w: number, d: number, y: number, mat: THREE.Material, h = 0.45, n = 6) {
    for (let i = 0; i < n; i++) { const x = -w / 2 + (i + 0.5) * (w / n); this.box(w / n * 0.55, h, 0.35, mat, x, y, d / 2 - 0.2); this.box(w / n * 0.55, h, 0.35, mat, x, y, -d / 2 + 0.2); }
    for (let i = 1; i < n - 1; i++) { const z = -d / 2 + (i + 0.5) * (d / n); this.box(0.35, h, d / n * 0.55, mat, w / 2 - 0.2, y, z); this.box(0.35, h, d / n * 0.55, mat, -w / 2 + 0.2, y, z); }
  }
}


// ---------- the village's roof tile palette ----------
const roofMats = new Map<number, THREE.Material>();
/** The terracotta tile material tinted to palette `r` of the village's roof style (see ROOFS in flag.ts): the same grain and bump, a different colour. One shared material per palette. */
export function roofTile(r: number): THREE.Material {
  let m = roofMats.get(r);
  if (!m) {
    const c = (M().tile as THREE.MeshStandardMaterial).clone(), t = ROOFS[r]?.rgb ?? ROOFS[0].rgb, base = ROOFS[0].rgb;
    c.color.setRGB(t[0] / base[0], t[1] / base[1], t[2] / base[2]); keepSnow(M().tile, c); roofMats.set(r, c); m = c;
  }
  return m;
}

// ---------- per-building variation and fire damage ----------
const variantCache = new Map<string, THREE.Material>();
const glows = (m: THREE.Mesh) => ((m.material as THREE.MeshStandardMaterial).emissiveIntensity ?? 0) >= 1.5;
const glassVariants: THREE.MeshStandardMaterial[] = [];
let nightLevel = 0;
/** Lamplight in the windows: candle-orange rather than white, and bright enough at night that the glow (post.ts, whose threshold drops after dark) haloes it. */
const WINDOW_LIGHT = [1, 0.6, 0.24] as const, WINDOW_GLOW = 2.3;
/** At night the windows glow a warm yellow: the glass material and its per-building colour variants. `n` is 0 by day, 1 at night. */
export function setNightLight(n: number) {
  nightLevel = n;
  for (const g of [M().glass as THREE.MeshStandardMaterial, ...glassVariants]) { g.emissive.setRGB(...WINDOW_LIGHT); g.emissiveIntensity = n * WINDOW_GLOW; }
}
function variantOf(mat: THREE.Material, v: number): THREE.Material {
  const key = mat.uuid + ':' + v; let c = variantCache.get(key);
  if (!c) {
    c = mat.clone(); c.onBeforeCompile = mat.onBeforeCompile; c.customProgramCacheKey = mat.customProgramCacheKey; keepSnow(mat, c); const sm = c as THREE.MeshStandardMaterial;   // (a clone loses a shader patch: the painted ground of lawns, the snow)
    if (mat === M().glass && v !== -1) { glassVariants.push(sm); sm.emissive.setRGB(...WINDOW_LIGHT); sm.emissiveIntensity = nightLevel * WINDOW_GLOW; }
    if (v === -1) { sm.color.multiplyScalar(0.22); sm.roughness = 1; if (sm.emissive) sm.emissive.setHex(0x1a0600); }
    else { const shade = 0.88 + v * 0.07; sm.color.multiplyScalar(shade); sm.color.offsetHSL((v - 1.5) * 0.012, 0, 0); }
    variantCache.set(key, c);
  }
  return c;
}
/** Give each building its own slight colour variation (v in 0..3) so villages do not look cloned. */
export function applyVariant(g: THREE.Object3D, v: number) {
  g.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh && !m.userData.fixed && !glows(m)) { if (!m.userData.base) m.userData.base = m.material; m.material = variantOf(m.userData.base, v); } });
}
// ---------- batching by surface ----------
// A merged cell used one mesh (one draw call) per material object, and every building's colour variant is its own material. The variants differ only in their base
// colour, which the standard shader multiplies with the vertex colour, so the base colour is baked into the vertex colours and every part with the same surface (texture,
// roughness, metalness, glow, sides...) shares one material. The picture is the same; the CPU prepares far fewer draws each frame.
const foldIds = new WeakMap<object, number>(); let foldNext = 1;
const idOf = (o: object | null | undefined) => { if (!o) return 0; let n = foldIds.get(o); if (!n) { n = foldNext++; foldIds.set(o, n); } return n; };
/** What a shader patch does, as a key: patches made one material at a time that do the same thing share it (`PatchFn`). */
const patchId = (fn: PatchFn): string => fn.patchOf ? patchId(fn.patchOf) + '|snow' : fn.patchTag ?? String(idOf(fn));
const foldedMats = new Map<string, THREE.MeshStandardMaterial>();
/** The surface a material draws, without its base colour; null when its parts must keep their own material (anything that changes while the game runs: glass glows at night). */
function foldKey(mat: THREE.Material): string | null {
  const m = mat as THREE.MeshStandardMaterial;
  if (m.type !== 'MeshStandardMaterial' || m.transparent || m.alphaTest > 0 || glassVariants.includes(m) || m === M().glass || (m.emissiveIntensity ?? 0) >= 1.5) return null;
  return ['std', idOf(m.map), idOf(m.normalMap), idOf(m.roughnessMap), idOf(m.emissiveMap), idOf(m.aoMap), idOf(m.metalnessMap), idOf(m.bumpMap), idOf(m.alphaMap), idOf(m.lightMap),
    idOf(m.envMap), idOf(m.displacementMap), m.envMapIntensity, m.normalScale.x, m.normalScale.y, m.bumpScale, m.aoMapIntensity, m.wireframe ? 1 : 0, m.toneMapped ? 1 : 0, m.shadowSide ?? '',
    m.roughness, m.metalness, m.emissive.getHexString(), m.emissiveIntensity, m.side, m.flatShading ? 1 : 0,
    m.fog ? 1 : 0, m.depthWrite ? 1 : 0, m.depthTest ? 1 : 0, m.colorWrite ? 1 : 0, m.polygonOffset ? `${m.polygonOffsetFactor}/${m.polygonOffsetUnits}` : '', patchId(m.onBeforeCompile), m.customProgramCacheKey ? m.customProgramCacheKey() : ''].join('|');
}
/** One shared material per surface: the first material's settings with a white base colour, drawing the vertex colours. */
function foldedMaterial(key: string, like: THREE.MeshStandardMaterial): THREE.MeshStandardMaterial {
  let m = foldedMats.get(key);
  if (!m) { m = like.clone(); m.color.setRGB(1, 1, 1); m.vertexColors = true; m.onBeforeCompile = like.onBeforeCompile; m.customProgramCacheKey = like.customProgramCacheKey; m.needsUpdate = true; foldedMats.set(key, m); }
  return m;
}
/** The part's vertex colours times the material's base colour (white vertex colours when the material drew none), as floats; null if the part cannot be baked. */
function bakeColour(geo: THREE.BufferGeometry, mat: THREE.MeshStandardMaterial): THREE.BufferGeometry | null {
  const pos = geo.attributes.position; if (!pos) return null;
  const src = mat.vertexColors ? geo.attributes.color as THREE.BufferAttribute | undefined : undefined;
  const out = new Float32Array(pos.count * 3), c = mat.color;
  for (let i = 0; i < pos.count; i++) {
    const r = src ? src.getX(i) : 1, g = src ? src.getY(i) : 1, b = src ? src.getZ(i) : 1;
    out[i * 3] = r * c.r; out[i * 3 + 1] = g * c.g; out[i * 3 + 2] = b * c.b;
  }
  geo.setAttribute('color', new THREE.BufferAttribute(out, 3));
  return geo;
}
/** Give every geometry of a batch the same layout, which merging needs: all indexed or none, and the same attributes. A missing colour is filled with white (the
 *  material's own colour shows, as when the part had none), missing normals are computed, anything else missing is zeros. Folded batches always carry colours. */
function sameLayout(geos: THREE.BufferGeometry[], folded: boolean): THREE.BufferGeometry[] {
  if (geos.length < 2) return geos;
  const indexed = geos.every(g => g.index);
  const out = indexed ? geos : geos.map(g => { if (!g.index) return g; const n = g.toNonIndexed(); g.dispose(); return n; });
  const names = new Map<string, { size: number; normalized: boolean }>();
  for (const g of out) for (const [k, a] of Object.entries(g.attributes)) if (!names.has(k)) names.set(k, { size: a.itemSize, normalized: (a as THREE.BufferAttribute).normalized });
  if (folded) names.set('color', { size: 3, normalized: false });
  for (const g of out) {
    for (const [k, { size, normalized }] of names) {
      const a = g.attributes[k] as THREE.BufferAttribute | undefined;
      if (a && a.itemSize === size && a.normalized === normalized && a.array instanceof Float32Array && !(a as unknown as THREE.InterleavedBufferAttribute).isInterleavedBufferAttribute) continue;
      if (!a && k === 'normal') { g.computeVertexNormals(); continue; }
      const n = g.attributes.position.count, f = new Float32Array(n * size);
      if (a) {
        const read = [a.getX, a.getY, a.getZ, a.getW];   // (these denormalise, and also read interleaved attributes)
        for (let i = 0; i < n; i++) for (let j = 0; j < size; j++) f[i * size + j] = j < a.itemSize ? read[j].call(a, i) : 0;
      } else if (k === 'color') f.fill(1);
      g.setAttribute(k, new THREE.BufferAttribute(f, size, false));
    }
    g.morphAttributes = {};
    g.clearGroups();
  }
  return out;
}

/** Scorch a building (burning or burnt) or restore it. */
export function setCharred(g: THREE.Object3D, on: boolean, v = 0) {
  g.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh && !m.userData.fixed && !glows(m)) { if (!m.userData.base) m.userData.base = m.material; m.material = on ? variantOf(m.userData.base, -1) : variantOf(m.userData.base, v); } });
}

// ---------- building models (origin = pad level, +Z is the front) ----------
type Model = (b: B) => void;
const wallMat = (t: number) => [M().wood, M().plaster, M().stone, M().stone][t];
const roofMat = (t: number) => [M().thatch, M().tile, M().slate, M().slate][t];


const cropRows = new Map<number, THREE.Material>();
const cropRow = (c: number) => { let m = cropRows.get(c); if (!m) cropRows.set(c, m = new THREE.MeshStandardMaterial({ color: c, roughness: 1 })); return m; };
const sailcloth = new THREE.MeshStandardMaterial({ color: 0xc3b69a, roughness: .97, side: THREE.DoubleSide });

function nativeFarm(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const x = -1.2, z = -4.4, back = z - 1.5, front = z + 1.5, wide = 4;
  const wall = tier >= 2 ? m.stone : tier >= 1 ? m.plaster : m.wood;
  b.box(wide + .15, .31, 3.17, m.darkstone, x, -.16, z);
  b.piercedWall(wide, 2.40, .28, wall, x, .20, back + .14, [[0, 0, 1.52, 1.78], [-1.23, .95, .38, .56]]);
  b.piercedWall(wide, 2.40, .28, wall, x, .20, front - .14, [[0, 0, 1.30, 1.61]]);
  for (const sign of [-1, 1]) {
    b.box(.27, 2.4, 2.45, wall, x + sign * 1.87, .20, z);
    for (const at of [front - .05, z + .37, back + .05]) {
      b.box(.16, 2.51, .16, m.darkwood, x + sign * 1.94, .10, at);
    }
    for (const face of [front, back]) {
      b.brace(x + sign * 1.87, .68, x + sign * 1.18, 2.37, face, .134, m.darkwood);
      b.box(.19, .40, .25, m.stone, x + sign * 1.35, -.03, face + (face === back ? -.11 : .11));
    }
  }
  for (const face of [front, back]) b.box(wide + .08, .153, .178, m.darkwood, x, 2.36, face);
  b.box(wide - .14, .12, 2.78, m.wood, x, .08, z);
  b.pitchedCover(wide, 3, 1.8 + tier * .20, x, 2.60, z, .45, tier === 0 ? 'thatch' : 'tile', wall);
  b.box(1.47, 1.72, .12, m.door, x, .21, back + .095).material = m.darkwood;
  b.box(1.25, 1.56, .12, m.door, x, .21, front - .092).material = m.darkwood;
  b.box(1.87, .14, .36, m.stoneMat, x, .03, back - .06);
  b.window(x - 1.23, 1.43, back + .12, Math.PI, .33, .50);
  b.box(1.34, .075, .58, art.gravel, x, -.045, back - .50);
  for (const sign of [-1, 1]) {
    for (let i = 0; i < (b.nativeParts?.level === 0 ? 6 : 3); i++) {
      const offset = .30 + i * .23;
      b.rubble(x + sign * offset, -.067, back - .50 - (i % 3) * .17,
        .18 + .026 * (i % 4), .093, .25, 250 + i + sign * 7);
    }
  }
  const sheafX = tier === 0 ? 3.25 : 4.91;
  for (let i = 0; i < (tier === 0 ? 5 : 8); i++) {
    const bx = sheafX + (i % 3 - 1) * .37, bz = -4.07 - Math.floor(i / 3) * .39;
    const height = .57 + .09 * (i % 4);
    b.cyl(.153, .216, height, m.straw, bx, .06, bz, 12).rotation.z = .11 * Math.sin(i * 3);
    b.cyl(.169, .182, .029, m.log, bx, height * .64 + .060, bz, 12);
    b.underplant(bx, height + .014, bz, .157, .121, i + 330, 0xa19156, true);
  }
  if (tier >= 1) {
    const sx = 2.80, sz = -4.25;
    b.cyl(.96, 1.05, .25, m.darkstone, sx, -.015, sz, 24);
    b.cyl(.91, .94, 3.86, tier >= 2 ? m.stone : m.wood, sx, .18, sz, 28);
    for (let i = 0; i < (b.nativeParts?.level === 0 ? 20 : 12); i++) {
      const a = i * Math.PI * 2 / (b.nativeParts?.level === 0 ? 20 : 12);
      const r = .916;
      b.box(.064, 3.81, .10, m.darkwood, sx + Math.sin(a) * r, .23, sz + Math.cos(a) * r, a);
    }
    for (const y of [.37, 1.73, 2.98, 3.97]) b.cyl(.976, .976, .055, m.darkwood, sx, y, sz, 24);
    b.cone(1.11, 1.19, m.slate, sx, 4.01, sz, 22);
    b.cyl(.054, .069, .26, m.iron, sx, 5.18, sz, 10);
    for (const side of [-.24, .24]) {
      const rail = b.box(.062, 2.28, .072, m.darkwood, sx + side, -.02, sz + 1.10);
      rail.rotation.x = -.089;
    }
    for (let i = 0; i < 7; i++) b.box(.49, .053, .061, m.wood, sx, .16 + i * .295, sz + 1.16 - i * .025);
    b.box(.54, .58, .08, m.darkwood, sx, 1.77, sz + .933);
    b.box(.66, .10, .31, m.stone, sx, 1.72, sz + .993);
  }
  if (tier >= 2) {
    const mx = -6.5, mz = 2.8;
    b.cyl(.83, .95, .41, m.darkstone, mx, -.05, mz, 24);
    b.cyl(.50, .79, 3.88, m.plaster, mx, .30, mz, 24);
    b.cyl(.64, .62, .13, m.darkwood, mx, 4.10, mz, 22);
    b.cone(.78, 1.20, m.slate, mx, 4.22, mz, 24);
    b.box(.63, 1.53, .10, m.door, mx, .13, mz + .735).material = m.darkwood;
    b.box(.76, .11, .33, m.stoneMat, mx, .045, mz + .78);
    b.cyl(.127, .131, .41, m.castmetal, mx, 4.17, mz + .665, 12).rotation.x = Math.PI / 2;
    const rotor = new THREE.Group();
    for (let index = 0; index < 4; index++) {
      const sail = new THREE.Group();
      const add = (w: number, h: number, depth: number, mat: THREE.Material, px: number, py: number) => {
        const mesh = new THREE.Mesh(new THREE.BoxGeometry(w, h, depth), mat);
        mesh.position.set(px, py, 0);
        mesh.castShadow = true;
        sail.add(mesh);
      };
      add(.105, 2.24, .092, m.darkwood, 0, 1.08);
      add(.053, 1.64, .060, m.darkwood, .36, 1.41);
      for (let rung = 0; rung < 9; rung++) add(.43, .036, .044, m.wood, .18, .51 + rung * .192);
      const canvas = new THREE.Mesh(new THREE.PlaneGeometry(.318, 1.43), sailcloth);
      canvas.position.set(.187, 1.39, .027);
      canvas.castShadow = true;
      sail.add(canvas);
      sail.rotation.z = Math.PI * index / 2 + .20;
      rotor.add(sail);
    }
    rotor.position.set(mx, 4.21, mz + .94);
    b.g.add(rotor);
    b.spin.push(rotor);
    for (let i = 0; i < 4; i++) b.underplant(mx - .48 + i * .25, .02, mz + .61,
      .19, .25, 511 + i, 0x9b8658, true);
  }
  if (tier === 3) {
    const sx = -4.57, sz = -4.48;
    b.box(2.49, .19, 2.45, m.darkstone, sx, -.09, sz);
    b.box(2.37, .09, 2.38, m.wood, sx, .10, sz);
    for (const dx of [-1.03, 1.03]) for (const dz of [-1.03, 1.03]) {
      b.box(.24, .24, .24, m.stone, sx + dx, .13, sz + dz);
      b.box(.16, 1.92, .17, m.darkwood, sx + dx, .35, sz + dz);
      b.brace(sx + dx, 1.75, sx + dx * .60, 2.21, sz + dz, .10, m.darkwood);
    }
    b.pitchedCover(2.33, 2.31, 1.11, sx, 2.28, sz, .26, 'tile');
    for (let i = 0; i < 3; i++) {
      b.box(.52, .43, .58, m.wood, sx - .71 + i * .65, .19, sz - .51);
      b.box(.06, .46, .62, m.darkwood, sx - .86 + i * .65, .18, sz - .51);
      b.box(.06, .46, .62, m.darkwood, sx - .56 + i * .65, .18, sz - .51);
    }
    b.flag(x, 4.31, z, 1.75);
  }
}

const farm: Model = b => {
  const t = b.t, m = M();
  if (b.nativeParts) {
    b.workedField(10.4, 8.4, 0, 1.4, m.field);
    nativeFarm(b);
  } else {
    b.box(10.4, 0.1, 8.4, m.field, 0, 0.02, 1.4);
    const bm = t >= 2 ? m.stone : t >= 1 ? m.timber : m.wood;
    b.box(4, 2.4, 3, bm, -1.2, 0.2, -4.4); b.gable(4, 3, 1.8 + t * 0.2, t >= 1 ? m.tile : m.thatch, -1.2, 2.6, -4.4, 0.45);   // (behind the fields, which end at z = -2.8)
    b.box(1.5, 1.7, 0.12, m.door, -1.2, 0.2, -5.96);   // the door is in the back wall of the barn, away from the fields: the farm's road leaves from there (see doors.rs)
    if (t >= 1) { b.cyl(0.8, 0.8, 0.9, m.hay, 4.9, 0.1, -3.9, 10); b.cyl(0.65, 0.65, 0.75, m.hay, 4.9, 0.1, -5.4, 10); } else { b.cyl(0.8, 0.8, 0.9, m.hay, 3.2, 0.1, -4.0, 10); b.cyl(0.65, 0.65, 0.75, m.hay, 4.4, 0.1, -4.4, 10); }   // (from tier 1 the silo stands where the bales were, so they move beside it)
    if (t >= 1) { b.cyl(0.95, 1.0, 4.2, t >= 2 ? m.stone : m.wood, 2.8, 0.1, -4.2, 14); b.cone(1.1, 1.0, m.slate, 2.8, 4.3, -4.2, 14); }
    if (t >= 2) {
      b.cyl(0.4, 0.85, 4.2, m.plaster, -6.5, 0.1, 2.8, 12); b.cone(0.75, 1.1, m.thatch, -6.5, 4.3, 2.8, 12);   // (beside the fields, not on them)
      const bl = new THREE.Group(); for (let i = 0; i < 4; i++) { const arm = new THREE.Mesh(new THREE.BoxGeometry(0.18, 3.4, 0.05), m.wood); arm.position.y = 1.7; const w = new THREE.Group(); w.add(arm); w.rotation.z = i * Math.PI / 2; bl.add(w); }
      bl.position.set(-6.5, 4.2, 3.7); b.g.add(bl); b.spin.push(bl);
    }
    if (t === 3) b.flag(-1.2, 4.2, -4.4, 1.8);
  }
  // a bigger farm works more fields: a second beside the first, a third below it and a fourth in the corner (the farm's footprint grows to make room)
  // (painted crops: ripe wheat, leafy greens, ploughed earth; each with a raised row of its own colour every 1.2 units)
  const extra: [number, number, number, number, THREE.Material, number][] = [[5.0, 8.4, 7.9, 1.4, m.wheat, 0xd2ad4c], [10.4, 4.6, 0, 8.0, m.greens, 0x4d7f33], [5.0, 4.6, 7.9, 8.0, m.furrows, 0x6b4a28]];
  for (let i = 0; i < Math.min(3, t); i++) {
    const [w, d, x, z, mat, row] = extra[i];
    if (b.nativeParts) b.workedField(w, d, x, z, m.field);
    else b.box(w, 0.1, d, b.nativeCropRows ? m.field : mat, x, 0.02, z);
    if (!b.nativeCropRows) for (let k = 0; k < Math.floor(d / 1.2); k++) b.box(w - 0.4, 0.06, 0.18, cropRow(row), x, 0.1, z - d / 2 + 0.7 + k * 1.2);   // crop rows
  }
};

const wall: Model = b => {
  if (b.nativeParts) {
    const m = M(), art = landmarkMats(), tier = b.t;
    const height = [2.4, 3.0, 3.8, 4.4][tier], width = [.8, 1.2, 2.2, 2.6][tier], length = 5.4;
    const wall = tier === 0 ? m.wood : m.stone;
    b.box(length, 2.9, width, tier === 0 ? m.earth : m.darkstone, 0, -2.9, 0);
    b.box(length, height, width, wall, 0, 0, 0);
    if (tier === 0) {
      for (let i = 0; i < 15; i++) for (const sign of [-1, 1]) {
        b.box(.061, height - .24, .085, m.darkwood, -.5 * length + (i + .5) * length / 15,
          .146, sign * width * .50);
      }
      b.box(length + .06, .147, width + .124, m.darkwood, 0, height -.093, 0);
    } else {
      for (const sign of [-1, 1]) {
        b.box(length, .238, .138, m.darkstone, 0, .068, sign * width * .50);
        b.box(length, .132, .134, art.limestone, 0, height - .318, sign * width * .50);
        if (tier === 3) {
          for (let i = 0; i < 5; i++) b.box(.632, .954, .273, m.stone, -.5 * length + (i + .5) * length / 5,
            height -.042, sign * (width * .50 -.076));
        } else b.box(length, tier === 1 ? .51 : .71, .256, m.stone, 0, height -.051, sign * (width * .50 -.073));
      }
      b.tileSurface(m.stone, 1.42, 1.61);
    }
    return;
  }
  const t = b.t, h = 2.3 + t * 1.0, L = 5.4, m = M();
  b.box(L, 3, 1.5, t >= 2 ? m.stone : m.earth, 0, -3, 0); // foundation hides uneven ground
  if (t === 0) {   // the basic wall: plain upright planks
    b.box(L, h, 1.0, m.wood, 0, 0, 0); b.box(L + 0.2, 0.2, 1.2, m.darkwood, 0, h, 0);
  } else if (t === 1) { b.box(L, h, 1.2, m.wood, 0, 0, 0); b.box(L + 0.3, 0.25, 1.5, m.darkwood, 0, h, 0); for (const x of [-L / 2, 0, L / 2]) b.box(0.4, h + 0.5, 0.5, m.darkwood, x, 0, 0); }
  else { b.box(L, h, 1.4, m.stone, 0, 0, 0); if (t === 3) { b.battlements(L, 1.4, h, m.stone, 0.55, 5); b.box(L + 0.2, 0.3, 1.6, m.darkstone, 0, h - 0.15, 0); } else b.box(L, 0.3, 1.7, m.darkstone, 0, h, 0); }
};

const tower: Model = b => {
  // every tier has an open walkway on top (archers stand on it: see TOWER_TOP / TOWER_RING in army.ts) and a door at the foot
  const t = b.t, m = M();
  const nativeShaft = (radius: number, height: number, opening: number, stone: THREE.Material) => {
    const courses = Math.ceil(height / (b.nativeParts?.level === 0 ? .401 : .598));
    const count = b.nativeParts?.level === 0 ? 20 : 13, step = Math.PI * 2 / count;
    for (let course = 0; course < courses; course++) {
      const y = -.17 + height * course / courses;
      const outer = radius + .18 * (1 - course / courses);
      const a = y < opening ? -.5 * Math.PI + .36 : -.5 * Math.PI;
      const sweep = y < opening ? Math.PI * 2 - .72 : Math.PI * 2;
      const stagger = y >= opening ? .5 * step * (course % 2) : 0;
      for (let i = 0; i < count; i++) {
        const from = a + stagger + sweep * i / count, to = a + stagger + sweep * (i + 1) / count;
        const tint = .88 + .13 * (Math.sin((i + course * 9.16) * 13.61) * .5 + .5);
        b.voussoir(0, y, 0, outer - .29, outer + .014 * Math.sin(i * 5.86 + course),
          from + .006, to - .006, height / courses - .009, stone, true, tint);
      }
    }
    b.pavedDisc(radius - .29, .094, m.cobble, 0, -.031, 0, 24);
  };
  const door = (z: number, w = 1.0, h = 1.9) => { b.box(w, h, 0.35, m.door, 0, 0, z); b.box(w + 0.35, 0.25, 0.45, m.darkstone, 0, h, z); for (const s of [-1, 1]) b.box(0.15, h, 0.42, m.darkstone, s * (w / 2 + 0.08), 0, z); };
  const parapet = (r: number, y: number, mat: THREE.Material, n = 10) => { for (let i = 0; i < n; i++) { const a = i / n * Math.PI * 2; b.box(0.55, 0.6, 0.45, mat, Math.cos(a) * r, y, Math.sin(a) * r, -a); } };
  // a tower standing in a wall (b.inWall) is its top alone: the platform or walkway, its parapet and roof, at the same heights; the wall's own masonry rises under it
  // to TOWER_FLOOR (render/walls.ts), so there are no legs, ladder, door or lower body
  const low = !b.inWall;
  if (t === 0) {
    if (low) for (const [x, z] of [[-1, -1], [1, -1], [-1, 1], [1, 1]]) b.box(0.3, 5.2, 0.3, m.log, x, -0.2, z);
    b.box(2.9, 0.3, 2.9, m.wood, 0, 4.9, 0);
    for (const [x, z, w, d] of [[0, 1.4, 2.9, 0.15], [0, -1.4, 2.9, 0.15], [1.4, 0, 0.15, 2.9], [-1.4, 0, 0.15, 2.9]]) b.box(w, 0.9, d, m.wood, x, 5.2, z);
    b.slot('roof', { shape: 'pyramid', w: 3.6, y: 6.8, h: 1.6 }, () => b.pyramid(3.6, 3.6, 1.6, m.thatch, 0, 6.8, 0));
    for (const [x, z] of [[-1.3, -1.3], [1.3, -1.3], [-1.3, 1.3], [1.3, 1.3]]) b.box(0.15, 1.6, 0.15, m.log, x, 5.2, z);
    if (low) {
      b.box(1.8, 1.9, 0.12, m.door, 0, 0, 0.98);                                            // boarded door between the front legs
      for (const s of [-0.35, 0.35]) {
        b.box(.08, 5.0, .08, m.darkwood, b.nativeParts ? 1.47 : s, 0, b.nativeParts ? s + .25 : 1.6);
      }
      for (let y = .4; y < 4.9; y += .5) {
        b.box(.7, .06, .06, m.darkwood, b.nativeParts ? 1.47 : 0, y, b.nativeParts ? .25 : 1.6,
          b.nativeParts ? Math.PI / 2 : 0);
      }
      if (b.nativeParts) {
        for (const s of [-1, 1]) for (const z of [-1, 1]) {
          b.rubble(s, -.027, z, .433, .156, .418, 681 + s + z);
          b.brace(s, 2.45, s * .18, 4.86, z, .151, m.darkwood);
        }
        b.box(1.944, 1.736, .139, m.wood, 0, .027, -.929);
        for (const x of [-.918, .918]) b.box(.131, 1.736, 1.93, m.wood, x, .027, .031);
        b.box(2.07, .147, 2.06, m.darkwood, 0, 1.793, .015);
      }
    }
  } else if (t === 1) {
    if (low) {
      if (b.nativeParts) nativeShaft(1.70, 4.47, 1.83, landmarkMats().limestone);
      else b.cyl(1.7, 1.9, 4.6, m.stone, 0, -0.2, 0, 14);
    }
    b.cyl(2.1, 2.1, 0.4, m.darkwood, 0, 4.2, 0, 14);
    parapet(1.95, 4.6, m.wood, 12);
    for (const [x, z] of [[-1.5, -1.5], [1.5, -1.5], [-1.5, 1.5], [1.5, 1.5]]) b.box(0.16, 1.8, 0.16, m.log, x, 4.6, z);
    b.slot('roof', { shape: 'pyramid', w: 4.4, y: 6.4, h: 1.7 }, () => b.pyramid(4.4, 4.4, 1.7, m.tile, 0, 6.4, 0));
    if (low) { door(2.0); b.window(0, 3.0, 1.74, 0, 0.3, 0.6); }
  } else {
    const r = t === 2 ? 1.8 : 2.2, H = t === 2 ? 7.2 : 9;
    if (low) {
      if (b.nativeParts) nativeShaft(r, H - .1, 1.96, landmarkMats().limestone);
      else b.cyl(r, r + 0.35, H, m.stone, 0, -0.3, 0, 16);
    }
    b.cyl(r + 0.35, r + 0.45, 0.5, m.darkstone, 0, H - 0.4, 0, 16);
    parapet(r + 0.3, H + 0.1, m.stone);
    b.cyl(r * 0.6, r * 0.7, 1.2, m.stone, 0, H, 0, 12);   // a stair turret in the middle; the ring round it is the walkway
    b.slot('roof', { shape: 'cone', r: r * 0.75, y: H + 1.2, h: 2.2, flag: t === 3 ? 1 : 0 }, () => { b.cone(r * 0.75, 2.2, m.slate, 0, H + 1.2, 0, 12); if (t === 3) b.flag(0, H + 3, 0, 2.2); });
    if (low) { door(r + 0.3, 1.1, 2.1); for (const y of [3.6, 5.2]) b.window(0, y, r + 0.12, 0, 0.35, 0.8); }
  }
  if (b.nativeParts) {
    const art = landmarkMats();
    const top = [5.20, 4.60, 7.30, 9.10][t], rim = [1.32, 1.79, 1.99, 2.39][t];
    for (let i = 0; i < 12; i++) {
      const angle = Math.PI * i / 6;
      b.box(.202, .237, .402, t >= 2 ? art.limestone : m.wood, Math.sin(angle) * rim,
        top - .381, Math.cos(angle) * rim, angle);
    }
    if (low) {
      const front = [1.0, 2.0, 2.1, 2.5][t];
      b.box(1.43, .119, .412, m.darkstone, 0, -.012, front + .115);
      if (t >= 1) {
        const archY = t === 1 ? 1.64 : 1.826;
        b.arcadeArch(0, archY, front + .179, t === 1 ? .515 : .580, .252, art.limestone);
        for (const sign of [-1, 1]) b.box(.175, archY, .339, art.limestone, sign * .644, .013, front + .041);
        b.underplant(.861, .011, front - .041, .231, .244, 781, 0xad9a7a, false);
      }
    }
  }
};

function nativeWoodcutter(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const face = 1.0, back = -1.60, centre = -.30, width = 3.2;
  const floor = tier > 0 ? .18 : .055, high = 2.0 + tier * .105;
  const wall = tier >= 2 ? m.plaster : m.wood;
  b.box(width + .19, floor + .15, 2.71, m.darkstone, -.2, -.15, centre);
  b.piercedWall(width, high, .23, wall, -.2, floor, face - .115, [[.20, 0, .87, 1.51], [-.91, .86, .47, .56]]);
  b.rearWall(width, high, .23, wall, -.2, floor, back + .115);
  for (const side of [-1, 1]) {
    const x = -.2 + side * 1.50;
    b.box(.23, high, 2.17, wall, x, floor, centre);
    b.box(.18, high + .07, .19, m.darkwood, x, floor - .04, face -.034);
    b.brace(x, floor + .26, x - side * .43, floor + high - .14, face - .018, .112, m.wood);
    b.box(.14, .14, 2.61, m.darkwood, x, floor + high - .12, centre);
  }
  b.box(3.00, .074, 2.39, m.wood, -.20, floor - .07, centre);
  b.window(-1.11, floor + 1.14, face - .13, 0, .34, .44);
  b.box(.83, 1.45, .103, m.door, 0, floor + .02, face - .095).material = m.darkwood;
  b.box(1.09, .11, .33, m.wood, .02, floor - .06, face + .04);
  b.pitchedCover(width, 2.60, 1.20 + tier * .19, -.20, floor + high, centre, .38,
    tier === 0 ? 'thatch' : tier >= 3 ? 'shingle' : 'tile', wall);
  if (tier >= 2) {
    b.chimney(.80, floor + high + .35, -.81, 1.51, m.darkstone);
    b.box(.72, .11, .71, m.stone, .80, floor + high + 1.78, -.81);
  }
  // Stack supported by timber dogs, with the cut ends visible from the path.
  const stackX = 2.30, stackZ = -.68;
  for (const x of [1.73, 2.82]) b.box(.11, .15, 1.93, m.darkwood, x, -.01, stackZ);
  for (let row = 0; row < 3; row++) for (let i = 0; i < 3 - row; i++) {
    const seed = i + row * 4;
    const x = stackX + (i + row * .5 - 1) * .43;
    const radius = .211 + .024 * Math.sin(seed * 3.1);
    b.cutLog(1.58 + .14 * Math.sin(seed * 6.01), radius, x,
      .34 + row * .343, stackZ + .09 * Math.cos(seed * 4.12), .032 * Math.sin(seed * 4.17), seed);
  }
  if (tier >= 1) {
    for (const x of [1.57, 3.15]) for (const z of [-1.57, .25]) b.box(.118, 1.89, .125, m.darkwood, x, .01, z);
    b.box(1.88, .10, 2.07, tier >= 3 ? m.slate : m.wood, stackX, 1.99, stackZ).rotation.z = -.13;
    b.brace(3.12, 1.46, 2.71, 1.89, .25, .079, m.wood);
    b.brace(1.61, 1.49, 1.99, 1.95, .25, .079, m.wood);
  }
  b.cyl(.285, .389, .47, m.bark, -2.13, .015, 1.52, 18);
  b.cyl(.274, .276, .018, m.log, -2.13, .475, 1.52, 18);
  b.box(.051, .64, .051, m.wood, -2.12, .48, 1.50).rotation.z = -.365;
  b.box(.20, .116, .072, m.castmetal, -2.03, .485, 1.50).rotation.z = -.33;
  for (const [i, x] of [-2.64, -2.47, -1.84, -1.64].entries()) {
    b.cutLog(.36 + i * .027, .068 + i * .008, x, .11, 1.83 + .08 * (i % 3), 1.35 + i * .43, 40 + i);
  }
  if (tier === 3) {
    b.table(-1.40, -1.86, 1.24, .45, .68);
    for (let i = 0; i < 4; i++) b.box(.93, .067, .41, m.wood, -1.38 + .02 * (i % 2), .75 + i * .068, -1.85);
  }
  b.box(1.16, .048, .56, art.gravel, .02, -.027, face + .38);
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 8 : 4); i++) {
    const x = -2.73 + .24 * i, z = 1.99 + .22 * Math.sin(i * 5.18);
    b.underplant(x, .023, z, .13, .14, 591 + i, 0x9b8658, true);
  }
}

const woodcutter: Model = b => {
  if (b.nativeParts) { nativeWoodcutter(b); return; }
  const t = b.t, m = M();
  b.box(3.2, 2, 2.6, t >= 1 ? m.timber : m.wood, -0.2, 0, -0.3); b.gable(3.2, 2.6, 1.3 + t * 0.2, t >= 1 ? m.tile : m.thatch, -0.2, 2, -0.3, 0.35);
  b.box(0.8, 1.4, 0.12, m.door, 0, 0, 1.03);
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3 - i; j++) { b.logH(2.2, 0.28, m.log, 2.1, 0.28 + i * 0.5, -1 + j * 0.58 + i * 0.29, 'x'); }
  b.cyl(0.55, 0.6, 0.7, m.log, -2.3, 0, 1.6, 10); b.box(0.12, 0.9, 0.12, m.darkwood, -2.2, 0.7, 1.6);
  if (t >= 2) b.chimney(0.8, 2.4, -0.8);
};

/** A forester's hut: a small timber cabin with a sapling bed, a wheelbarrow and a few young trees. */
function nativeForester(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const x = -.3, z = -.4, front = .75, rear = -1.55, floor = .10 + tier * .038;
  const high = 1.76 + tier * .13, width = 2.8;
  const wall = tier >= 2 ? m.plaster : m.wood;
  b.box(width + .17, floor + .12, 2.43, m.darkstone, x, -.12, z);
  b.piercedWall(width, high, .23, wall, x, floor, front - .115, [[0, 0, .74, 1.34], [.86, .73, .43, .48]]);
  b.rearWall(width, high, .22, wall, x, floor, rear + .11);
  for (const sign of [-1, 1]) {
    const edge = x + sign * 1.29;
    b.box(.23, high, 1.86, wall, edge, floor, z);
    b.box(.156, high + .06, .16, m.darkwood, edge, floor, front - .035);
    b.brace(edge, floor + .29, edge - sign * .35, floor + high - .14, front - .014, .093, m.darkwood);
  }
  b.box(width - .18, .07, 2.12, m.wood, x, floor - .07, z);
  b.window(x + .86, floor + .97, front - .103, 0, .31, .37);
  b.box(.71, 1.30, .11, m.door, x, floor + .018, front - .085).material = m.darkwood;
  b.box(.91, .073, .37, m.wood, x, floor - .046, front + .042);
  b.pitchedCover(width, 2.3, 1.18 + tier * .16, x, floor + high, z, .33,
    tier === 0 ? 'thatch' : tier === 3 ? 'shingle' : 'tile', wall);
  if (tier >= 2) {
    b.chimney(.49, floor + high + .64, -.75, 1.13, m.darkstone);
    b.box(.73, .105, .69, m.stone, .49, floor + high + 1.71, -.75);
  }

  const plants = tier === 0 ? 5 : tier === 1 ? 7 : 9;
  const bedX = 1.90, bedZ = -.04, bedW = .90, bedD = 2.16;
  b.box(bedW, .095, bedD, art.soil, bedX, .04, bedZ);
  for (const side of [-1, 1]) {
    b.box(.087, .13, bedD + .13, m.darkwood, bedX + side * bedW / 2, .02, bedZ);
    b.box(bedW, .13, .091, m.darkwood, bedX, .02, bedZ + side * (bedD / 2 + .02));
  }
  for (let i = 0; i < plants; i++) {
    const sx = bedX - .21 + (i % 2) * .414, sz = bedZ - .83 + Math.floor(i / 2) * .414;
    const tall = .35 + .074 * ((i * 3) % 7);
    b.cyl(.011, .024, tall, m.bark, sx, .12, sz, 9);
    for (let shoot = 0; shoot < 4; shoot++) {
      const a = i * 1.73 + shoot * 2.5;
      const y = .16 + tall * (.38 + shoot * .14);
      const length = (.13 + (i % 3) * .023) * (1 - shoot * .13);
      const dx = Math.cos(a) * length, dz = Math.sin(a) * length;
      const limb = b.logH(length, .012, m.bark, sx + dx * .5, y, sz + dz * .5);
      limb.rotation.y = -a;
      b.underplant(sx + dx, y - .022, sz + dz, length + .035, .12 + .023 * shoot,
        812 + i * 13 + shoot, 0x778451);
    }
  }
  if (tier >= 1) {
    const bx = 2.75, bz = -.74;
    b.cyl(.239, .206, .56, m.wood, bx, .03, bz, 15);
    for (const y of [.14, .43]) b.cyl(.249, .252, .032, m.iron, bx, y, bz, 15);
    b.cyl(.214, .214, .02, art.basin, bx, .552, bz, 15);
    b.box(.083, .76, .09, m.darkwood, bx, .02, bz - .40);
    b.box(.105, .086, .40, m.wood, bx, .66, bz - .23).rotation.x = -.105;
  }
  if (tier >= 2) {
    const bx = 2.77;
    for (let i = 0; i < 3; i++) {
      b.box(.46, .05, .43, art.soil, bx, .24, -.25 + i * .50);
      for (const dx of [-.24, .24]) {
        b.box(.059, .102, .49, m.wood, bx + dx, .21, -.25 + i * .50);
        b.box(.061, .19, .062, m.darkwood, bx + dx, .027, -.25 + i * .50);
      }
      b.underplant(bx, .29, -.25 + i * .50, .17, .15, 229 + i, 0xa39a5d);
    }
  }
  if (tier === 3) {
    for (let i = 0; i < 4; i++) b.box(.076, .83, .081, m.darkwood, 1.40 + i * .33, .11, -1.34);
    for (const y of [.36, .76]) b.box(1.11, .049, .055, m.wood, 1.89, y, -1.34);
  }
  b.box(1.14, .042, .66, art.gravel, x, -.018, front + .31);
  for (let i = 0; i < 6; i++) b.rubble(x + Math.sin(i * 3.73) * .43,
    -.06, front + .36 + .10 * i, .14 + .056 * (i % 3), .085, .20, 220 + i);
}

const forester: Model = b => {
  if (b.nativeParts) { nativeForester(b); return; }
  const t = b.t, m = M();
  b.box(2.8, 1.8, 2.3, t >= 1 ? m.timber : m.wood, -0.3, 0, -0.4); b.gable(2.8, 2.3, 1.2 + t * 0.2, t >= 1 ? m.tile : m.thatch, -0.3, 1.8, -0.4, 0.35);
  b.box(0.7, 1.3, 0.12, m.door, -0.3, 0, 0.78);
  for (let i = 0; i < 4; i++) b.tree(i % 3, 0.17 + (i % 2) * 0.05, 1.9 + (i % 2) * 0.5, 0, -1 + i * 0.55, i * 1.7);   // young trees of the forest's kinds
  b.box(0.9, 0.35, 0.6, m.wood, -2.3, 0.3, 1.5); b.cyl(0.22, 0.22, 0.08, m.iron, -2.3, 0.22, 1.9, 10).rotation.x = Math.PI / 2; b.box(0.08, 0.08, 0.9, m.darkwood, -2.3, 0.5, 2.2);
  if (t >= 2) b.chimney(0.6, 2.2, -0.9);
};

function nativeSawmill(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const platform = .23, height = 2.76 + .13 * tier;
  const front = 1.53, rear = -1.57;
  b.box(5.43, .23, 3.64, m.darkstone, 0, -.10, -.01);
  for (let i = 0; i < 10; i++) {
    const plank = b.box(5.16 + .10 * Math.sin(i * 3.7), .10, .34, i % 4 === 0 ? m.darkwood : m.wood,
      0, platform - .091, -.01 - 1.51 + i * .336);
    plank.rotation.y = Math.sin(i * 4.3) * .003;
  }
  for (const x of [-2.35, 0, 2.35]) for (const z of [front, rear]) {
    if (x === 0 && z === front) continue;
    b.rubble(x, .07, z, .40, .31, .45, Math.round(x * 13 + z * 7));
    b.box(.21, height - .36, .21, m.darkwood, x, .36, z);
    const inward = x === 0 ? .55 : -Math.sign(x) * .64;
    b.brace(x, height - .76, x + inward, height - .11, z, .13, m.darkwood);
  }
  for (const z of [front, rear]) b.box(5.10, .21, .22, m.darkwood, 0, height - .20, z);
  for (const x of [-2.35, 0, 2.35]) b.box(.175, .18, 3.40, m.darkwood, x, height - .19, -.01);
  b.pitchedCover(5.4, 4.0, 1.46 + tier * .105, 0, height, -.03, .44,
    tier === 0 ? 'thatch' : tier === 3 ? 'shingle' : 'tile');
  if (tier >= 2) {
    for (let i = 0; i < 9; i++) b.box(.53, 1.32, .09, m.wood, -2.13 + i * .532, .25, rear - .054);
    b.box(4.99, .13, .14, m.darkwood, 0, 1.50, rear - .078);
  }
  b.box(2.07, .054, .49, art.gravel, .17, -.030, front + .49);
  for (let i = 0; i < 4; i++) b.rubble(-.65 + .47 * i, -.028, front + .31,
    .46, .14, .29, 622 + i);
  const carriage = .09;
  for (const z of [-.47, .37]) {
    b.box(4.03, .15, .12, m.darkwood, .04, .72, z);
    b.box(3.97, .035, .063, m.iron, .04, .88, z);
    for (const x of [-1.45, .05, 1.5]) {
      b.box(.15, .53, .17, m.darkwood, x, platform, z);
      b.box(.18, .11, .143, m.wood, x, .86, z);
    }
  }
  for (let i = 0; i < 5; i++) b.box(.123, .081, .97, m.darkwood, -.96 + i * .47, .73, -.05);
  b.cutLog(1.81, .244, -.76, 1.08, -.04, Math.PI / 2 + .055, 702);
  b.cutLog(.53, .239, .46, 1.075, -.045, Math.PI / 2, 710);
  for (const z of [-.57, .51]) {
    b.box(.144, 1.68, .132, m.darkwood, carriage, .84, z);
    for (const y of [1.01, 2.36]) b.box(.20, .099, .17, m.iron, carriage, y, z);
  }
  b.box(.14, .16, 1.16, m.darkwood, carriage, 2.38, -.03);
  b.box(.11, .10, 1.08, m.darkwood, carriage, 1.30, -.03);
  b.box(.064, 1.12, .026, m.castmetal, carriage + .022, 1.32, -.027);
  for (let y = 1.37; y < 2.38; y += .091) {
    b.box(.036, .045, .023, m.iron, carriage + .06, y, -.027).rotation.z = -.45;
  }
  if (tier > 0) {
    const drive = new THREE.Group(), hubY = 1.42, r = 1.06;
    drive.position.set(3.04, hubY, -.78);
    drive.rotation.y = Math.PI / 2;
    for (const side of [-1, 1]) {
      const rim = new THREE.Mesh(new THREE.TorusGeometry(r, .082, 7, 28), m.darkwood);
      rim.position.z = side * .11;
      drive.add(rim);
      for (let k = 0; k < 6; k++) {
        const a = k * Math.PI / 3;
        const piece = new THREE.Mesh(new THREE.BoxGeometry(.091, .99, .087), m.wood);
        piece.position.set(Math.sin(a) * .52, Math.cos(a) * .52, side * .12);
        piece.rotation.z = -a;
        drive.add(piece);
      }
    }
    const hub = new THREE.Mesh(new THREE.CylinderGeometry(.19, .21, .47, 12).rotateX(Math.PI / 2), m.iron);
    drive.add(hub);
    drive.traverse(piece => { if (piece instanceof THREE.Mesh) piece.castShadow = true; });
    b.g.add(drive);
    b.spin.push(drive);
    b.logH(.90, .10, m.darkwood, 2.746, hubY, -.78);
    b.box(.17, hubY + .15, .29, m.darkwood, 3.26, .06, -.78);
  }
  for (let i = 0; i < 5 + tier; i++) {
    const y = .126 + (i % 5) * .093;
    b.box(1.72 + .18 * Math.sin(i * 5.17), .079, .40, i % 4 ? m.wood : m.log,
      2.57 + .08 * (i % 3), y, 2.00 + Math.floor(i / 5) * .43, .04 * Math.sin(i * 2.7));
  }
  for (let i = 0; i < 3; i++) b.cutLog(1.63 + i * .15, .19 + .025 * i, -3.1,
    .22 + (i === 2 ? .30 : 0), -1.10 + .35 * (i % 2), Math.PI / 2, 661 + i);
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 14 : 6); i++) {
    const x = .15 + Math.sin(i * 7.83) * 1.74, z = 1.24 + Math.cos(i * 4.12) * .21;
    b.box(.071 + .025 * (i % 3), .018, .027, m.log, x, platform + .006, z, i * .51);
  }
}

const sawmill: Model = b => {
  if (b.nativeParts) { nativeSawmill(b); return; }
  const t = b.t, m = M();
  for (const [x, z] of [[-2.4, -1.6], [2.4, -1.6], [-2.4, 1.6], [2.4, 1.6]]) b.box(0.35, 2.6, 0.35, m.darkwood, x, 0, z);
  b.gable(5.4, 4, 1.6, t >= 1 ? m.tile : m.thatch, 0, 2.6, 0, 0.5);
  b.box(4.4, 0.7, 1, m.wood, 0, 0, 0);
  // the saw: a round blade half sunk in the bench through a slot, with its teeth and hub, and a log half way through it
  const blade = b.cyl(0.62, 0.62, 0.04, m.castmetal, 0.4, 0, 0, 28); blade.rotation.x = Math.PI / 2; blade.position.y = 0.72;
  for (let k = 0; k < 18; k++) { const a = (k / 18) * Math.PI; const tooth = b.box(0.07, 0.1, 0.045, m.castmetal, 0.4 + Math.cos(a) * 0.65, 0.72 + Math.sin(a) * 0.65 - 0.05, 0); tooth.rotation.z = a + 0.5; }
  const hub = b.cyl(0.12, 0.12, 0.16, m.darkwood, 0.4, 0, 0, 10); hub.rotation.x = Math.PI / 2; hub.position.y = 0.72;
  b.box(0.5, 0.08, 0.2, m.darkwood, 0.4, 0.7, 0);   // the slot's lips
  b.logH(1.6, 0.24, m.log, -0.55, 0.94, 0.02, 'x');
  for (let i = 0; i < 3; i++) { b.logH(3.4, 0.35, m.log, -3.2, 0.35 + (i % 2) * 0.62, -2 + i * 0.7, 'x'); }
  for (let i = 0; i < 5; i++) b.box(2.6 - (i % 2) * 0.3, 0.12, 0.8 - (i % 3) * 0.08, m.wood, 3.2 + (i % 2) * 0.12, 0.1 + i * 0.14, 2.2 + ((i * 7) % 3 - 1) * 0.05).rotation.y = ((i * 5) % 3 - 1) * 0.04;   // sawn boards, stacked
  if (t >= 1) { const wheel = new THREE.Group(); const rim = new THREE.Mesh(new THREE.TorusGeometry(1.5, 0.12, 6, 16), m.darkwood); wheel.add(rim); for (let i = 0; i < 6; i++) { const sp = new THREE.Mesh(new THREE.BoxGeometry(0.1, 3, 0.1), m.darkwood); sp.rotation.z = i * Math.PI / 3; wheel.add(sp); } wheel.rotation.y = Math.PI / 2; wheel.position.set(3.8, 1.6, -1); b.g.add(wheel); b.spin.push(wheel); }
};

function nativeQuarry(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  b.pavedDisc(3.43, .14, art.gravel, .11, -.09, -.12, 43, .16);
  for (const [x, z, w, h, d, seed] of [
    [-2.30, -.92, 1.85, .92, 1.38, 21], [-1.62, -2.13, 1.46, 1.46, 1.28, 29],
    [-.59, -2.63, 1.45, 1.25, 1.15, 33], [.59, -2.32, 1.55, 1.11, 1.29, 35],
    [1.71, -2.15, 1.61, .87, 1.07, 41], [2.67, -1.02, 1.32, .75, .91, 47],
  ] as const) {
    b.scarredRock(x, -.065, z, w, h, d, seed, seed % 3 === 0 ? art.wet : m.rock);
    b.scarredRock(x + .24, .10, z + .59, w * .63, h * .33, d * .59, seed + 2, art.wet);
  }
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 23 : 12); i++) {
    const angle = 2.12 + ((i * 13) % 29) * .13;
    const distance = 1.60 + .13 * (i % 9);
    const x = Math.sin(angle) * distance, z = Math.cos(angle) * distance;
    const size = .13 + .039 * (i % 6);
    b.scarredRock(x, -.035, z, size, size * .63, size * .85, i + 89, i % 4 ? m.rock : art.wet);
    if (i % 5 === 0) b.underplant(x + .18, .018, z + .15, .16, .225, 583 + i, 0x9b9471, true);
  }
  // Two braced trestles carry the head beam and the lower winding drum.
  const headY = 3.13 + .18 * tier, craneZ = -.46;
  for (const side of [-1, 1]) {
    const x = side * 1.15;
    b.rubble(x, -.035, craneZ, .54, .24, .62, 701 + side);
    const leg = b.box(.23, headY, .215, m.darkwood, side * .96, .18, craneZ);
    leg.rotation.z = side * .12;
    b.brace(side * 1.09, .40, side * .64, 1.92, craneZ + .135, .154, m.wood);
    b.box(.18, .87, .18, m.wood, x, .19, craneZ - .37).rotation.x = .52;
    b.box(.34, .15, .33, m.iron, side * .78, headY - .02, craneZ);
  }
  b.box(2.07, .235, .26, m.darkwood, 0, headY + .15, craneZ);
  b.logH(2.28, .092, m.iron, 0, 1.13, craneZ + .07);
  b.logH(.68, .21, m.darkwood, .08, 1.13, craneZ + .07);
  for (let w = 0; w < 6; w++) b.logH(.030, .226, m.straw, -.20 + .092 * w, 1.13, craneZ + .07);
  for (const x of [-.19, .22]) {
    b.cyl(.013, .013, headY - .99, m.straw, x, 1.09, craneZ + .15, 8);
    b.logH(.11, .13, m.darkwood, x, headY + .08, craneZ + .04);
  }
  b.box(.64, .19, .58, m.wood, .23, .86, craneZ + .17);
  for (const x of [-.04, .51]) b.box(.067, .53, .059, m.iron, x, .98, craneZ + .17);
  b.scarredRock(.23, 1.04, craneZ + .18, .42, .28, .45, 799);
  const crank = b.box(.054, .51, .060, m.iron, 1.16, .99, craneZ + .09);
  crank.rotation.x = .48;
  b.logH(.22, .051, m.wood, 1.26, 1.42, craneZ + .21);

  for (const [i, x] of [-1.78, -1.14, -.49, .15].entries()) {
    b.rubble(x, -.037, 1.53 + .15 * Math.sin(i * 3.12), .56, .28 + .03 * (i % 3), .66, 419 + i);
    if (tier >= 1 && i < 2) b.rubble(x + .047, .23, 1.57, .51, .24, .58, 454 + i);
  }
  b.box(1.09, .064, .45, art.gravel, 1.76, -.046, 2.46);
  if (tier >= 1) {
    const sx = 2.32, sz = 1.60;
    for (const dx of [-.64, .64]) for (const dz of [-.42, .42]) {
      b.box(.125, 1.57, .126, m.darkwood, sx + dx, -.017, sz + dz);
    }
    b.box(1.53, .09, 1.09, tier >= 2 ? m.tile : m.wood, sx, 1.60, sz).rotation.x = -.20;
    b.table(sx, sz, 1.03, .61, .78);
    for (let i = 0; i < 5; i++) b.box(.173, .037, .059, m.iron, sx - .33 + i * .165,
      .88, sz + .11, i * .12);
  }
  if (tier >= 3) for (let i = 0; i < 4; i++) b.rubble(-2.51 + .49 * (i % 2), -.034 + Math.floor(i / 2) * .26,
    2.32, .45, .26, .49, 492 + i);
}

const quarry: Model = b => {
  if (b.nativeParts) { nativeQuarry(b); return; }
  const t = b.t, m = M();
  b.cyl(3.6, 3.9, 0.15, m.rock, 0, -0.05, 0, 18);
  for (const [x, z, s] of [[-2.2, 1.6, 1], [2, 2, 0.8], [-1, -2.4, 1.2], [2.6, -1.4, 0.9]] as const) b.box(1.4 * s, 1 * s, 1.1 * s, m.stone, x, 0.1, z, x);
  for (const sx of [-1, 1]) { const leg = b.box(0.22, 4.4, 0.22, m.darkwood, sx * 1.1, 0, 0); leg.rotation.z = -sx * 0.22; }
  b.box(2.8, 0.22, 0.22, m.darkwood, 0, 4.2, 0); b.box(0.04, 2.4, 0.04, m.darkwood, 0.3, 1.8, 0); b.box(0.7, 0.55, 0.7, m.stone, 0.3, 1.2, 0);
  b.box(1.4, 0.7, 0.9, m.wood, 3, 0.25, -2.2); for (const x of [2.5, 3.5]) b.cyl(0.28, 0.28, 0.1, m.iron, x, 0.15, -1.7, 10).rotation.x = Math.PI / 2;
  if (t >= 1) { b.box(2.6, 1.8, 2.2, t >= 2 ? m.stone : m.wood, -3, 0, -1.8); b.gable(2.6, 2.2, 1, m.tile, -3, 1.8, -1.8); }
};

function nativeClaypit(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  b.pavedDisc(3.12, .10, art.soil, -.47, -.10, -.58, 38, .11);
  b.pavedDisc(1.47, .049, m.wallow, -.49, -.039, -.73, 31, .12).scale.z = .79;
  // Successive cuts expose drier clay above the darker floor of the dig.
  for (const [x, z, width, height, depth, seed] of [
    [-2.45, -.94, .95, .53, 1.80, 71], [-2.05, -2.05, 1.51, .84, 1.58, 79],
    [-.86, -2.29, 1.65, 1.13, 1.27, 85], [.44, -2.16, 1.44, .91, 1.36, 91],
    [1.46, -1.73, 1.26, .69, 1.14, 95], [1.75, -.61, .85, .49, 1.54, 101],
  ] as const) {
    b.scarredRock(x, -.087, z, width, height, depth, seed, art.clayBank).rotation.y *= .28;
    b.scarredRock(x - .08, height * .35, z + .23, width * .93, height * .36, depth * .78,
      seed + 5, art.clayBank).rotation.y *= .21;
    b.scarredRock(x + .22, -.018, z + .49, width * .51, height * .23, depth * .41, seed + 8, art.clayBank);
  }
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 17 : 8); i++) {
    const side = i % 2 ? 1 : -1;
    const x = -.48 + side * (.93 + .14 * (i % 7)), z = -.44 - .061 * i + .36 * Math.sin(i * 6.14);
    const size = .10 + .049 * (i % 5);
    b.scarredRock(x, -.018, z, size, size * .48, size * .81, 60 + i, art.clayBank);
  }
  for (const [x, z, seed] of [[-2.85, -.70, 31], [-2.10, -2.49, 41], [.95, -2.65, 53], [1.98, -.93, 61]]) {
    b.underplant(x, .031, z, .185, .19, seed, 0x9b9471, true);
  }
  // The ramp stays open at both ends and is supported by three low crosspieces.
  for (const z of [.38, .88, 1.38]) b.box(1.03, .15, .16, m.darkwood, -.69, -.023, z);
  for (let i = 0; i < 6; i++) {
    b.box(.139, .069, 1.64 + .04 * (i % 3), m.wood, -1.073 + .152 * i, .12, .89).rotation.x = -.105;
  }
  for (const z of [.31, .66, 1.02, 1.38]) b.box(.89, .042, .058, m.darkwood,
    -.693, .19 + .105 * (z - .89), z);
  for (const x of [-1.46, .10]) {
    for (const z of [.61, 1.19]) b.box(.09, .38, .10, m.darkwood, x, -.025, z);
    for (const y of [.034, .188]) b.box(.073, .12, 1.01, m.wood, x, y, .89);
  }
  b.box(.055, .91, .062, m.wood, 1.06, .048, -.65).rotation.z = -.26;
  b.box(.24, .24, .068, m.iron, 1.03, .021, -.64).rotation.z = -.26;
  b.box(.23, .052, .07, m.darkwood, 1.19, .928, -.65);

  const rackX = -2.51, rackZ = 1.92;
  for (const dx of [-.67, .67]) for (const dz of [-.63, .63]) {
    b.rubble(rackX + dx, -.037, rackZ + dz, .25, .16, .28, 341 + dx + dz);
    b.box(.132, 1.56, .139, m.darkwood, rackX + dx, .10, rackZ + dz);
  }
  b.pitchedCover(1.89, 1.91, .47 + tier * .065, rackX, 1.66, rackZ, .21, tier < 2 ? 'thatch' : 'tile');
  for (const dx of [-.67, .67]) {
    b.brace(rackX + dx, 1.17, rackX + dx * .49, 1.58, rackZ + .63, .083, m.wood);
  }
  for (let shelf = 0; shelf < Math.min(3, 2 + tier); shelf++) {
    const y = .37 + .383 * shelf;
    for (const z of [1.41, 2.43]) b.box(1.47, .076, .087, m.darkwood, rackX, y - .056, z);
    for (let i = 0; i < 8; i++) b.box(.15, .064, 1.05, m.wood, rackX - .60 + .171 * i, y, rackZ);
    for (let i = 0; i < 12 - shelf; i++) {
      b.box(.218, .076 + .009 * (i % 2), .171, i % 5 ? m.clay : m.mud,
        rackX + .28 * ((i % 4) - 1.5), y + .064, rackZ + .255 * (Math.floor(i / 4) - 1),
        Math.sin(i * 10.1 + shelf) * .10);
    }
  }
  const sx = 2.39, sz = 1.99, base = .13, height = 1.64 + tier * .10, doorZ = 2.92;
  const wall = tier >= 2 ? m.mud : m.wood;
  b.box(2.42, base, 1.96, m.stone, sx, -.025, sz);
  b.box(2.24, height, .132, wall, sx, base, sz - .89);
  for (const x of [sx - 1.08, sx + 1.08]) b.box(.13, height, 1.79, wall, x, base, sz);
  b.piercedWall(2.22, height, .16, wall, sx, base, doorZ, [
    [-.34, 0, .72, 1.45],
  ]);
  for (const dx of [-1.09, -.75, .07, 1.09]) b.box(.128, height + .07, .19, m.darkwood,
    sx + dx, base - .026, doorZ + .022);
  b.box(.93, .12, .24, m.darkwood, sx - .34, base + 1.43, doorZ + .026);
  b.box(.92, .076, .29, m.stone, sx - .34, .017, doorZ + .18);
  b.pitchedCover(2.45, 2.02, .83 + tier * .095, sx, base + height, sz, .26,
    tier > 0 ? 'tile' : 'thatch', wall);
  if (tier >= 1) b.brace(sx + .23, base + .17, sx + 1.07, base + height - .14, doorZ + .12, .095, m.wood);

  const troughX = .65, troughZ = 3.28;
  for (const x of [troughX - .44, troughX + .44]) b.box(.13, .21, .71, m.darkwood, x, .005, troughZ);
  b.box(1.21, .09, .66, m.wood, troughX, .19, troughZ);
  for (const dz of [-.321, .321]) b.box(1.28, .225, .066, m.wood, troughX, .253, troughZ + dz);
  for (const dx of [-.594, .594]) b.box(.075, .224, .66, m.darkwood, troughX + dx, .253, troughZ);
  b.box(1.10, .027, .562, m.wallow, troughX, .345, troughZ);
  b.scarredRock(-.51, .02, 2.19, .41, .12, .29, 178, art.clayBank);
  if (tier >= 3) b.table(.94, 2.22, .76, .52, .69);
}

const claypit: Model = b => {
  if (b.nativeParts) { nativeClaypit(b); return; }
  const m = M(), t = b.t;
  // a square-cut digging: a bank of earth round a wet clay floor, stepped clay faces behind it and a plank ramp down from the front
  b.box(4.6, 0.1, 3.4, m.earth, -0.5, -0.04, -0.6, 0.08);
  b.box(3.8, 0.16, 2.6, m.clay, -0.5, 0.0, -0.6, 0.08);
  for (const [w, d, x, z] of [[4.8, 0.7, -0.5, -2.5], [0.7, 3.2, -3.0, -0.6], [0.7, 3.2, 2.0, -0.6], [1.8, 0.7, -2.0, 1.2], [1.8, 0.7, 0.9, 1.2]] as const) b.box(w, 0.42, d, m.mud, x, 0, z);
  for (let i = 0; i < 3; i++) b.box(3.6 - i * 0.9, 0.34, 0.5, m.clay, -0.5, 0.3 + i * 0.34, -2.55 + i * 0.12);
  const ramp = b.box(0.9, 0.08, 1.9, m.darkwood, -0.7, 0.12, 1.1); ramp.rotation.x = -0.18;
  b.box(0.12, 1.1, 0.12, m.darkwood, 1.2, 0.2, -1.2); b.box(0.5, 0.1, 0.1, m.darkwood, 1.2, 1.2, -1.2);   // a shovel stuck in the clay
  // raw clay bricks drying on a rack under a lean-to roof
  for (const [x, z] of [[-3.4, 1.0], [-1.8, 1.0], [-3.4, 2.8], [-1.8, 2.8]] as const) b.box(0.14, 1.5, 0.14, m.darkwood, x, 0, z);
  b.box(2.0, 0.1, 2.1, m.thatch, -2.6, 1.5, 1.9);
  for (let i = 0; i < 3; i++) for (let j = 0; j < 4; j++) b.box(0.55, 0.22, 0.34, m.clay, -2.9 + i * 0.6, 0.06 + (j % 2) * 0.25, 1.2 + Math.floor(j / 2) * 1.2);
  // a wheelbarrow and a puddling trough
  b.box(0.9, 0.3, 0.6, m.wood, -0.5, 0.35, 2.6); b.box(0.7, 0.1, 0.4, m.clay, -0.5, 0.65, 2.6);
  b.box(0.1, 0.35, 0.1, m.darkwood, -0.1, 0, 2.3); b.box(0.1, 0.35, 0.1, m.darkwood, -0.1, 0, 2.9); b.cyl(0.22, 0.22, 0.08, m.iron, -1.05, 0.22, 2.6, 8).rotation.x = Math.PI / 2;
  b.box(1.2, 0.5, 0.8, m.wood, 0.7, 0, 3.4); b.box(1.0, 0.1, 0.6, m.clay, 0.7, 0.5, 3.4);
  b.box(2.4, 1.8, 2, t >= 1 ? m.timber : m.wood, 2.4, 0, 2); b.gable(2.4, 2, 1.1, t >= 1 ? m.tile : m.thatch, 2.4, 1.8, 2, 0.3);
};

function nativeBrickworks(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const x = -.88, mouth = 1.48, rear = -2.13, spring = 1.26;
  const interior = .83, exterior = 1.12, depth = mouth - rear;
  b.pavedDisc(3.43, .105, art.gravel, .18, -.104, .03, 44, .12);
  b.box(2.46, .22, depth + .25, m.stone, x, -.076, (mouth + rear) / 2);
  b.box(1.70, .091, depth, m.darkstone, x, .085, (mouth + rear) / 2 + .055);
  for (const side of [-1, 1]) {
    const sx = x + side * (interior + exterior) / 2;
    b.box(exterior - interior + .021, spring - .15, depth, m.brick, sx, .15, (mouth + rear) / 2);
    for (const z of [-1.57, -.31, .87]) {
      b.box(.31, spring - .16, .39, m.brick, x + side * 1.225, .09, z);
      b.box(.34, .095, .47, m.stone, x + side * 1.219, spring - .10, z);
    }
    for (let course = 0; course < 7; course++) b.box(.16, .147, .273, m.brick,
      x + side * .914, .165 + course * .155, mouth + .072);
  }
  const sectors = b.nativeParts?.level === 0 ? 17 : 11;
  for (let i = 0; i < sectors; i++) {
    const angle = i * Math.PI / sectors, next = (i + 1) * Math.PI / sectors;
    const stone = exterior + .016 * Math.sin(i * 6.17);
    b.voussoir(x, spring, (mouth + rear) / 2, interior, stone, angle, next, depth,
      m.brick, false, .90 + .11 * (i % 5) / 4);
    b.voussoir(x, spring, mouth + .067, interior - .023, stone + .066,
      angle + .012, next - .012, .22, art.sootBrick, false, .77 + .20 * (i % 7) / 6);
  }
  b.box(2.22, spring, .26, m.brick, x, .15, rear);
  b.voussoir(x, spring, rear, .001, exterior - .013, 0, Math.PI, .24, m.brick);
  b.box(1.92, .107, .37, m.darkstone, x, .054, mouth + .13);
  // The charcoal lies inside the arched chamber, so it remains visible from the approach.
  for (let i = 0; i < 15; i++) {
    const cx = x + Math.sin(i * 13.8) * .49, z = mouth - .60 - .09 * (i % 7);
    const size = .085 + .043 * (i % 4);
    b.scarredRock(cx, .169, z, size, size * .72, size, 68 + i, i % 3 ? m.darkstone : art.kilnCoal);
  }
  for (const [px, z] of [[-.19, .74], [.20, .92], [.02, .87]]) {
    b.scarredRock(x + px, .177, mouth - z, .135, .068, .14, 89 + px, art.kilnCoal);
  }

  const flueX = x + .21, flueZ = -1.72, flueBase = 2.19, flueTop = 4.12 + tier * .29;
  b.box(1.09, .31, .89, m.brick, flueX, flueBase - .041, flueZ);
  b.cyl(.301, .461, flueTop - flueBase, m.brick, flueX, flueBase, flueZ, 16);
  for (const [rise, radius] of [[-.17, .352], [-.057, .386]] as const) {
    b.cyl(radius, radius + .014, .11, m.brick, flueX, flueTop + rise, flueZ, 16);
  }
  // Shape the lip as a ring so smoke comes out of a dark recess.
  b.pavedDisc(.29, .017, m.iron, flueX, flueTop + .048, flueZ, 16);
  for (let i = 0; i < 12; i++) b.voussoir(flueX, flueTop + .053, flueZ, .233, .385,
    i * Math.PI / 6 + .012, (i + 1) * Math.PI / 6 - .012, .098, m.brick, true);
  b.smoke.push(new THREE.Vector3(flueX, flueTop + .20, flueZ));

  const sx = 2.28, sz = 1.71, high = 1.82 + tier * .118;
  for (const dx of [-.88, .88]) for (const dz of [-.62, .62]) {
    b.rubble(sx + dx, -.04, sz + dz, .36, .20, .34, 911 + dx + dz);
    b.box(.162, high - .14, .159, m.darkwood, sx + dx, .141, sz + dz);
    b.brace(sx + dx, high - .56, sx + dx * .59, high - .116, sz + dz, .10, m.wood);
  }
  b.box(2.10, .125, 1.53, m.stone, sx, -.015, sz);
  b.pitchedCover(2.11, 1.62, .73 + tier * .07, sx, high, sz, .24, tier === 0 ? 'thatch' : 'tile');
  for (let shelf = 0; shelf < Math.min(3, 2 + tier); shelf++) {
    const y = .37 + shelf * .41;
    b.box(1.77, .078, .66, m.wood, sx, y, sz - .25);
    for (let i = 0; i < 11; i++) b.box(.221, .095, .131, i % 4 ? m.clay : m.brick,
      sx - .69 + .27 * (i % 6), y + .076, sz - .43 + .235 * Math.floor(i / 6), .038 * Math.sin(i * 9.91));
  }
  for (let i = 0; i < 13 + 4 * tier; i++) {
    const row = Math.floor(i / 4), offset = i % 4;
    const stack = -.91 + 1.02 * (offset % 2);
    b.box(.247, .092, .136, m.brick, 2.22 + stack + .243 * (row % 2), .096 * Math.floor(row / 2),
      -.61 + .17 * ((offset >> 1) + 2 * (row % 2)), .085 * Math.sin(i * 4.7));
  }
  for (const z of [.076, -.19]) b.box(.71, .043, .092, m.darkwood, 3.07, .017, z, -.23);
  for (let i = 0; i < 4 + tier; i++) b.cutLog(.46, .062, 2.81 + .14 * (i % 4),
    .10 + .104 * Math.floor(i / 4), -.045, -.06 * i, 130 + i);
  if (tier >= 2) {
    const tx = -2.57, tz = .60;
    b.table(tx, tz, 1.08, .68, .69);
    for (const dz of [-.189, .189]) b.box(.67, .061, .041, m.darkwood, tx, .787, tz + dz);
    for (const dx of [-.314, .314]) b.box(.044, .061, .39, m.darkwood, tx + dx, .787, tz);
    for (let i = 0; i < 3; i++) b.box(.16, .051, .188, m.clay, tx - .178 + .168 * i, .79, tz);
  }
  if (tier === 3) {
    for (const dx of [-.39, .39]) b.rubble(-2.40 + dx, -.037, -1.32, .24, .24, .96, 701 + dx);
    for (let i = 0; i < 5; i++) b.cutLog(.78, .074, -2.43 + (i % 2) * .16,
      .168 + .131 * Math.floor(i / 2), -1.38, .08 * (i % 3), 927 + i);
  }
  b.tileSurface(m.brick, 1.58, 2.52);
  b.tileSurface(art.sootBrick, 1.58, 2.52);
}

const brickworks: Model = b => {
  if (b.nativeParts) { nativeBrickworks(b); return; }
  const t = b.t, m = M();
  b.dome(2.1, m.brick, -0.5, 0.2, -0.3, 1.0); b.box(1.2, 1.6, 0.9, m.brick, -0.5, 0.2, 1.8); b.box(0.8, 0.8, 0.2, m.glow, -0.5, 0.25, 2.3);
  b.cyl(0.5, 0.6, 4.6, m.brick, -0.5, 1.2, -1.6, 10); b.smoke.push(new THREE.Vector3(-0.5, 6.0, -1.6));
  for (let i = 0; i < 4; i++) for (let j = 0; j < 3; j++) b.box(0.8, 0.3, 0.5, m.brick, 2.6 + (i % 2) * 0.2, 0.1 + j * 0.31, -1.6 + i * 0.6);
  b.box(2.6, 1.8, 1.8, t >= 1 ? m.stone : m.wood, 2.6, 0, 1.8); b.gable(2.6, 1.8, 1, t >= 1 ? m.tile : m.thatch, 2.6, 1.8, 1.8, 0.3);
};

function nativeMinePortal(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const portal = -1.90, recess = -2.63;
  // Keep the adit against the deposit and the centre of its approach clear.
  b.pavedDisc(2.40, .385, art.wet, 0, -.047, -1.60, 35, .10).scale.z = .49;
  b.pavedDisc(2.63, .041, art.soil, .0, -.018, 1.12, 39, .095).scale.z = .80;
  b.pavedDisc(1.51, .04, art.gravel, 0, -.013, 1.60, 34, .18).scale.x = .49;
  for (let i = 0; i < 7; i++) {
    b.rubble(.023 * Math.sin(i * 6.7), -.046 + .046 * i, .64 - .165 * i, 1.39, .066, .185, 710 + i);
  }
  for (const side of [-1, 1]) {
    b.box(.46, 1.69, .94, m.darkstone, side * 1.063, .302, recess + .17);
    b.scarredRock(side * 1.66, -.057, portal + .08, .96, .91, 1.25, 318 + side, m.rock);
    b.scarredRock(side * 1.89, -.069, portal + .76, .83, .67, .92, 322 + side, art.wet);
    b.scarredRock(side * 1.48, .24, portal - .36, .86, 1.76, 1.05, 327 + side, m.rock);
    b.scarredRock(side * 1.99, -.033, portal + 1.01, .62, .35, .91, 335 + side, m.rock);
  }
  b.box(1.97, 2.08, .17, m.iron, 0, .30, recess - .067);
  b.box(1.76, .14, .88, m.darkstone, 0, 2.16, recess + .14);
  b.box(1.96, .084, .61, m.cobble, 0, .276, portal + .135);
  if (tier < 2) {
    for (const side of [-1, 1]) {
      b.rubble(side * 1.04, .23, portal, .54, .23, .53, 407 + side);
      b.box(.294, 1.93, .38, m.darkwood, side * 1.04, .419, portal);
      b.brace(side * 1.047, 1.51, side * .59, 2.20, portal + .142, .14, m.wood);
      for (const y of [.51, 2.163]) b.box(.323, .112, .411, m.iron, side * 1.04, y, portal);
    }
    b.box(2.82, .30, .49, m.wood, 0, 2.235, portal);
    b.box(2.65, .089, .53, m.darkwood, 0, 2.535, portal);
  } else {
    const spring = 1.66;
    for (const side of [-1, 1]) {
      b.rubble(side * 1.03, .20, portal, .59, .25, .71, 441 + side);
      for (let i = 0; i < 5; i++) b.rubble(side * (1.02 + .028 * (i % 2)),
        .435 + .238 * i, portal, .397 + .052 * (i % 2), .237, .53, 453 + side + i);
      b.box(.47, .12, .56, m.stone, side * 1.025, spring - .079, portal);
    }
    b.arcadeArch(0, spring, portal, .84, .52);
    b.voussoir(0, spring, portal + .251, .828, 1.115, 1.428, 1.714, .101, m.darkstone);
  }
  if (tier >= 1) {
    b.pitchedCover(3.12, 1.99, .61 + .078 * tier, 0, 2.69 + .048 * tier,
      portal - .23, .22, tier >= 2 ? 'shingle' : 'tile');
    for (const side of [-1, 1]) {
      b.box(.12, 1.21, .12, m.darkwood, side * 1.39, 1.49 + .048 * tier, portal + .43).rotation.x = .56;
      b.box(.146, .17, .125, m.wood, side * 1.38, 2.60 + .048 * tier, portal + .43);
    }
  }
  b.box(.084, .12, .084, m.iron, .914, 1.67, portal + .324);
  b.box(.134, .18, .116, m.wood, .914, 1.47, portal + .364);
  b.box(.091, .105, .021, m.straw, .914, 1.505, portal + .430);
}

function nativeIronMine(b: B) {
  nativeMinePortal(b);
  const m = M(), art = landmarkMats(), tier = b.t;
  for (const [px, pz, radius, seed] of [[-2.27, 1.98, .73, 91], [-1.76, 2.78, .51, 113], [2.46, -.28, .58, 143]]) {
    b.scarredRock(px, -.06, pz, radius * 1.69, radius * .57, radius * 1.36, seed, m.rock);
    for (let i = 0; i < (b.nativeParts?.level === 0 ? 13 : 7); i++) {
      const angle = i * 2.399963, r = radius * (.26 + .69 * (i % 7) / 6);
      const size = .16 + .10 * (i % 4) + radius * .12;
      b.scarredRock(px + r * Math.cos(angle), .022 + radius * .39 * (1 - r / radius),
        pz + r * Math.sin(angle), size, size * .72, size * .88, seed + i, i % 4 ? art.rawIron : m.rock);
    }
  }
  const x = 1.99, z = 2.02, y = .37;
  for (const dz of [-.40, .40]) {
    b.logH(.90, .072, m.iron, x, .238, z + dz);
    for (const dx of [-.445, .445]) {
      const wheel = b.cyl(.224, .224, .105, m.iron, x + dx, 0, z + dz, 14);
      wheel.rotation.z = Math.PI / 2;
      wheel.position.y = .238;
      const hub = b.cyl(.101, .101, .113, m.darkwood, x + dx, 0, z + dz, 12);
      hub.rotation.z = Math.PI / 2;
      hub.position.y = .238;
    }
  }
  b.box(.93, .16, 1.21, m.darkwood, x, .247, z);
  for (const dx of [-.431, .431]) {
    b.box(.091, .43, 1.19, m.wood, x + dx, y, z).rotation.z = dx * -.272;
    for (const dz of [-.43, .43]) b.box(.115, .45, .076, m.iron, x + dx, y, z + dz).rotation.z = dx * -.272;
  }
  for (const dz of [-.54, .54]) b.box(.84, .40, .109, m.wood, x, y, z + dz);
  for (let i = 0; i < 7; i++) b.scarredRock(x + Math.sin(i * 13.1) * .28,
    y + .064, z - .40 + .13 * i, .23 + .046 * (i % 3), .16, .225, 426 + i, art.rawIron);
  if (tier >= 1) {
    for (const dx of [-.25, .25]) b.box(.067, .055, 1.29, m.iron, x + dx, .026, z - .96);
    for (let i = 0; i < 5; i++) b.box(.73, .055, .105, m.darkwood, x, -.015, z - 1.55 + .285 * i);
  }
  if (tier >= 3) {
    b.table(-1.92, .91, 1.05, .61, .71);
    b.box(.43, .026, .085, m.iron, -1.92, .814, .90, .52);
    b.scarredRock(-2.20, .806, .99, .18, .12, .18, 409, art.rawIron);
  }
}

function nativeGoldMine(b: B) {
  nativeMinePortal(b);
  const m = M(), art = landmarkMats(), tier = b.t;
  const px = -2.35, pz = 1.77;
  b.scarredRock(px, -.06, pz, 1.46, .44, 1.31, 671, m.rock);
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 17 : 9); i++) {
    const angle = i * 2.399963, r = .13 + .081 * (i % 7);
    const size = .16 + .069 * (i % 5);
    const x = px + Math.cos(angle) * r, z = pz + Math.sin(angle) * r;
    const y = .098 + .26 * (1 - r / .69);
    b.scarredRock(x, y, z, size, size * .72, size * .85, 672 + i, i % 4 ? art.wet : m.rock);
    if (i % 4 === 1) b.scarredRock(x + .018, y + size * .54, z + .018,
      size * .18, size * .10, size * .15, 692 + i, art.rawGold);
  }
  // Shallow fenced trays give workers an open surface for inspection and hand sorting.
  const x = 2.11, z = 1.72, workY = .76;
  b.table(x, z, 1.36, .86, workY - .02);
  for (const dz of [-.35, .35]) b.box(1.27, .078, .075, m.darkwood, x, workY + .057, z + dz);
  for (const dx of [-.61, .61]) b.box(.068, .08, .73, m.darkwood, x + dx, workY + .057, z);
  b.box(.060, .078, .71, m.wood, x + .19, workY + .057, z);
  for (let i = 0; i < 13; i++) {
    const size = .073 + .038 * (i % 3), dx = (i % 5 - 2) * .142, dz = (Math.floor(i / 5) - 1) * .16;
    b.scarredRock(x - .19 + dx, workY + .052, z + dz, size, size * .62, size * .75,
      713 + i, i % 4 === 0 ? art.clayBank : art.wet);
  }
  b.pavedDisc(.155, .035, m.darkwood, x + .395, workY + .057, z + .070, 16, .025);
  for (let i = 0; i < 5; i++) b.scarredRock(x + .34 + .028 * i, workY + .091,
    z + .071 + .034 * Math.sin(i * 6.01), .043, .033, .045, 726 + i, art.rawGold);
  b.box(.363, .036, .064, m.wood, x - .26, workY + .066, z - .239, .25);
  b.box(.124, .085, .139, m.iron, x - .417, workY + .075, z - .20, .25);
  for (const [cx, cz, width] of [[2.66, 2.64, .62], [1.73, 2.70, .52]]) {
    b.box(width, .321, .43, m.darkwood, cx, .013, cz);
    b.box(width + .025, .052, .472, m.wood, cx, .332, cz);
    for (const dx of [-width * .34, width * .34]) {
      b.box(.051, .303, .023, m.iron, cx + dx, .04, cz + .218);
      b.box(.053, .026, .46, m.iron, cx + dx, .385, cz);
    }
    b.box(.109, .11, .049, m.castmetal, cx, .194, cz + .221);
  }
  if (tier >= 1) {
    b.rubble(-1.48, -.04, 2.36, .62, .43, .56, 932);
    b.cyl(.20, .16, .08, m.iron, -1.48, .39, 2.36, 16);
    b.cyl(.089, .070, .46, m.wood, -1.54, .432, 2.34, 12).rotation.z = .29;
  }
  if (tier >= 2) {
    const roofY = 1.89 + .12 * (tier - 2);
    for (const dx of [-.75, .75]) for (const dz of [-.56, .56]) {
      b.rubble(x + dx, -.04, z + dz, .25, .16, .27, 653 + dx + dz);
      b.box(.114, roofY - .115, .138, m.darkwood, x + dx, .11, z + dz);
      b.brace(x + dx, roofY - .43, x + dx * .50, roofY - .061, z + dz, .082, m.wood);
    }
    b.pitchedCover(1.89, 1.37, .49, x, roofY, z, .24, tier >= 3 ? 'shingle' : 'thatch');
  }
}

const mine = (gold: boolean): Model => b => {
  if (b.nativeParts) { (gold ? nativeGoldMine : nativeIronMine)(b); return; }
  const t = b.t, m = M();
  // The mine is the entrance only: it is placed against the deposit (see depositSnap in main.ts), whose rocks stand just behind the door.
  const post = t >= 2 ? m.stone : m.darkwood;
  b.box(3.6, 0.6, 2.6, m.rock, 0, -0.2, -1.2);   // a shelf of spoil in front of the face, so the door is not left floating on a slope (its top, 0.4, stays clear of the stone footing option's top at 0.3: the same height z-fought)
  b.box(0.45, 2.4, 0.45, post, -1.1, 0, -1.9); b.box(0.45, 2.4, 0.45, post, 1.1, 0, -1.9); b.box(3, 0.5, 0.6, post, 0, 2.2, -1.9);
  b.box(1.8, 1.9, 0.2, new THREE.MeshStandardMaterial({ color: 0x050505, roughness: 1 }), 0, 0, -2.0);
  for (let i = 0; i < 3; i++) b.box(0.18, 0.18, 1.2, m.iron, -0.3 + i * 0.3, 0.02, 2.5 + i * 0.5).visible = false;
  b.box(1.3, 0.7, 0.9, m.wood, 2, 0.25, 2.4, 0.4); for (const dx of [-0.4, 0.4]) b.cyl(0.25, 0.25, 0.1, m.iron, 2 + dx, 0.15, 2.9, 10).rotation.x = Math.PI / 2;
  const pile = gold ? m.goldPile : m.ironPile;
  for (const [x, z, r] of [[-2.6, 2.4, 0.9], [-1.6, 3, 0.6], [3.2, 0.6, 0.7]] as const) b.cone(r, r * 1.1, pile, x, 0, z, 7);
  if (gold) { b.box(0.9, 0.6, 0.6, m.darkwood, 3.1, 0, 3); b.box(0.92, 0.1, 0.62, m.gold, 3.1, 0.6, 3); }
  if (t >= 1) b.gable(3.4, 2.2, 1.0, t >= 2 ? m.slate : m.tile, 0, 2.6, -1.9, 0.3);
};

let _charTurf: THREE.MeshStandardMaterial | null = null, _charCoal: THREE.MeshStandardMaterial | null = null, _charHole: THREE.MeshStandardMaterial | null = null;
function nativeCharcoal(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const coal = (_charCoal ??= new THREE.MeshStandardMaterial({ color: 0x2a2a2d, roughness: 0.95, vertexColors: true }));
  const hole = (_charHole ??= new THREE.MeshStandardMaterial({ color: 0x0a0806, roughness: 1, vertexColors: true }));
  b.pavedDisc(3.21, .080, art.soil, -.13, -.079, -.053, 46, .10);
  const mounts = [[-.63, -.32, 1.81], [1.50, -2.17, .92], [-2.30, -2.22, .71]];
  for (const [index, [x, z, radius]] of mounts.slice(0, Math.min(3, 1 + tier)).entries()) {
    const base = !index && tier >= 2 ? .18 : .041;
    b.pavedDisc(radius * 1.10, base, tier >= 2 && !index ? m.darkstone : m.trampled,
      x, -.035, z, 32, .14);
    b.clampCover(x, z, radius, base, art.clampEarth);
    b.pavedDisc(radius * .158, .081, hole, x, base + radius * 1.071, z, 18, .07);
    for (let i = 0; i < 10; i++) {
      const angle = i * Math.PI / 5, ring = radius * .203;
      const piece = radius * (.119 + .015 * (i % 3));
      b.scarredRock(x + Math.sin(angle) * ring, base + radius * 1.093, z + Math.cos(angle) * ring,
        piece, piece * .63, piece * .94, 667 + i, m.darkstone);
    }
    b.smoke.push(new THREE.Vector3(x, base + radius * 1.20 + .061, z));
    for (let i = 0; i < 9; i++) {
      const angle = i * Math.PI * 2 / 9 + .17;
      const ventX = x + Math.sin(angle) * radius * .956, ventZ = z + Math.cos(angle) * radius * .956;
      const ventWidth = .141 * radius;
      b.box(ventWidth, .081 * radius, .022, hole, ventX, base + .042, ventZ, angle);
      b.box(ventWidth + .063, .056, .116, m.darkwood, ventX, base + .040 + .084 * radius, ventZ, angle);
      if (i % 3 === 1) b.underplant(x + Math.sin(angle + .19) * (radius + .13), .014,
        z + Math.cos(angle + .19) * (radius + .13), .16, .18, 421 + i, 0x868057, true);
    }
    if (index === 0) for (let i = 0; i < 13; i++) {
      const angle = i * 2.399963, r = radius * (.86 + (i % 5) * .026);
      b.underplant(x + Math.sin(angle) * r, base + radius * (.11 + (i % 5) * .042),
        z + Math.cos(angle) * r, .098 + .028 * (i % 4), .091 + .015 * (i % 5), 502 + i, 0x766545, true);
    }
  }

  const sx = 2.0, sz = -.02, front = tier ? .65 : .70;
  const width = 1.91 + .066 * tier, high = 1.57 + .107 * tier;
  const wall = tier >= 2 ? m.mud : m.wood;
  b.box(width + .17, .15, 1.49, m.stone, sx, -.071, sz);
  b.box(width, high, .115, wall, sx, .079, -.69);
  for (const dx of [-width * .5, width * .5]) {
    b.box(.125, high, 1.38, wall, sx + dx, .079, sz);
    b.box(.152, high + .047, .151, m.darkwood, sx + dx, .065, front);
    b.brace(sx + dx, high - .40, sx + dx * .50, high + .019, front, .086, m.wood);
  }
  if (tier >= 1) {
    b.piercedWall(width, high, .13, wall, sx, .079, front,
      [[0, 0, .74, 1.43], [-.66, .90, .31, .35]]);
    for (const dx of [-.40, .40]) b.box(.101, 1.48, .171, m.darkwood, sx + dx, .081, front);
    b.box(.91, .126, .165, m.darkwood, sx, 1.51, front);
    b.window(sx - .66, 1.141, front + .081, 0, .32, .37);
  }
  b.box(.87, .089, .30, m.darkstone, sx, -.002, front + .157);
  b.pitchedCover(width + .043, 1.43, .69 + .074 * tier, sx, high + .082, sz, .225,
    tier >= 2 ? 'tile' : 'thatch', wall);
  b.table(sx + .42, sz - .24, .71, .42, .61);
  if (tier >= 2) b.chimney(sx + .56, high, sz - .43, .81);
  for (let row = 0; row < 3; row++) for (let col = 0; col < 4 - row; col++) {
    b.cutLog(.99 + .043 * Math.sin(col * 31 + row), .114 - .006 * (col % 3),
      -2.67 + .127 * Math.sin(col + row), .13 + .193 * row, .61 + .232 * col + .113 * row,
      .88 + .074 * Math.sin(row + col), 803 + row * 4 + col);
  }
  for (let i = 0; i < 13; i++) {
    const angle = i * 2.4, r = .14 + .058 * (i % 7), size = .15 + .035 * (i % 5);
    b.scarredRock(2.84 + Math.cos(angle) * r, .01 + .16 * (1 - r / .60),
      1.65 + Math.sin(angle) * r, size, size * .72, size * .91, 443 + i, coal);
  }
  for (const [x, z] of [[2.30, 2.24], [2.77, 2.28], [2.99, 2.00]]) {
    b.sphere(.226, SACK, x, .217, z).scale.set(.91, 1, .81);
    b.cyl(.058, .078, .116, SACK, x + .012, .384, z, 9);
    b.cyl(.071, .071, .023, m.straw, x + .012, .411, z, 9);
  }
  if (tier >= 3) {
    for (const x of [-1.47, -.25]) for (const z of [1.90, 2.84]) {
      b.rubble(x, -.027, z, .29, .145, .26, 810 + x + z);
      b.box(.121, 1.31, .112, m.darkwood, x, .10, z);
    }
    b.pitchedCover(1.48, 1.20, .46, -.86, 1.405, 2.37, .19, 'thatch');
    for (const x of [-1.28, -.87, -.47]) b.sphere(.198, SACK, x, .191, 2.39).scale.y = .91;
  }
}

const charcoal: Model = b => {
  if (b.nativeParts) { nativeCharcoal(b); return; }
  const t = b.t, m = M();
  const turf = (_charTurf ??= groundMaterial(0x5f6e32, { vertexColors: true }));
  const coal = (_charCoal ??= new THREE.MeshStandardMaterial({ color: 0x2a2a2d, roughness: 0.95, vertexColors: true }));
  const hole = (_charHole ??= new THREE.MeshStandardMaterial({ color: 0x0a0806, roughness: 1, vertexColors: true }));
  let seed = 1234567;   // fixed seed: every client draws the same site
  const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
  /** A charcoal clamp: upright billets stacked tight and leaning in, under stepped, faceted layers of turf and earth with a smoke vent on top. */
  const clamp = (cx: number, cz: number, R: number, base: number) => {
    const s = R / 1.9;
    if (base > 0) b.cyl(R + 0.3, R + 0.4, base, t >= 3 ? m.darkstone : m.stone, cx, 0, cz, 12);
    const n = Math.round(10 + R * 3);
    for (let i = 0; i < n; i++) {
      const a = i / n * Math.PI * 2 + rnd() * 0.12, rr = R - 0.12, h = (1.1 + rnd() * 0.4) * s, rad = (0.17 + rnd() * 0.05) * Math.max(s, 0.7);
      const bl = b.cyl(rad, rad, h, i % 3 ? m.log : m.darkwood, cx + Math.cos(a) * rr, base, cz + Math.sin(a) * rr, 5);
      bl.rotation.z = 0.28 * Math.cos(a); bl.rotation.x = -0.28 * Math.sin(a);
    }
    b.cyl(R * 0.7, R - 0.4, 0.95 * s, turf, cx, base + 0.2 * s, cz, 9);
    b.cyl(R * 0.5, R * 0.72, 0.75 * s, m.earth, cx, base + 1.1 * s, cz, 8);
    b.cyl(R * 0.3, R * 0.52, 0.6 * s, m.mound, cx, base + 1.8 * s, cz, 7);
    b.cyl(0.24 * s + 0.05, 0.34 * s + 0.05, 0.55 * s, m.iron, cx, base + 2.35 * s, cz, 7);
    b.smoke.push(new THREE.Vector3(cx, base + 3.1 * s, cz));
    for (let i = 0; i < 8; i++) {   // patches of earth on the turf and turf on the earth
      const a = rnd() * Math.PI * 2, low = i < 4, r = low ? R * 0.74 : R * 0.52;
      b.box(0.5 * s, 0.14, 0.38 * s, low ? m.earth : turf, cx + Math.cos(a) * r, base + (low ? 0.75 : 1.5) * s, cz + Math.sin(a) * r, -a);
    }
    for (let i = 0; i < 8; i++) { const a = (i + 0.5) / 8 * Math.PI * 2; b.box(0.2, 0.14, 0.2, hole, cx + Math.cos(a) * (R + 0.15), base, cz + Math.sin(a) * (R + 0.15), -a); }   // air holes round the foot
  };
  clamp(-0.6, -0.2, 1.9, t >= 2 ? 0.25 : 0);
  if (t >= 1) clamp(1.7, -2.4, 1.15, 0);
  if (t >= 2) clamp(-2.7, -2.1, 0.8, 0);

  // the burner's shelter: a lean-to at first, then a hut with a gabled roof
  if (t === 0) {
    for (const [x, z, h] of [[1.4, 0.9, 1.4], [3.1, 0.9, 1.4], [1.4, 2.5, 2.0], [3.1, 2.5, 2.0]]) b.box(0.18, h, 0.18, m.darkwood, x, 0, z);
    b.box(1.8, 1.9, 0.12, m.wood, 2.25, 0, 2.55);
    const roof = b.box(2.3, 0.18, 2.1, m.thatch, 2.25, 1.55, 1.7); roof.rotation.x = 0.3;
    b.box(0.9, 0.2, 0.5, m.wood, 2.2, 0.15, 2.1);   // a cot of boards
  } else {
    const w = t >= 2 ? 2.4 : 2.0, d = t >= 2 ? 2.0 : 1.8, hh = t >= 2 ? 1.9 : 1.6;
    b.box(w, hh, d, t >= 2 ? m.timber : m.wood, 2.3, 0, 1.6);
    b.gable(w, d, 1.0 + t * 0.15, t >= 2 ? m.tile : m.thatch, 2.3, hh, 1.6, 0.3);
    b.box(0.7, 1.3, 0.12, m.door, 2.0, 0, 1.6 - d / 2 - 0.04 + 0.0);
    if (t >= 2) b.chimney(3.2, hh, 1.0, 1.0);
    if (t >= 3) b.flag(1.2, hh, 2.2, 2.0);
  }
  // cut logs and split billets
  for (let i = 0; i < 3; i++) for (let j = 0; j < 3 - i; j++) b.logH(1.7, 0.2, m.log, -2.9, 0.2 + i * 0.36, 0.9 + j * 0.42 + i * 0.21, 'x');
  for (const [x, z] of [[-3.2, 2.5], [-2.8, 2.6], [-3.0, 2.95], [-2.55, 2.95]]) b.cyl(0.16, 0.16, 0.7 + rnd() * 0.3, m.darkwood, x, 0, z, 6);
  for (let i = 0; i < 4; i++) b.box(0.55, 0.14, 0.14, m.wood, -2.1 + (i % 2) * 0.1, 0.07 + Math.floor(i / 2) * 0.14, 3.1);
  // finished charcoal: a heap and sacks
  b.cone(0.8, 0.65, coal, 3.4, 0, -0.7, 7);
  for (const [x, y, z, ry] of [[3.7, 0, 0.1, 0.3], [3.2, 0, 0.0, -0.2], [3.45, 0.55, 0.05, 0.1]] as const) b.box(0.55, 0.55, 0.4, m.hay, x, y, z, ry);
  b.box(0.3, 0.3, 0.3, coal, 3.0, 0, -0.35, 0.4);
  // wheelbarrow
  b.box(0.9, 0.3, 0.55, m.wood, -2.0, 0.35, 3.3); b.box(0.5, 0.2, 0.4, coal, -2.0, 0.65, 3.3);
  b.cyl(0.28, 0.28, 0.08, m.darkwood, -2.55, 0.0, 3.3, 10).rotation.z = Math.PI / 2;
  for (const dz of [-0.2, 0.2]) { b.box(0.08, 0.35, 0.08, m.darkwood, -1.5, 0, 3.3 + dz); b.box(1.2, 0.07, 0.07, m.darkwood, -2.3, 0.3, 3.3 + dz); }
  // axe in a stump
  b.cyl(0.38, 0.45, 0.5, m.log, 1.5, 0, 3.4, 9);
  const haft = b.box(0.07, 0.8, 0.07, m.darkwood, 1.5, 0.45, 3.4); haft.rotation.z = 0.35;
  b.box(0.3, 0.22, 0.05, m.iron, 1.22, 1.0, 3.4);
  // wattle windbreak
  for (let i = 0; i < 5; i++) {
    const z = -1.1 + i * 0.38;
    b.box(0.08, 1.0, 0.08, m.darkwood, -3.5, 0, z);
    for (let k = 0; k < 4; k++) b.box(0.07, 0.1, 0.46, k % 2 ? m.hay : m.wood, -3.5 + (k + i) % 2 * 0.09, 0.15 + k * 0.22, z + 0.19);
  }
  // a covered store for charcoal
  if (t >= 2) {
    for (const [x, z] of [[-1.0, 2.5], [0.6, 2.5], [-1.0, 3.6], [0.6, 3.6]]) b.box(0.15, 1.5, 0.15, m.darkwood, x, 0, z);
    b.gable(1.6, 1.1, 0.6, m.tile, -0.2, 1.5, 3.05, 0.3);
    for (const [x, y, z] of [[-0.6, 0, 3.0], [0.0, 0, 3.1], [-0.3, 0.55, 3.05]] as const) b.box(0.55, 0.55, 0.4, coal, x, y, z, x);
  }
};

function nativeSmelter(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const front = 1.59, back = -1.60, height = 2.55 + .115 * tier, floor = .148;
  const width = 4.07 + (tier >= 2 ? .18 : 0), wall = tier >= 2 ? m.stone : m.mud;
  b.pavedDisc(3.43, .087, art.gravel, .012, -.084, -.04, 44, .12);
  b.box(width + .23, floor, 3.40, m.darkstone, 0, -.048, -.02);
  b.box(width, .074, 3.19, m.cobble, 0, floor - .039, -.02);
  b.rearWall(width, height, .19, wall, 0, floor, back, false);
  for (const x of [-width * .5, width * .5]) {
    b.box(.195, height, 1.21, wall, x, floor, -.851);
    b.box(.195, height, 1.21, wall, x, floor, .939);
    b.box(.195, 1.30, .58, wall, x, floor, .044);
    b.box(.195, height - 1.84, .58, wall, x, floor + 1.84, .044);
    b.box(.227, height + .065, .232, m.darkwood, x, floor, front - .066);
    b.brace(x * .98, floor + height - .65, x * .77, floor + height - .118, front - .06, .117, m.wood);
    b.rubble(x, .004, front - .058, .40, .255, .36, 121 + x);
    b.box(.157, .082, .628, m.stone, x, 1.404, .052);
  }
  b.box(width + .24, .225, .226, m.darkwood, 0, height + floor - .126, front - .049);
  b.pitchedCover(width + .14, 3.31, 1.17 + .083 * tier, 0, height + floor, -.026, .40,
    tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle', wall);

  // Bloomery opening and side walls continue behind the arch into the furnace.
  const x = -1.05, mouth = .50, hearthBack = -.80, spring = .86, radius = .445;
  b.box(1.63, .16, 1.56, m.stone, x, floor, -.078);
  for (const side of [-1, 1]) {
    b.box(.316, .642, 1.27, m.darkstone, x + side * .617, .291, -.134);
    b.box(.265, .111, .302, art.sootBrick, x + side * .562, spring - .077, mouth);
    for (let i = 0; i < 4; i++) b.box(.22, .128, .335, art.sootBrick,
      x + side * .547, .313 + i * .128, mouth + .030);
  }
  b.box(1.03, .81, .10, m.darkstone, x, .29, hearthBack);
  b.box(.83, .052, .92, m.iron, x, .289, -.021);
  b.arcadeArch(x, spring, mouth + .035, radius, .387, art.sootBrick);
  b.box(1.46, .149, .905, m.darkstone, x, spring + radius + .044, -.145);
  const chimneyZ = -.64, stackStart = spring + radius + .163, stackTop = 5.41 + .31 * tier;
  b.cyl(.388, .65, 1.27, m.darkstone, x, stackStart, chimneyZ, 18);
  b.cyl(.273, .413, stackTop - stackStart - 1.20, m.stone, x, stackStart + 1.20, chimneyZ, 18);
  for (const [level, radius] of [[-.19, .344], [-.07, .413]] as const) {
    b.cyl(radius, radius + .034, .108, m.darkstone, x, stackTop + level, chimneyZ, 18);
  }
  b.pavedDisc(.269, .022, m.iron, x, stackTop + .021, chimneyZ, 18);
  for (let i = 0; i < 12; i++) b.voussoir(x, stackTop + .031, chimneyZ, .19, .378,
    i * Math.PI / 6 + .012, (i + 1) * Math.PI / 6 - .012, .073, m.stone, true);
  b.smoke.push(new THREE.Vector3(x, stackTop + .19, chimneyZ));
  for (let i = 0; i < 12; i++) {
    const bx = x + Math.sin(i * 16.23) * .27, bz = .197 - .043 * i;
    b.scarredRock(bx, .33, bz, .093 + .037 * (i % 3), .063, .113, 724 + i,
      i % 3 ? m.darkstone : art.kilnCoal);
  }

  // A pivoted bellows handle sits beside the iron nozzle into the hearth.
  b.table(.48, -.35, 1.17, .81, .66);
  const bladder = b.sphere(.52, m.darkwood, .53, .86, -.34);
  bladder.scale.set(1.19, .40, .64);
  for (const y of [.728, 1.012]) {
    b.box(1.11, .070, .574, m.wood, .56, y, -.34).rotation.z = (y - .83) * .57;
  }
  for (let i = 0; i < 4; i++) b.box(.091, .041, .60, m.iron, .15 + .229 * i, 1.073 + .016 * i, -.34);
  b.logH(.552, .069, m.iron, -.23, .79, -.35);
  b.box(.13, 1.02, .129, m.darkwood, 1.03, .157, -.29);
  b.brace(.62, .99, 1.42, 1.35, -.28, .078, m.wood);
  b.logH(.24, .046, m.wood, 1.49, 1.375, -.28, 'z');

  const tx = tier >= 2 ? .98 : 1.20, tz = .76;
  b.table(tx, tz, 1.19, .64, .79);
  for (let i = 0; i < 4 + tier; i++) b.box(.235, .084, .144, m.castmetal,
    tx - .39 + .25 * (i % 4), .863 + .089 * Math.floor(i / 4), tz - .098 + .077 * Math.floor(i / 4),
    .063 * Math.sin(i * 9.40));
  for (let i = 0; i < 12; i++) {
    const x = 2.34 + Math.sin(i * 14.93) * .45, z = 1.96 + Math.cos(i * 7.97) * .42;
    const size = .15 + .084 * (i % 4);
    b.scarredRock(x, .011, z, size, size * .72, size * .96, 803 + i, art.rawIron);
  }
  const stocks = tier >= 1 ? 7 : 4;
  for (let i = 0; i < stocks; i++) b.box(.34, .092, .19, m.iron,
    -2.29 + .27 * (i % 3), .043 + .097 * Math.floor(i / 3), 2.04 + .281 * (i % 2), i % 2 ? .16 : -.10);
  if (tier >= 3) {
    for (const dz of [-.47, .47]) for (const dx of [-.44, .44]) {
      b.box(.10, 1.64, .105, m.darkwood, 2.6 + dx, .045, 1.99 + dz);
    }
    b.pitchedCover(1.12, 1.11, .37, 2.6, 1.69, 1.99, .16, 'tile');
  }
  b.tileSurface(m.stone, 1.45, 1.62);
  b.tileSurface(m.darkstone, 1.33, 1.51);
  b.tileSurface(art.sootBrick, 1.37, 1.75);
}

const smelter: Model = b => {
  if (b.nativeParts) { nativeSmelter(b); return; }
  const t = b.t, m = M();
  b.box(4, 3.2, 3.2, m.darkstone, 0, 0, 0); b.box(1.4, 1.6, 0.2, m.glow, 0, 0.3, 1.65); b.box(1.8, 0.4, 0.5, m.stone, 0, 1.9, 1.6);
  b.pyramid(4.6, 3.8, 1.5, t >= 1 ? m.slate : m.thatch, 0, 3.2, 0);
  b.cyl(0.55, 0.75, 4.2, m.stone, -1.2, 2.5, -0.6, 10); b.smoke.push(new THREE.Vector3(-1.2, 6.9, -0.6));
  for (const [x, z, r] of [[3, 1.4, 0.7], [2.5, 2.4, 0.5]] as const) b.cone(r, r, m.ironPile, x, 0, z, 6);
  b.box(1.1, 0.4, 0.6, m.iron, -2.6, 0, 2); b.box(0.7, 0.5, 0.7, m.darkwood, 2.8, 0, -1.6);
};

function nativeBlacksmith(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const wall = tier >= 2 ? m.stone : tier === 1 ? m.brick : m.wood;
  const front = 1.68, back = -1.60, step = .13;
  const height = 2.45 + tier * .15;
  b.box(3.96, .24, 3.52, m.darkstone, 0, -.11, .04);
  b.box(3.76, .092, 3.37, m.cobble, 0, step - .08, .03);
  b.rearWall(3.8, height, .29, wall, 0, step, back);
  // The pierced panel is made along X, then turned onto the right-hand elevation.
  const firstPanel = b.g.children.length;
  b.piercedWall(2.84, height, .27, wall, 0, step, 0, [[-.68, 1.22, .47, .64]]);
  const side = b.g.children.slice(firstPanel);
  const sideWall = new THREE.Group();
  for (const piece of side) sideWall.add(piece);
  sideWall.position.x = 1.78;
  sideWall.rotation.y = Math.PI / 2;
  b.g.add(sideWall);
  b.box(.28, height, 2.96, wall, -1.78, step, -.05);
  b.window(1.70, step + 1.54, .68, Math.PI / 2, .34, .51);
  for (const sign of [-1, 1]) {
    const x = sign * 1.72;
    b.rubble(x, step - .03, front - .03, .44, .27, .39, 731 + sign);
    b.box(.20, height - .21, .22, m.darkwood, x, step + .23, front - .04);
    b.brace(x, step + height - .87, x - sign * .64, step + height - .08, front - .04, .135, m.darkwood);
  }
  b.box(3.83, .20, .20, m.darkwood, 0, step + height - .19, front - .04);
  b.pitchedCover(3.8, 3.4, 1.30 + tier * .12, 0, step + height, .02,
    .44, tier === 0 ? 'thatch' : 'shingle', wall);
  b.box(2.45, .058, .62, art.gravel, .11, -.035, front + .31);
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 9 : 5); i++) {
    b.rubble(-1.04 + .267 * i, -.060, front + .24 + Math.sin(i * 3.2) * .095,
      .245, .12, .33, 480 + i);
  }

  const hearthX = -.83, hearthZ = -.98, lipZ = hearthZ + .42;
  b.box(1.26, .79, 1.08, m.darkstone, hearthX, step, hearthZ);
  b.box(1.38, .11, 1.16, m.stone, hearthX, step + .77, hearthZ + .01);
  b.box(.68, .065, .54, art.ember, hearthX, step + .88, hearthZ + .11);
  for (let i = 0; i < 10; i++) {
    const x = hearthX + ((i * 13) % 17 - 8) * .039;
    const z = hearthZ + ((i * 23) % 13 - 5) * .038;
    const ember = b.sphere(.06 + (i % 3) * .016, i % 4 === 0 ? m.glow : m.darkstone,
      x, step + .93 + .017 * Math.sin(i), z);
    ember.scale.set(1.10, .46, .84);
  }
  for (const sign of [-1, 1]) b.box(.26, .76, .83, m.darkstone, hearthX + sign * .53, step + .85, hearthZ);
  b.arcadeArch(hearthX, step + 1.49, lipZ, .41, .32, m.darkstone);
  b.box(1.29, .16, 1.05, m.darkstone, hearthX, step + 1.98, hearthZ - .05);
  b.box(.86, .28, .81, m.darkstone, hearthX, step + 2.13, hearthZ - .14);
  const flueY = step + 2.39, flueH = 2.43 + tier * .25;
  b.chimney(hearthX, flueY, hearthZ - .25, flueH, tier >= 1 ? m.brick : m.darkstone);
  b.box(.76, .13, .78, m.darkstone, hearthX, flueY + flueH - .09, hearthZ - .25);
  b.box(.55, .077, .57, m.iron, hearthX, flueY + flueH + .04, hearthZ - .25);

  b.cyl(.20, .24, .60, m.bark, .71, step, .48, 17);
  b.box(.36, .12, .26, m.iron, .71, step + .60, .48);
  b.box(.51, .12, .24, m.castmetal, .71, step + .71, .48);
  const horn = b.cone(.125, .32, m.castmetal, 1.07, step + .78 - .16, .48, 14);
  horn.rotation.z = -Math.PI / 2;
  b.cyl(.27, .226, .45, m.wood, -.97, step, .82, 16);
  for (const h of [.12, .34]) b.cyl(.28, .28, .034, m.iron, -.97, step + h, .82, 16);
  b.cyl(.229, .229, .019, art.basin, -.97, step + .423, .82, 16);
  b.table(1.02, -.89, 1.02, .51, .86);
  b.box(1.08, .105, .13, m.darkwood, .88, 1.59, back + .25);
  for (let i = 0; i < 5; i++) {
    const x = .48 + i * .194;
    const stem = b.box(.034, .37 + .042 * (i % 3), .034, i % 2 ? m.wood : m.iron, x, 1.15, back + .35);
    stem.rotation.z = .12 * Math.sin(i * 2.7);
    b.box(.14, .057, .044, m.iron, x, 1.23 + .035 * (i % 3), back + .35);
  }
  if (tier >= 2) {
    for (let i = 0; i < 4; i++) b.box(.48, .047, .10, m.castmetal,
      1.01, .94 + .041 * i, -.97 + .067 * i, .12 * Math.sin(i));
    b.box(.71, .49, .49, m.wood, 1.19, step, -1.12);
  }
  if (tier === 3) {
    const awningX = 2.42, awningZ = -.88;
    b.box(1.46, .10, 1.5, m.cobble, awningX, .03, awningZ);
    for (const z of [-1.52, -.25]) {
      b.box(.13, 1.87, .13, m.darkwood, 3.02, .10, z);
      b.brace(3.0, 1.45, 2.70, 1.85, z, .082, m.wood);
    }
    b.box(1.53, .10, 1.60, m.slate, awningX, 1.97, awningZ).rotation.z = -.24;
    b.table(2.34, awningZ, .79, .53, .85);
    for (let i = 0; i < 4; i++) b.box(.51, .042, .087, m.iron, 2.31,
      .95 + .035 * (i % 2), awningZ - .18 + .12 * i, .10 * Math.sin(i));
  }
  for (const side of [-1, 1]) b.underplant(side * 1.82, .025, 1.76, .19, .16, 710 + side, 0x9b8658, true);
  b.tileSurface(m.brick, 1.62, 2.48);
}

const blacksmith: Model = b => {
  if (b.nativeParts) { nativeBlacksmith(b); return; }
  const t = b.t, m = M();
  const wm = t >= 1 ? m.stone : m.wood; b.box(3.8, 2.4, 0.3, wm, 0, 0, -1.6); b.box(0.3, 2.4, 3.2, wm, -1.8, 0, 0); b.box(0.3, 2.4, 3.2, wm, 1.8, 0, 0);
  b.gable(3.8, 3.4, 1.4, t >= 1 ? m.slate : m.thatch, 0, 2.4, 0, 0.4);
  b.box(1.1, 1.1, 1.1, m.darkstone, -0.8, 0, -0.9); b.box(0.7, 0.2, 0.7, m.glow, -0.8, 1.1, -0.9);
  b.chimney(-0.8, 3.0, -0.9, 1.8, m.darkstone); b.box(0.6, 0.55, 0.4, m.iron, 0.8, 0.45, 0.2); b.box(0.3, 0.45, 0.3, m.log, 0.8, 0, 0.2);
  b.box(1.4, 0.15, 0.7, m.wood, 1.2, 0.9, -1.1);
  b.cyl(0.4, 0.4, 0.45, m.log, 2.6, 0, 1.4, 9); b.box(0.1, 1.6, 0.1, m.darkwood, -1.9, 0, 1.9); b.box(1.0, 0.1, 0.1, m.darkwood, -1.4, 1.5, 1.9); b.box(0.5, 0.6, 0.06, m.iron, -1.4, 0.85, 1.9);
  b.furnish(() => {
    b.box(3.35, 0.06, 2.85, m.cobble, 0, 0, 0);
    b.table(1.1, -0.85, 1.15, 0.55, 0.84);
    for (const [i, x] of [0.72, 0.98, 1.25, 1.43].entries()) {
      b.box(0.06, 0.045, 0.38, m.iron, x, 0.96, -0.84, 0.17 * i);
    }
    b.cyl(0.28, 0.22, 0.44, m.wood, -1.02, 0, 0.88, 10);
    b.cyl(0.24, 0.24, 0.04, m.glass, -1.02, 0.40, 0.88, 10);
    for (const x of [-1.40, -1.12, -0.84]) b.logH(0.53, 0.08, m.log, x, 0.15, -1.25, 'z');
  });
};

function nativeMint(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 4.12 + tier * .094, base = .226, high = 2.97 + .190 * tier;
  const depth = 3.33, front = 1.65, back = front - depth;
  const wall = tier >= 2 ? m.stone : m.brick;
  b.pavedDisc(3.21, .075, art.gravel, .009, -.070, .035, 43, .105);
  b.box(width + .272, base + .062, depth + .26, m.darkstone, 0, -.078, -.011);
  b.box(width, .093, depth, m.cobble, 0, base - .048, -.011);
  b.rearWall(width, high, .266, wall, 0, base, back);
  for (const sign of [-1, 1]) {
    const side = sign * width * .50;
    for (const [z, length] of [[-1.189, .801], [0, .50], [1.162, .748]]) {
      b.box(.254, high, length, wall, side, base, z);
    }
    for (const z of [-.52, .52]) {
      b.box(.254, 1.56, .54, wall, side, base, z);
      b.box(.254, high - 2.33, .54, wall, side, base + 2.33, z);
      b.window(side - sign * .081, base + 1.94, z, sign * Math.PI / 2, .42, .72);
      b.box(.354, .100, .655, m.stoneMat, side + sign * .077, base + 1.439, z);
    }
  }
  const windows = width * .325;
  b.piercedWall(width, high, .277, wall, 0, base, front,
    [[0, 0, .965, 1.82], [-windows, 1.266, .602, .887], [windows, 1.266, .602, .887]]);
  b.box(.985, 1.82, .13, m.door, 0, base, 1.78);
  for (const sign of [-1, 1]) {
    for (let i = 0; i < 6; i++) {
      b.box(.236 + .085 * (i % 2), .286, .31, m.stoneMat, sign * .562, base + .294 * i, front + .079);
    }
    b.window(sign * windows, base + 1.70, front + .015, 0, .51, .84);
    b.box(.719, .123, .29, m.stoneMat, sign * windows, base + 1.242, front + .14);
    b.box(.699, .136, .277, m.stoneMat, sign * windows, base + 2.165, front + .097);
    for (const dx of [-.249, 0, .249]) b.box(.032, .859, .033, m.iron, sign * windows + dx, base + 1.277, front + .152);
  }
  b.box(1.48, .11, .38, m.stone, 0, .013, 2.03);
  b.box(1.39, .112, .309, m.stone, 0, .112, 1.881);
  b.box(width + .104, .224, depth + .219, m.stoneMat, 0, base + high - .128, -.010);
  for (const sign of [-1, 1]) {
    for (let i = 0; i < 11; i++) b.box(.116, .117, .118, m.stoneMat, -1.87 + i * .374,
      base + high - .229, -.011 + sign * 1.756);
  }
  for (const sign of [-1, 1]) for (const z of [back, front]) {
    const side = sign * width * .50;
    for (let i = 0; i < Math.floor((high - .04) / .356); i++) {
      const length = i % 2 ? .376 : .256;
      b.rubble(side - sign * .085, base + i * .356 + .013, z, length, .344, .320, 733 + i * 7 + z);
    }
  }
  b.pitchedCover(width + .06, depth + .031, 1.33 + .145 * tier, 0, base + high + .086, -.011,
    .325, tier === 0 ? 'tile' : 'shingle', wall);

  const porchZ = 2.23, porchSpring = base + 1.93, arch = .72;
  if (tier === 0) {
    b.box(1.61, .184, .343, m.stone, 0, base + 1.88, front + .135);
  } else {
    b.box(2.24, .12, .740, m.stone, 0, .078, porchZ - .139);
    for (const side of [-1, 1]) {
      const x = side * .862;
      b.box(.397, .177, .40, m.stoneMat, x, .153, porchZ);
      b.cyl(.116, .140, porchSpring - .386, m.stoneMat, x, .334, porchZ, 16);
      b.cyl(.180, .142, .12, m.stoneMat, x, porchSpring - .196, porchZ, 16);
      b.box(.349, .092, .349, m.stoneMat, x, porchSpring - .081, porchZ);
    }
    b.archSpandrel(0, porchSpring, porchZ - .016, arch + .079, 2.096, arch + .188, .27, m.stone);
    b.arcadeArch(0, porchSpring, porchZ, arch, .307, m.stone);
    b.box(2.18, .102, .898, m.stoneMat, 0, porchSpring + arch + .168, porchZ - .367);
    b.box(2.19, .104, .872, m.slate, 0, porchSpring + arch + .253, porchZ - .341).rotation.x = -.105;
    if (tier >= 2) {
      const plaque = b.cyl(.168, .168, .038, art.rawGold, 0, 0, porchZ + .169, 22);
      plaque.rotation.x = Math.PI / 2;
      plaque.position.y = porchSpring + arch + .089;
      for (let i = 0; i < 7; i++) {
        const yy = plaque.position.y + .070 * Math.sin(i * Math.PI * 2 / 7);
        b.sphere(.017, m.iron, .070 * Math.cos(i * Math.PI * 2 / 7), yy, porchZ + .190).scale.z = .38;
      }
    }
  }
  const stackX = 1.29, stackZ = -.89, stackBase = base + high + .61;
  b.chimney(stackX, stackBase, stackZ, .83 + .095 * tier, tier <= 1 ? m.brick : m.stone);
  b.box(.751, .119, .755, m.stoneMat, stackX, stackBase + .793 + .095 * tier, stackZ);
  if (tier >= 3) b.flag(0, base + high + 1.84, -.235, 1.59, .87);
  for (const side of [-1, 1]) {
    const x = side * (width * .53 + .11);
    b.underplant(x, .031, 1.40, .25, .237, 658 + side, 0xb9a584, false);
    b.underplant(x - side * .09, .026, 1.81, .21, .155, 662 + side, 0xa39a67, true);
  }
  b.furnish(() => {
    b.table(.94, -.72, 1.24, .59, .82);
    for (let i = 0; i < 5; i++) b.cyl(.056, .057, .013, art.rawGold,
      .69 + .118 * i, .898, -.678 + .057 * Math.sin(i), 14);
    b.box(.372, .46, .32, m.darkwood, -.89, .154, -.87);
    b.box(.312, .082, .28, m.iron, -.89, .617, -.87);
    b.cyl(.067, .079, .31, m.iron, -.89, .701, -.87, 12);
    b.logH(.46, .042, m.wood, -.89, .983, -.87);
  });
  b.tileSurface(m.stone, 1.47, 1.63);
  if (tier < 2) b.tileSurface(m.brick, 1.41, 1.99);
}

const mint: Model = b => {
  if (b.nativeParts) { nativeMint(b); return; }
  const t = b.t, m = M();
  b.box(4.6, 0.4, 4, m.darkstone, 0, -0.1, 0); b.box(4, 3.2, 3.4, m.stone, 0, 0.3, 0);
  b.pyramid(5.2, 4.4, 1.9, t >= 1 ? m.gold : m.slate, 0, 3.5, 0);
  for (const x of [-1.4, 1.4]) b.cyl(0.28, 0.3, 3, m.plaster, x, 0.3, 2.0, 10);
  b.box(3.4, 0.35, 0.6, m.stone, 0, 3.0, 2.0); b.box(0.9, 1.6, 0.15, m.door, 0, 0.3, 1.75);
  b.window(-1.5, 1.9, 1.72); b.window(1.5, 1.9, 1.72);
  b.chimney(1.3, 4.4, -1, 1.2); b.flag(0, 5.2, 0, 1.6);
};


/** A fire station: a brick engine house with a big red door, a hose tower and a water cart standing out front. */
function nativeFireStation(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 4.24 + tier * .135, depth = 3.08, front = depth / 2, base = .179;
  const height = 2.53 + tier * .198, wall = tier >= 1 ? m.brick : m.plaster;
  const bay = -.57, radius = .92, spring = base + 1.37 + .062 * tier;
  b.pavedDisc(3.41, .072, art.gravel, .11, -.068, .216, 45, .123);
  b.box(width + .283, .262, depth + .301, m.darkstone, 0, -.078, 0);
  b.box(width, .062, depth, m.cobble, 0, base - .048, 0);
  b.rearWall(width, height, .246, wall, 0, base, -front + .082);
  for (const sign of [-1, 1]) b.box(.23, height, depth - .226, wall, sign * width / 2, base, 0);
  const windowX = 1.456, windowY = 1.615 + .071 * tier;
  b.piercedWall(width, height, .226, wall, 0, base, front - .095, [
    [bay, 0, 2.132, spring + radius + .154 - base],
    [windowX, windowY - .449 - base, .58, .891],
  ]);
  b.archSpandrel(bay, spring, front - .096, radius - .044, 2.132, radius + .154, .228, wall);
  b.arcadeArch(bay, spring, front + .054, radius, .271, m.stone);
  for (const sign of [-1, 1]) for (let i = 0; i < 5; i++) {
    b.box(.195 + .099 * (i % 2), .275, .286, art.limestone,
      bay + sign * .968, base + i * (spring - base) / 5, front + .014);
  }
  for (const [direction, extra, yaw] of [[-1, .049, .099], [1, .102, -.188]]) {
    b.box(.842, spring - base, .114, art.fireDoor, bay + direction * (.458 + extra), base, front - .033, yaw);
    for (let i = 0; i < 5; i++) b.box(.024, spring - base - .075, .051, art.fireDoor,
      bay + direction * (.145 + extra + i * .135), base + .036, front + .036 + .024 * i, yaw);
    for (const y of [base + .261, base + .946]) b.box(.641, .077, .043, m.iron,
      bay + direction * .472, y, front + .099, yaw);
  }
  b.voussoir(bay, spring, front - .045, .001, radius - .057, 0, Math.PI, .077, art.fireDoor);
  b.box(2.40, .061, .473, m.cobble, bay, .087, front + .205);
  b.window(windowX, windowY, front - .041, 0, .529, .842);
  for (const x of [-width * .49, width * .49]) {
    for (let i = 0; i < Math.floor(height / .402); i++) b.rubble(x, base + .401 * i,
      front -.075, .286 + .155 * (i % 2), .376, .318, 631 + i + x);
  }
  b.pitchedCover(width + .026, depth, 1.27 + .191 * tier, 0, base + height, -.016, .333,
    tier >= 2 ? 'shingle' : 'tile', wall);

  const towerX = 1.72 + .090 * tier, towerZ = -.973, ledge = base + height + 1.39 + .265 * tier;
  b.box(1.11, ledge, 1.16, wall, towerX, 0, towerZ);
  b.box(1.317, .118, 1.312, art.limestone, towerX, ledge - .108, towerZ);
  for (const dx of [-.40, .40]) for (const dz of [-.42, .42]) {
    b.box(.149, .714, .157, m.darkwood, towerX + dx, ledge + .004, towerZ + dz);
  }
  for (const y of [.197, .344, .491]) for (const dx of [-.429, .429]) {
    b.box(.089, .071, .797, m.darkwood, towerX + dx, ledge + y, towerZ);
  }
  b.box(1.182, .095, 1.205, m.darkwood, towerX, ledge + .705, towerZ);
  b.pyramid(1.42, 1.42, .896 + tier * .070, m.slate, towerX, ledge + .789, towerZ);
  b.cyl(.104, .201, .287, art.rawGold, towerX, ledge + .173, towerZ, 19);
  if (tier >= 3) b.flag(towerX, ledge + 1.83 + tier * .062, towerZ, 1.41, .89);

  const cartX = -.983, cartZ = 2.732, axleY = .282, axleZ = cartZ -.175;
  b.logH(1.14, .061, m.iron, cartX, axleY, axleZ);
  for (const side of [-1, 1]) {
    const x = cartX + side * .504;
    b.box(.093, .109, 1.43, m.darkwood, x - side * .092, .27, cartZ + .309);
    for (let i = 0; i < 3; i++) {
      const angle = i * Math.PI / 3;
      b.box(.075, .457, .045, m.wood, x, axleY - .2285, axleZ).rotation.x = angle;
    }
    b.logH(.123, .093, m.iron, x, axleY, axleZ);
    const wheel = new THREE.Mesh(new THREE.TorusGeometry(.24, .038, 9, 24), m.darkwood);
    wheel.position.set(x, axleY, axleZ);
    wheel.rotation.y = Math.PI / 2;
    wheel.castShadow = true;
    wheel.receiveShadow = true;
    b.g.add(wheel);
  }
  b.box(.923, .118, 1.043, m.wood, cartX, .307, cartZ);
  b.cyl(.319, .295, .538, m.wood, cartX, .421, cartZ -.093, 16);
  for (const y of [.506, .818]) b.cyl(.331, .332, .047, m.iron, cartX, y, cartZ -.093, 16);
  b.pavedDisc(.298, .027, m.darkwood, cartX, .948, cartZ -.093, 16);
  b.cyl(.080, .080, .111, m.iron, cartX, .966, cartZ -.093, 12);
  for (const [x, z] of [[1.50, 2.22], [1.73, 2.53]]) {
    b.cyl(.132, .105, .276, m.wood, x, .019, z, 12);
    b.cyl(.142, .14, .040, m.iron, x, .25, z, 12);
  }
  b.tileSurface(m.brick, 1.54, 2.016);
}

const firestation: Model = b => {
  if (b.nativeParts) { nativeFireStation(b); return; }
  const t = b.t, m = M(), red = new THREE.MeshStandardMaterial({ color: 0xa8362a, roughness: 0.8 });
  b.box(4.2, 2.2, 3.0, t >= 1 ? m.stone : m.plaster, 0, 0, 0); b.gable(4.2, 3.0, 1.2 + t * 0.2, t >= 1 ? m.slate : m.tile, 0, 2.2, 0, 0.35);
  b.box(2.0, 1.7, 0.12, red, -0.5, 0, 1.52); b.box(0.12, 1.7, 0.14, m.darkwood, -0.5, 0, 1.55);
  b.box(1.1, 3.6, 1.1, m.stone, 1.7, 0, -0.9); b.pyramid(1.4, 1.4, 0.9, m.slate, 1.7, 3.6, -0.9);
  b.cyl(0.55, 0.55, 0.7, m.wood, -1.4, 0.55, 2.4, 10).rotation.z = Math.PI / 2; b.box(1.4, 0.15, 0.7, m.darkwood, -1.4, 0.35, 2.4);
  for (const dz of [-0.3, 0.3]) b.cyl(0.3, 0.3, 0.1, m.darkwood, -1.4, 0.3, 2.4 + dz * 1.2, 10).rotation.x = Math.PI / 2;
};

function nativeWell(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const radius = 1.05 + .069 * tier, wall = .26 + .016 * tier, coping = .89 + .032 * tier;
  b.pavedDisc(1.70 + .077 * tier, .067, tier >= 2 ? m.cobble : art.gravel, 0, -.046, 0, 40, .11);
  b.pavedDisc(radius + .113, .111, m.darkstone, 0, -.02, 0, 24, .04);
  const count = b.nativeParts?.level === 0 ? 17 : 12;
  const step = Math.PI * 2 / count;
  for (let course = 0; course < 4; course++) for (let i = 0; i < count; i++) {
    const angle = (i + .49 * (course % 2)) * step;
    const lift = (coping - .104) / 4;
    const tint = .72 + .24 * (Math.sin(i * 5.13 + course * 17.12) * .5 + .5);
    b.voussoir(0, .079 + course * lift, 0, radius - wall, radius + .025 * Math.sin(i * 8.41 + course),
      angle + .010, angle + step - .010, lift - .004, art.limestone, true, tint);
  }
  for (let i = 0; i < count; i++) b.voussoir(0, coping - .014, 0, radius - wall - .062, radius + .072,
    i * step + .013, (i + 1) * step - .013, .117, art.limestone, true, .94 + .24 * (i % 5) / 4);
  b.pavedDisc(radius - wall + .023, .017, art.basin, 0, .257, 0, 36, .014);

  const uprightX = radius - .056, axleY = 1.91;
  for (const sign of [-1, 1]) {
    const x = sign * uprightX;
    b.box(.288, .164, .37, m.darkstone, x, .01, -.051);
    b.box(.167, 2.273, .186, m.darkwood, x, .128, -.051);
    b.brace(x, 2.0, x - sign * .38, 2.343, -.043, .115, m.wood);
    b.box(.238, .095, .229, m.iron, x, axleY - .045, -.049);
  }
  b.box(radius * 2 + .204, .116, .190, m.darkwood, 0, 2.285, -.048);
  b.logH(radius * 2 + .184, .079, m.iron, .073, axleY, -.051);
  b.cutLog(.648, .142, 0, axleY, -.049, Math.PI / 2, 519);
  for (let i = 0; i < 13; i++) b.logH(.025, .154 + .005 * (i % 2), m.straw,
    -.192 + .029 * i, axleY, -.047);
  const lever = b.box(.058, .287, .064, m.iron, uprightX + .208, axleY - .250, -.042);
  lever.rotation.x = .55;
  b.logH(.213, .047, m.wood, uprightX + .291, axleY - .221, -.122);
  b.cyl(.010, .010, axleY - .741, m.straw, .047, .741, .100, 8);

  const bucketRadius = .162, bucketY = .467;
  b.cyl(bucketRadius, bucketRadius * .81, .052, m.darkwood, .047, bucketY, .100, 14);
  for (let i = 0; i < 12; i++) {
    const angle = i * Math.PI / 6;
    const stave = b.box(.078, .223, .031, i % 3 ? m.wood : m.darkwood,
      .047 + .147 * Math.sin(angle), bucketY + .024, .100 + .147 * Math.cos(angle), angle);
    stave.rotateX(.12);
  }
  for (const y of [.054, .184]) for (let i = 0; i < 12; i++) {
    b.voussoir(.047, bucketY + y, .100, .15, .177, i * Math.PI / 6, (i + 1) * Math.PI / 6, .031, m.iron, true);
  }
  b.voussoir(.047, bucketY + .205, .10, .149, .173, 0, Math.PI, .020, m.iron);
  if (tier >= 1) for (const [x, z, seed] of [[-1.42, -.54, 91], [-1.12, -1.02, 96], [.98, -.97, 101]]) {
    b.underplant(x, .033, z, .146, .175 + .025 * tier, seed, 0x9d987d, false);
  }
  if (tier >= 3) {
    const x = -.87, z = 1.15;
    b.box(.59, .105, .52, m.stone, x, .006, z);
    for (const offset of [-.242, .242]) b.box(.598, .176, .068, m.stoneMat, x, .104, z + offset);
    for (const offset of [-.266, .266]) b.box(.075, .176, .51, m.stoneMat, x + offset, .104, z);
    b.box(.46, .018, .409, art.basin, x, .176, z);
  }
}

const well: Model = b => {
  if (b.nativeParts) { nativeWell(b); return; }
  const t = b.t, m = M();
  b.cyl(1.0, 1.1, 0.9, t >= 2 ? m.stone : m.stone, 0, 0, 0, 14); b.cyl(0.8, 0.8, 0.05, m.glass, 0, 0.8, 0, 14);
  b.box(0.18, 2.4, 0.18, m.darkwood, -1, 0, 0); b.box(0.18, 2.4, 0.18, m.darkwood, 1, 0, 0);
  b.logH(2.2, 0.09, m.log, 0, 2.05, 0, 'x'); b.box(0.35, 0.3, 0.35, m.wood, 0.4, 0.7, 0);
  if (t >= 2) { b.cyl(1.5, 1.6, 0.35, m.darkstone, 0, -0.05, 0, 18); }
};

function nativeChapel(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const length = 5 + tier * 1.6, width = 3.2 + tier * .9, high = 2.8 + tier * .9;
  const centre = .4, east = centre + length / 2, west = centre - length / 2, base = .17;
  const cladding = [m.mud, m.plaster, m.stone, m.stone][tier];
  const finish = tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle';
  const towerW = 2 + tier * .4, towerH = 5 + tier * 1.4;
  const windows = Array.from({ length: 2 + tier }, (_, i) =>
    -length / 2 + 1.6 + i * (length - 2.4) / (1 + tier));
  const windowRadius = .266 + .028 * tier, windowY = high * .55;
  const windowBase = windowY - .58, windowSpring = windowY + .258;
  const windowSpan = windowRadius * 2 + .322;
  const jambs: WallOpening[] = windows.map(x => [x - centre, windowBase - base, windowSpan, windowSpring + windowRadius + .177 - windowBase]);

  b.box(length + .24, .26, width + .29, m.darkstone, centre, -.089, 0);
  b.box(length - .03, .071, width - .05, m.cobble, centre, base - .061, 0);
  b.box(.28, high - base, width - .23, cladding, west + .16, base, 0);
  for (const sign of [-1, 1]) {
    const z = sign * width * .50;
    b.piercedWall(length, high - base, .27, cladding, centre, base, z, jambs);
    for (const x of windows) {
      for (const edge of [-1, 1]) b.box(.161, windowSpring - windowBase, .261, m.stone,
        x + edge * (windowRadius + .08), windowBase, z + sign * .013);
      b.archSpandrel(x, windowSpring, z, windowRadius, windowSpan, windowRadius + .177, .267, cladding);
      b.arcadeArch(x, windowSpring, z + sign * .106, windowRadius, .161, m.stoneMat);
      const glazing = tier >= 2 ? art.chapelGlass : m.glass;
      b.box(windowRadius * 1.89, windowSpring - windowBase, .031, glazing, x, windowBase, z - sign * .110);
      b.voussoir(x, windowSpring - .001, z - sign * .11, .001, windowRadius * .947, 0, Math.PI, .029, glazing);
      b.box(windowSpan + .153, .091, .412, m.stoneMat, x, windowBase - .088, z + sign * .029);
      const mullion = tier >= 2 ? m.lead : m.darkwood;
      b.box(.036, windowSpring - windowBase + .251, .048, mullion, x, windowBase, z - sign * .081);
      b.box(windowRadius * 1.86, .026, .047, mullion, x, windowY, z - sign * .080);
      if (tier >= 2) for (const edge of [-1, 1]) b.brace(x + edge * .111, windowSpring - .118,
        x, windowSpring + .085, z - sign * .076, .023, mullion);
    }
    if (tier > 0) {
      b.box(length + .083, .113, .137, m.stone, centre, high - .201, z + sign * .017);
      for (let i = 0; i + 1 < windows.length; i++) {
        const x = .5 * (windows[i] + windows[i + 1]);
        const buttress = tier >= 2 ? high - .30 : high * .56;
        b.box(.309, buttress, .298, m.stone, x, .112, z + sign * .213);
        b.box(.476, .123, .49, m.stone, x, .10, z + sign * .228);
        b.box(.367, .135, .376, m.stoneMat, x, buttress + .097, z + sign * .221).rotation.x = sign * .18;
        if (tier >= 2) b.box(.329, .13, .394, m.stone, x, high * .44, z + sign * .236);
      }
    }
    for (const x of [west + .27, east - .31]) {
      b.underplant(x, .02, z + sign * .28, .23, .19 + .038 * tier, 733 + x + sign, 0xa59a69, tier < 2);
    }
  }
  b.pitchedCover(length + .020, width - .10, 1.6 + tier * .6, centre, high, 0, .39, finish, cladding, false, .24);
  if (tier >= 1) b.pavedDisc(1.05 + .126 * tier, .052, art.gravel, east + .44, -.045, 0, 29, .137);

  // The door stays on the east wall even when the last tier adds a passage tower in front.
  const doorway = new THREE.Group(), world = b.g;
  doorway.position.x = east - .127;
  doorway.rotation.y = Math.PI / 2;
  world.add(doorway);
  b.g = doorway;
  const doorRadius = .542 + tier * .045, doorSpring = 1.58 + tier * .173;
  b.piercedWall(width, high - base, .277, cladding, 0, base, 0,
    [[0, 0, doorRadius * 2 + .29, doorSpring + doorRadius + .2 - base]]);
  for (const side of [-1, 1]) b.box(.155, doorSpring - base, .303, m.stone,
    side * (doorRadius + .071), base, .053);
  b.archSpandrel(0, doorSpring, .017, doorRadius, doorRadius * 2 + .29, doorRadius + .2, .266, cladding);
  b.arcadeArch(0, doorSpring, .117, doorRadius, .249, m.stone);
  b.box(doorRadius * 2 - .036, doorSpring - base, .106, m.door, 0, base, .015);
  b.voussoir(0, doorSpring, .013, .001, doorRadius - .025, 0, Math.PI, .101, m.darkwood);
  b.box(doorRadius * 2 + .392, .096, .429, m.stone, 0, .014, .286);
  b.g = world;

  const tower = (x: number, portal: boolean) => {
    const feet = portal ? 2.50 : base, top = towerH - 1.38;
    const side = towerW * .50, opening = Math.max(.41, towerW * .37);
    b.box(towerW + .18, .219, towerW + .19, m.darkstone, x, -.048, 0);
    b.box(towerW, top - feet, towerW, cladding, x, feet, 0);
    if (portal) {
      for (const sign of [-1, 1]) b.box(towerW, feet, .34, m.stone, x, 0, sign * (side - .17));
      const gate = new THREE.Group();
      gate.position.x = x + side - .087;
      gate.rotation.y = Math.PI / 2;
      world.add(gate);
      b.g = gate;
      const archSpring = 1.60, archRadius = .864;
      b.archSpandrel(0, archSpring, 0, archRadius, towerW, feet - archSpring, .269, m.stone);
      b.arcadeArch(0, archSpring, .109, archRadius, .25, m.stone);
      for (const sign of [-1, 1]) b.box(side - archRadius, archSpring, .30, m.stone,
        sign * (side + archRadius) * .5, 0, 0);
      b.g = world;
    }
    b.box(towerW + .153, .131, towerW + .153, m.stoneMat, x, top - .095, 0);
    for (const signX of [-1, 1]) for (const signZ of [-1, 1]) {
      b.box(.425, 1.386, .427, tier === 0 ? m.darkwood : m.stone,
        x + signX * (side - .209), top, signZ * (side - .211));
    }
    b.box(towerW + .18, .148, towerW + .18, m.stone, x, towerH - .130, 0);
    b.logH(opening + .504, .070, m.darkwood, x, towerH - .29, 0);
    b.cyl(.16 + .018 * tier, .343 + .042 * tier, .469, art.rawGold, x, top + .284, 0, 20);
    b.cyl(.068, .068, .127, m.iron, x, top + .198, 0, 12);
    const peak = portal ? 3.0 : 2.2 + tier * .7;
    b.pyramid(towerW + .51, towerW + .51, peak, portal ? m.copper : (tier >= 2 ? m.slate : m.tile), x, towerH, 0);
    b.cyl(.038, .054, .687, m.iron, x, towerH + peak - .011, 0, 12);
    b.box(.418, .058, .057, m.iron, x, towerH + peak + .458, 0);
  };
  tower(west - towerW * .50 + .075, false);
  if (tier === 3) tower(east + towerW * .50 - .50, true);
  b.tileSurface(m.stone, 1.48, 1.70);
  b.tileSurface(m.darkstone, 1.4, 1.54);
}

const chapel: Model = b => {
  if (b.nativeParts) { nativeChapel(b); return; }
  const t = b.t, m = M(), wm = t === 0 ? m.wood : t === 1 ? m.plaster : m.stone, rm = t >= 2 ? m.slate : t === 1 ? m.tile : m.thatch;
  const nave = 5 + t * 1.6, nw = 3.2 + t * 0.9, nh = 2.8 + t * 0.9;
  b.box(nave, nh, nw, wm, 0.4, 0, 0); b.gable(nave, nw, 1.6 + t * 0.6, rm, 0.4, nh, 0, 0.5);
  const tw = 2 + t * 0.4, th = 5 + t * 1.4, tx = -nave / 2 - tw / 2 + 0.4;
  b.box(tw, th, tw, t >= 1 ? m.stone : m.wood, tx, 0, 0); b.pyramid(tw + 0.5, tw + 0.5, 2.2 + t * 0.7, t >= 2 ? m.slate : m.tile, tx, th, 0);
  b.box(0.12, 0.9, 0.12, m.gold, tx, th + 2.2 + t * 0.7, 0); b.box(0.5, 0.12, 0.12, m.gold, tx, th + 2.65 + t * 0.7, 0);
  b.box(0.9, 1.6, 0.15, m.door, nave / 2 + 0.4 - 0.05, 0, 0).rotation.y = Math.PI / 2;
  for (let i = 0; i < 2 + t; i++) { const x = -nave / 2 + 1.6 + i * (nave - 2.4) / (1 + t); b.window(x, nh * 0.55, nw / 2 + 0.02, 0, 0.5, 1.1); b.window(x, nh * 0.55, -nw / 2 - 0.02, 0, 0.5, 1.1); }
  if (t >= 2) { for (let i = 0; i < 3; i++) b.box(0.4, nh + 0.8, 0.5, m.stone, -nave / 2 + 2 + i * 1.8, 0, nw / 2 + 0.3), b.box(0.4, nh + 0.8, 0.5, m.stone, -nave / 2 + 2 + i * 1.8, 0, -nw / 2 - 0.3); }
  if (t === 3) { b.box(tw, th, tw, m.stone, nave / 2 + 0.4 - 0.5 + tw / 2, 0, 0); b.pyramid(tw + 0.5, tw + 0.5, 3, m.copper, nave / 2 + 0.4 - 0.5 + tw / 2, th, 0); b.box(0.12, 0.9, 0.12, m.gold, nave / 2 - 0.1 + tw / 2, th + 3, 0); b.box(1.6, 1.6, 0.1, m.stained, 0.4, nh * 0.7, nw / 2 + 0.06); b.box(1.2, 1.2, 0.1, m.stained2, 0.4, nh * 0.7, -nw / 2 - 0.06); }
};

/** Native houses retain their footprint and door coordinates across all four tiers. */
function nativeHouse(b: B) {
  const m = M(), art = landmarkMats(), t = b.t;
  const { w, d, eaveY, h: rise, o } = houseGeo(t);
  const low = t < 2;
  const base = [0, 0.45, 0.45, 0.50][t];
  const doorX = [0.8, -0.9, 0, 0][t], doorWidth = [0.83, 0.89, 1.04, 1.18][t];
  const doorHeight = [1.46, 1.67, 1.98, 2.19][t];
  const face = d / 2, thickness = t === 0 ? 0.21 : t === 1 ? 0.27 : 0.36;
  const bodyMat = [m.mud, m.plaster, m.brick, m.brick][t];
  const ground: WallOpening[] = t === 0 ? [[-0.8, .74, .49, .55]]
    : t === 1 ? [[.78, .68, .68, .83]]
    : [-1, 1].flatMap(side => (t === 3 ? [0.68, 2.56] : [0.62, 2.36])
      .map(y => [side * w * .30, y, t === 3 ? .78 : .70, t === 3 ? 1.06 : .91] as const));
  const jetty = .35, jettyBase = 2.67;
  const loft: WallOpening[] = [-w * .245, w * .245].map(x => [x, .38, .67, .84]);
  // The other walls, each as seen by someone who stands in front of it (so x runs the other way at the back). The back door and what stands by it
  // keep clear of the kitchen garden (`houseOption`), and the last tier's windows clear of its stair turret.
  const backDoor: WallOpening | undefined = [undefined, [1.38, 0, .74, 1.60], [1.35, 0, .82, 1.74], [1.20, 0, .86, 1.88]][t] as WallOpening | undefined;
  const backWindows: WallOpening[] = t === 0 ? [[-.35, .74, .49, .55]]
    : t === 1 ? [[-.62, .68, .68, .83]]
    : t === 2 ? [[-1.41, .62, .70, .91], [0, .62, .70, .91], [-1.41, 2.36, .70, .91], [1.35, 2.36, .70, .91]]
    : [[-1.59, .68, .78, 1.06], [-.20, .68, .78, 1.06], [-1.59, 2.56, .78, 1.06], [-.20, 2.56, .78, 1.06], [1.20, 2.56, .78, 1.06]];
  const sideWindow = (side: number): WallOpening[] => t === 0 ? [] : t === 1 ? [[side * .22, .42, .60, .78]]
    : [[0, t === 3 ? 2.56 : 2.36, t === 3 ? .78 : .70, t === 3 ? 1.06 : .91]];
  /** Build on the wall that faces `turn`: for `build` that wall looks towards +z, like the front. */
  const facing = (turn: number, build: () => void) => {
    const outer = b.g, wall = new THREE.Group();
    wall.rotation.y = turn;
    outer.add(wall);
    b.g = wall; build(); b.g = outer;
  };
  const height = t === 1 ? 2 : eaveY - base;
  const houseShell = (width: number, depth: number, y: number, wallHeight: number, openings: readonly WallOpening[],
    back: readonly WallOpening[], sides?: (side: number) => WallOpening[]) => {
    const z = depth / 2 - thickness / 2;
    b.piercedWall(width, wallHeight, thickness, bodyMat, 0, y, z, openings);
    facing(Math.PI, () => b.piercedWall(width, wallHeight, thickness, bodyMat, 0, y, z, back));
    for (const side of [-1, 1]) facing(side * Math.PI / 2, () =>
      b.piercedWall(depth - 2 * thickness, wallHeight, thickness, bodyMat, 0, y, (width - thickness) / 2, sides?.(side) ?? []));
    b.box(width - thickness, .10, depth - thickness, t < 2 ? m.wood : m.cobble, 0, y - .10, 0);
  };
  if (base > 0) b.box(w + .22, base + .17, d + .21, m.darkstone, 0, -.17, 0);
  const stoneCount = b.nativeParts?.level === 0 ? 13 : 7;
  for (let i = 0; i < stoneCount; i++) {
    const x = (i + .5) * w / stoneCount - w / 2;
    if (Math.abs(x - doorX) < doorWidth * .65) continue;
    const stoneHeight = .13 + .06 * (.5 + .5 * Math.sin(i * 3.14 + t));
    b.rubble(x, -.035, face - .015, w / stoneCount + .04, stoneHeight, .25, i + t * 31);
  }
  houseShell(w, d, base, height, [[doorX, 0, doorWidth, doorHeight], ...ground], backDoor ? [backDoor, ...backWindows] : backWindows,
    t >= 2 ? sideWindow : undefined);
  if (t === 1) {
    b.box(w + .67, .22, d + .67, m.darkwood, 0, 2.45, 0);
    houseShell(w + .7, d + .7, jettyBase, 1.7, loft, loft, sideWindow);
    b.joists(w + .4, 2.27, face + .26, b.nativeParts?.level === 0 ? 8 : 5);
    b.joists(w + .4, 2.27, face + .26, 5, -1);
  }
  if (low) {
    b.pitchedCover(w + (t === 1 ? .7 : 0), d + (t === 1 ? .7 : 0), rise, 0, eaveY, 0, o,
      t === 0 ? 'thatch' : 'tile', bodyMat);
    for (const side of [-1, 1]) {
      const x = side * (w / 2 - .13);
      b.box(.21, height + .14, .21, m.darkwood, x, base - .04, face - .025);
      b.brace(x, base + .33, x - side * .43, height + base - .02, face + .012, .112, m.wood);
      b.box(.20, height + .08, .20, m.darkwood, x, base - .04, -face + .024);
      b.box(.14, height, .135, m.darkwood, side * w / 2, base, -.34);
      b.box(.14, .13, d, m.darkwood, side * w / 2, height + base - .17, 0);
      if (t === 1) {
        b.box(.15, 1.68, .20, m.darkwood, x + side * .335, jettyBase, face + jetty);
        b.brace(x + side * .29, jettyBase + .15, x + side * .04, eaveY - .02, face + jetty, .099, m.darkwood);
        for (const z of [-1.0, .56, face + .23]) b.box(.16, 1.66, .16, m.darkwood,
          side * (w / 2 + .35), jettyBase, z);
      }
    }
    b.box(w, .14, .17, m.darkwood, 0, height + base - .15, face + .028);
  } else {
    b.pitchedCover(d - .02, w, rise, 0, eaveY, 0, o, 'shingle', undefined, true, .025);
    const steps = t === 2 ? 4 : 5;
    for (const side of [-1, 1]) {
      const z = side * (face + .02);
      b.stepGable(w, .31, eaveY, z, m.brick, steps);
      for (let step = 0; step < steps; step++) {
        const outer = w * (1 - (step + .6) / (steps + .8));
        const next = w * (1 - (step + 1.6) / (steps + .8));
        for (const sx of [-1, 1]) b.box((outer - next) / 2 + .12, .09, .40, m.darkstone,
          sx * (outer + next) / 4, eaveY + (step + 1) * .55 - .015, z);
      }
    }
    for (const y of [base + .17, 2.81, eaveY - .21]) b.box(w + .10, .086, .14, m.stoneMat, 0, y, face + .019);
    for (const side of [-1, 1]) for (let i = 0; i < Math.floor((eaveY - base) / .42); i++) {
      const reach = i % 2 ? .29 : .44;
      b.box(reach, .395, .26, m.stone, side * (w / 2 - reach / 2 + .04), base + i * .42, face - .10);
      b.box(.23, .395, reach, m.stone, side * (w / 2 - .095), base + i * .42, face - reach / 2 - .058);
    }
  }
  const finishOpening = ([x, bottom, span, tall]: WallOpening, y: number, z: number) => {
    const centre = y + bottom + tall / 2;
    b.window(x, centre, z - thickness * .47, 0, span - .13, tall - .16);
    b.box(span + .18, .078, thickness * .87, low ? m.wood : m.stoneMat,
      x, y + bottom - .025, z - .045);
    if (low) {
      b.shutters(x, centre, z + .057, t === 1 ? m.shutter : m.wood, 0, span * .5 + .105);
    } else {
      const spring = y + bottom + tall;
      const lintelPieces = b.nativeParts?.level === 0 ? 7 : b.flush ? 3 : 5;   // (`flush`: the light model's back and side walls)
      for (let i = 0; i < lintelPieces; i++) {
        const start = .25 + i * (Math.PI - .50) / lintelPieces;
        const end = .25 + (i + 1) * (Math.PI - .50) / lintelPieces;
        b.voussoir(x, spring - span * .33, z + .03, span * .46, span * .46 + .12,
          start + .018, end - .018, .16, i % 2 ? m.stone : m.stoneMat, false, .86 + i * .027);
      }
    }
  };
  for (const opening of ground) finishOpening(opening, base, face);
  if (t === 1) for (const opening of loft) finishOpening(opening, jettyBase, face + jetty);
  for (const side of [-1, 1]) facing(side * Math.PI / 2, () => {
    b.flush = b.nativeParts?.level !== 0;
    for (const opening of sideWindow(side)) finishOpening(opening, t === 1 ? jettyBase : base, w / 2 + (t === 1 ? jetty : 0));
    if (!low) for (const y of [2.81, eaveY - .21]) b.box(d - .10, .086, .14, m.stoneMat, 0, y, w / 2 + .019);
    b.flush = false;
  });
  facing(Math.PI, () => {
    const fine = b.nativeParts?.level === 0;
    b.flush = !fine;   // (the light model spares the bevels here: they are half its weight)
    for (const opening of backWindows) finishOpening(opening, base, face);
    if (t === 1) for (const opening of loft) finishOpening(opening, jettyBase, face + jetty);
    for (let i = 0; i < stoneCount; i++) {
      const x = (i + .5) * w / stoneCount - w / 2;
      if (backDoor && Math.abs(x - backDoor[0]) < backDoor[2] * .65) continue;
      b.rubble(x, -.035, face - .015, w / stoneCount + .04, .13 + .06 * (.5 + .5 * Math.sin(i * 2.41 + t)), .25, 57 + i + t * 31);
    }
    if (backDoor) {
      const [x, , span, tall] = backDoor;
      // (plain boards in a frame: a leaf of `m.door` would swing with the front door)
      b.box(span - .042, tall - .06, .11, m.darkwood, x, base + .02, face - thickness * .44);
      for (const jamb of [-1, 1]) b.box(.08, tall, .10, low ? m.darkwood : m.stoneMat, x + jamb * (span / 2 + .02), base, face + .01);
      for (const y of [.36, 1.22]) b.box(span * .72, .055, .03, m.iron, x - span * .09, base + y, face - thickness * .44 + .07);
      b.sphere(.036, m.iron, x + span * .34, base + tall * .5, face - thickness * .44 + .09);
      b.box(span + .20, .072, .31, low ? m.wood : m.stoneMat, x, base - .03, face + .006);
      b.box(span + .32, .15, low ? .16 : .24, low ? m.darkwood : m.stoneMat, x, base + tall, face + (low ? .022 : .01));
      for (let step = 0; step < 2; step++) b.rubble(x, -.065, face + .15 + step * .23, span + .16 + step * .07, base * (1 - step / 2) + .06, .33, 211 + t * 13 + step);
    }
    // the beams of the low houses; the string courses, corner stones and the loft hatch with its hoist of the brick ones
    if (low) {
      const post = t === 0 ? .42 : .38;
      b.box(w, .14, .17, m.darkwood, 0, height + base - .15, face + .028);
      b.box(.15, height, .16, m.darkwood, post, base, face + .012);
      for (const side of [-1, 1]) if (!(backDoor && side > 0)) {
        const x = side * (w / 2 - .13);
        b.brace(x, base + .30, x - side * .52, height + base - .04, face + .012, .112, m.wood);
      }
      if (t === 0) b.brace(post + .06, base + .18, post + .66, height + base - .06, face + .012, .105, m.wood);
      else {
        b.box(w + .64, .13, .15, m.darkwood, 0, jettyBase + .02, face + jetty);
        b.box(w + .64, .13, .15, m.darkwood, 0, eaveY - .15, face + jetty);
        b.box(.14, 1.62, .15, m.darkwood, 0, jettyBase, face + jetty);
        for (const side of [-1, 1]) {
          b.box(.15, 1.68, .20, m.darkwood, side * (w / 2 + .205), jettyBase, face + jetty);
          b.brace(side * .05, jettyBase + .14, side * .40, eaveY - .10, face + jetty, .095, m.darkwood);
          b.brace(side * (w / 2 + .16), jettyBase + .15, side * (w / 2 - .09), eaveY - .10, face + jetty, .095, m.darkwood);
        }
      }
    } else {
      for (const y of [base + .17, 2.81, eaveY - .21]) {
        const door = y < 1 ? backDoor! : undefined, left = -w / 2 - .05, right = w / 2 + .05;
        for (const [from, to] of door ? [[left, door[0] - door[2] / 2 - .1], [door[0] + door[2] / 2 + .1, right]] : [[left, right]])
          b.box(to - from, .086, .14, m.stoneMat, (from + to) / 2, y, face + .019);
      }
      for (const side of t === 3 ? [-1] : [-1, 1]) for (let i = 0; i < Math.floor((eaveY - base) / .42); i++) {
        const reach = i % 2 ? .29 : .44;
        b.box(reach, .395, .26, m.stone, side * (w / 2 - reach / 2 + .04), base + i * .42, face - .10);
        b.box(.23, .395, reach, m.stone, side * (w / 2 - .095), base + i * .42, face - reach / 2 - .058);
      }
      b.box(.74, .92, .05, m.stoneMat, 0, eaveY + .22, face + .185);
      b.box(.58, .78, .06, m.darkwood, 0, eaveY + .28, face + .20);
      for (const y of [.42, .84]) b.box(.46, .045, .025, m.iron, 0, eaveY + y, face + .24);
      b.box(.12, .13, .86, m.darkwood, 0, eaveY + 1.22, face + .48);
      b.cyl(.075, .075, .06, m.iron, 0, eaveY + 1.10, face + .80, 10).rotation.z = Math.PI / 2;
      b.box(.022, .62, .022, m.wood, 0, eaveY + .52, face + .86);
      b.climber(-.70, .02, face + .08, base + 2.3, .28, 640 + t * 9);
    }
    if (t === 3) for (const y of [2.05, 4.55]) b.window(w / 2 + .24, y, face - .39 + (y < 3 ? .92 : .88), 0, .20, .62);
    // a water butt under the eaves, firewood against the wall, and what grows along it
    const butt = t === 0 ? -1.42 : -w / 2 + .26;
    const staves = fine ? 14 : 9;
    b.cyl(.185, .165, .56, m.wood, butt, -.02, face + .21, staves);
    for (const y of [.09, .41]) b.cyl(.192, .188, .035, m.iron, butt, y, face + .21, staves);
    b.cyl(.165, .165, .012, m.glass, butt, .535, face + .21, staves);
    if (low) {
      const from = t === 0 ? .82 : -.24, across = t === 0 ? 4 : 3;
      for (let i = 0; i < across * 2 + 1; i++) {
        const row = Math.floor(i / across);
        b.logH(.34, .082, m.bark, from + (i % across) * .17 + (row % 2) * .085, .07 + row * .145, face + .17, 'z');
      }
    }
    for (const x of fine ? [-w * .30, w * .06] : [-w * .30]) b.underplant(x, .02, face + .15, .24, .23, 402 + t * 7 + x, 0xab8889, t === 0);
    b.flush = false;
  });
  b.box(doorWidth - .042, doorHeight - .07, .12, m.door, doorX, base + .025, face - thickness * .44)
    .material = m.darkwood;
  b.box(doorWidth + .21, .075, .35, t === 0 ? m.wood : m.stoneMat, doorX, base - .03, face + .009);
  const risers = base > 0 ? 3 : 1;
  for (let step = 0; step < risers; step++) {
    const height = base > 0 ? base * (1 - step / risers) : .084;
    b.rubble(doorX + Math.sin(step * 2.4) * .016, -.065, face + .18 + step * .276,
      doorWidth + .24 + step * .071, height + .067, .41, 141 + t * 13 + step);
  }
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 8 : 4); i++) {
    const x = doorX + Math.sin(i * 5.39) * (.44 + (i % 3) * .13);
    b.rubble(x, -.076, face + .38 + i * .13, .20 + (i % 3) * .096, .095, .23, 300 + i);
  }
  const chimneyX = w * .28, chimneyZ = low ? -d * .15 : -.25;
  const chimneyY = t === 0 ? 2.78 : eaveY + .67;
  const chimneyTall = t === 0 ? 1.15 : 1.83;
  b.chimney(chimneyX, chimneyY, chimneyZ, chimneyTall, low ? m.brick : m.stone);
  b.box(.75, .095, .75, m.darkstone, chimneyX, chimneyY + chimneyTall - .03, chimneyZ);
  for (const x of [-.125, .125]) b.cyl(.084, .103, .23, m.clay, chimneyX + x, chimneyY + chimneyTall + .06, chimneyZ, 12);
  if (t === 3) {
    b.box(1.69, .21, .75, m.stoneMat, 0, 3.4, face + .27);
    for (let i = 0; i <= 8; i++) b.box(.039, .56, .039, m.iron, -.77 + i * .191, 3.61, face + .58);
    b.box(1.58, .048, .062, m.iron, 0, 4.12, face + .58);
    b.cyl(.85, .96, 6.55, m.brick, -w / 2 - .24, .12, -face + .39, 24);
    b.cone(1.08, 2.28, m.slate, -w / 2 - .24, 6.67, -face + .39, 24);
    b.flag(.52, 8.22, 0, 1.84);
  }
  const potX = face > 1.8 ? w * .29 : doorX - 1.03;
  b.cyl(.21, .14, .27, m.clay, potX, .03, face + .19, 14);
  b.cyl(.218, .20, .04, m.clay, potX, .27, face + .19, 14);
  b.underplant(potX, .29, face + .19, .20, .38, 182 + t, 0xab8889);
  for (const sign of [-1, 1]) b.underplant(sign * (w / 2 - .13), .04, face + .15,
    .29, .20, 72 * sign + t, 0xa3a36a, t === 0);
  if (t === 0) {
    for (let i = 0; i < 5; i++) b.logH(.90 + (i % 2) * .14, .09, m.bark,
      -w / 2 + .32 + (i % 3) * .17, .11 + Math.floor(i / 3) * .14, face - .04, 'z');
    b.box(.54, .048, .34, art.gravel, -w / 2 + .37, -.011, face + .08);
  }
  // Bricks are hand-sized. Set their texture scale on the house pieces alone.
  b.tileSurface(m.brick, 1.62, 2.48);
}

// A village house evolves through four regional styles: wattle-and-daub hut, jettied half-timber cottage,
// Flemish brick townhouse with a crow-stepped gable, and a patrician house with tower.
const house: Model = b => {
  const t = b.t, m = M(), w = [4.0, 4.3, 4.7, 5.3][t], d = [3.2, 3.4, 3.6, 3.8][t];
  if (b.nativeParts) nativeHouse(b);
  else if (t === 0) {
    b.box(w, 1.7, d, m.mud, 0, 0, 0);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) b.box(0.2, 1.8, 0.2, m.log, sx * w / 2, 0, sz * d / 2);
    b.gable(w, d, 2.1, m.thatch, 0, 1.7, 0, 0.6);
    b.box(0.8, 1.35, 0.12, m.door, w * 0.2, 0, d / 2 + 0.03); b.window(-w * 0.22, 1.0, d / 2 + 0.03, 0, 0.4, 0.45);
    b.smoke.push(new THREE.Vector3(w * 0.15, 3.9, 0));
    for (let i = 0; i < 3; i++) { b.logH(1.4, 0.2, m.log, -w / 2 - 0.5, 0.2 + (i % 2) * 0.36, d / 2 - 0.5 + (i > 1 ? 0.2 : -i * 0.3), 'z'); }
  } else if (t === 1) {
    b.box(w + 0.3, 0.55, d + 0.3, m.stone, 0, -0.1, 0);
    b.box(w, 2.0, d, m.timber, 0, 0.45, 0);
    b.box(w + 0.8, 0.22, d + 0.8, m.darkwood, 0, 2.45, 0);          // jetty beam
    b.joists(w + 0.4, 2.22, d / 2 + 0.38, 5, 1); b.joists(w + 0.4, 2.22, d / 2 + 0.38, 5, -1);
    b.box(w + 0.7, 1.7, d + 0.7, m.timber, 0, 2.67, 0);              // overhanging upper floor
    b.gable(w + 0.7, d + 0.7, 2.0, m.tile, 0, 4.37, 0, 0.5);
    b.box(0.85, 1.55, 0.14, m.door, -w * 0.22, 0.45, d / 2 + 0.03);
    b.window(w * 0.2, 1.5, d / 2 + 0.05); b.shutters(w * 0.2, 1.5, d / 2 + 0.08, m.shutter, 0, 0.5);
    for (const x of [-w * 0.25, w * 0.25]) { b.window(x, 3.4, d / 2 + 0.4); b.shutters(x, 3.4, d / 2 + 0.43, m.shutterRed, 0, 0.5); }
    b.chimney(w * 0.28, 5.3, -d * 0.15, 1.5);
  } else if (t === 2) {
    b.box(w + 0.3, 0.55, d + 0.3, m.stone, 0, -0.1, 0);
    b.box(w, 4.1, d, m.flemish, 0, 0.45, 0);
    b.quoins(w, d, 4.0); b.gableZ(d, w, 2.2, m.slate, 0, 4.55, 0, 0.45);
    b.stepGable(w, 0.55, 4.55, d / 2 - 0.1, m.flemish, 4); b.stepGable(w, 0.55, 4.55, -d / 2 + 0.1, m.flemish, 4);
    b.box(1.0, 1.9, 0.16, m.door, 0, 0.45, d / 2 + 0.04); b.box(1.5, 0.28, 0.3, m.stoneMat, 0, 2.35, d / 2 + 0.05);
    for (const x of [-w * 0.3, w * 0.3]) for (const y of [1.6, 3.35]) { b.box(0.8, 1.05, 0.12, m.stoneMat, x, y - 0.05, d / 2 + 0.04); b.window(x, y + 0.3, d / 2 + 0.1, 0, 0.5, 0.75); b.shutters(x, y + 0.3, d / 2 + 0.12, m.shutterBlue, 0, 0.5); }
    b.chimney(w * 0.3, 6.2, 0, 1.6, m.stone);
  } else {
    b.box(w + 0.4, 0.6, d + 0.4, m.stone, 0, -0.1, 0);
    b.box(w, 4.9, d, m.flemish, 0, 0.5, 0);
    b.quoins(w, d, 4.8, 0.5); b.gableZ(d, w, 2.6, m.slate, 0, 5.4, 0, 0.5);
    b.stepGable(w, 0.6, 5.4, d / 2 - 0.1, m.flemish, 5); b.stepGable(w, 0.6, -0.0 + 5.4, -d / 2 + 0.1, m.flemish, 5);
    b.box(1.2, 2.2, 0.18, m.door, 0, 0.5, d / 2 + 0.05); b.box(1.9, 0.3, 0.34, m.stoneMat, 0, 2.7, d / 2 + 0.06);
    for (const x of [-w * 0.32, w * 0.32]) for (const y of [1.8, 3.6]) { b.box(0.9, 1.15, 0.12, m.stoneMat, x, y - 0.05, d / 2 + 0.04); b.window(x, y + 0.3, d / 2 + 0.1, 0, 0.55, 0.85); b.shutters(x, y + 0.3, d / 2 + 0.12, m.shutterRed, 0, 0.55); }
    b.box(1.8, 0.3, 0.9, m.stoneMat, 0, 3.9, d / 2 + 0.4); b.box(1.8, 0.5, 0.08, m.iron, 0, 4.2, d / 2 + 0.8);  // balcony
    b.cyl(0.95, 1.05, 6.6, m.flemish, -w / 2 - 0.3, 0.2, -d / 2 + 0.4, 14); b.cone(1.3, 2.4, m.slate, -w / 2 - 0.3, 6.8, -d / 2 + 0.4, 14);
    b.chimney(w * 0.3, 7.4, 0, 1.8, m.stone); b.flag(w * 0.1, 8.5, 0, 2.0);
  }
  if (t === 1 || t === 2) {
    const z = -d * 0.25, x = w / 2 + 0.35;
    for (const dz of [-1.0, 1.0]) b.cyl(0.042, 0.05, 1.62, m.darkwood, x, 0, z + dz, 6);
    b.box(0.025, 0.026, 2.0, m.darkwood, x, 1.58, z);
    for (const [dz, width, height, ink] of [[-0.42, 0.59, 0.68, 0xd9cbb2], [0.39, 0.52, 0.46, 0x997067]]) {
      const laundry = new THREE.Mesh(new THREE.PlaneGeometry(width, height), new THREE.MeshStandardMaterial({ color: ink, roughness: 0.98, side: THREE.DoubleSide }));
      laundry.name = 'wash-line'; laundry.userData.fixed = true; laundry.rotation.y = Math.PI / 2;
      laundry.position.set(x, 1.58 - height / 2, z + dz); b.g.add(laundry);
    }
  }
};

// The central hall is the heart of the village: a palisaded longhall, a timber manor, a Flemish cloth hall with belfry,
// and finally a castle.
/** The wall round the town hall of the lower tiers, with an opening at the front (+z): a ring of sharpened stakes leaning outwards, tied with a rail (the first tier), planks (the second) and, at the
 *  top of the three, a low dressed-stone wall with iron-tipped railings. `r` is its radius; the stakes lean out by `lean` and their tips are sharpened. */
function hallWall(b: B, t: number, r: number) {
  const m = M(), gap = 2.3 / r, lean = 0.2, n = Math.round([30, 36, 40][t]), h = [2.2, 2.5, 1.1][t];
  const stake = new THREE.Vector3();
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2 + 0.07; if (Math.abs(((a + Math.PI * 2) % (Math.PI * 2)) - Math.PI / 2) < gap) continue;
    const c = Math.cos(a), s = Math.sin(a), tall = h * (0.9 + 0.2 * ((i * 7) % 5) / 4);
    if (t === 2) {   // the stone wall: a short piece of wall between every two railings, turned to follow the ring
      const w = (Math.PI * 2 * r) / n + 0.05;
      b.box(w, h, 0.55, m.stone, c * r, 0, s * r, -a + Math.PI / 2); b.box(w * 0.98, 0.2, 0.75, m.darkstone, c * r, h, s * r, -a + Math.PI / 2);
      if (i % 2 === 0) { b.box(0.14, 0.9, 0.14, m.iron, c * r, h + 0.2, s * r); b.cone(0.13, 0.3, m.iron, c * r, h + 1.1, s * r, 4); }
      continue;
    }
    const post = b.cyl(0.17, 0.22, tall, m.log, 0, 0, 0, 7), tip = b.cone(0.17, 0.55, m.log, 0, 0, 0, 7);
    stake.set(s, 0, -c);   // (the axis that tips the post towards the outside)
    for (const [o, y] of [[post, tall / 2], [tip, tall + 0.275]] as const) { o.quaternion.setFromAxisAngle(stake, lean); o.position.set(c * (r + Math.sin(lean) * y), Math.cos(lean) * y, s * (r + Math.sin(lean) * y)); }
  }
  if (t < 2) {   // a rail tying the stakes together, in straight pieces between them, and a taller post either side of the opening
    const rail = (a0: number, a1: number, y: number) => { const x0 = Math.cos(a0) * r, z0 = Math.sin(a0) * r, x1 = Math.cos(a1) * r, z1 = Math.sin(a1) * r; b.box(Math.hypot(x1 - x0, z1 - z0), 0.1, 0.12, m.darkwood, (x0 + x1) / 2, y, (z0 + z1) / 2, -Math.atan2(z1 - z0, x1 - x0)); };
    for (let k = 0; k < 28; k++) { const a0 = gap + Math.PI / 2 + (k / 28) * (Math.PI * 2 - 2 * gap), a1 = gap + Math.PI / 2 + ((k + 1) / 28) * (Math.PI * 2 - 2 * gap); rail(a0, a1, 0.9); if (t === 1) rail(a0, a1, 1.7); }
  }
  for (const sx of [-1, 1]) { const a = Math.PI / 2 + sx * (gap + 0.04); b.cyl(0.22, 0.26, [2.9, 3.2, 2.0][t], m.darkwood, Math.cos(a) * r, 0, Math.sin(a) * r, 8); b.sphere(0.2, m.iron, Math.cos(a) * r, [2.9, 3.2, 2.0][t] + 0.15, Math.sin(a) * r); }
}

function nativeGuildHall(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const w = tier === 0 ? 9 : 9.4, d = tier === 0 ? 5.4 : 5.6;
  const h = tier === 0 ? 3 : 3.6, face = d / 2, material = tier === 0 ? m.wood : m.plaster;
  const openings = [-.34, -.167, .167, .34].map(part => part * w);
  b.box(w + .223, .211, d + .195, m.darkstone, 0, -.107, 0);
  b.box(w, .071, d, m.wood, 0, .023, -.014);
  b.rearWall(w, h, .215, material, 0, .081, -face + .069);
  b.piercedWall(w, h, .268, material, 0, .081, face - .092,
    [[0, 0, 1.49, 2.26 + .131 * tier], ...openings.map(x => [x, 1.167, .765, 1.010] as const)]);
  for (const sign of [-1, 1]) {
    b.box(.227, h, d - .187, material, sign * w * .50, .081, 0);
    for (const x of [sign * .82, sign * w * .242, sign * w * .492]) {
      b.rubble(x, -.036, face + .028, .348, .211, .317, 812 + x);
      b.box(.211, h - .11, .219, m.darkwood, x, .172, face + .009);
    }
    b.brace(sign * .82, h - .672, sign * 1.35, h -.086, face + .109, .112, m.wood);
    b.brace(sign * w * .24, .225, sign * w * .304, .981, face + .104, .134, m.darkwood);
    b.box(.19, .152, d + .11, m.darkwood, sign * w * .50, h -.113, -.006);
  }
  for (const x of openings) {
    b.window(x, 1.754, face - .055, 0, .725, .978);
    if (tier === 1) b.shutters(x, 1.744, face + .074, m.shutterBlue, 0, .498);
  }
  b.box(w + .137, .188, .22, m.darkwood, 0, h -.103, face + .031);
  b.box(1.43, 2.22 + .105 * tier, .127, m.door, 0, .079, face + .05);
  b.box(1.84, .131, .417, m.stone, 0, -.013, face + .211);
  b.box(1.88, .159, .25, m.darkwood, 0, 2.293 + .13 * tier, face + .048);
  b.pitchedCover(w, d, tier === 0 ? 3.2 : 3.1, 0, h + .076, 0, tier === 0 ? .66 : .62,
    tier === 0 ? 'thatch' : 'tile', material);
  const az = face + .58;
  for (const sign of [-1, 1]) {
    const x = sign * 2.13;
    b.table(x, az - .034, 1.12, .356, .437);
    b.cyl(.224, .155, .307, m.clay, sign * 3.13, .021, az, 16);
    b.underplant(sign * 3.13, .31, az, .249, .383, 911 + sign, 0xb5a497, false);
  }
  b.box(2.21, .061, 1.87, art.gravel, 0, -.025, az + .749);
}

const townhall: Model = b => {
  const t = b.t, m = M();
  if (t === 0) {
    if (b.nativeParts) nativeGuildHall(b);
    else {
      b.room(9, 3, 5.4, m.wood, 0, 0, 0, 1.4, 2.2); b.gable(9, 5.4, 3.2, m.thatch, 0, 3, 0, 0.8);
      b.box(1.4, 2.2, 0.15, m.door, 0, 0, 2.75); for (const x of [-3, -1.5, 1.5, 3]) b.window(x, 1.8, 2.75);
    }
    b.smoke.push(new THREE.Vector3(2.5, 6.2, -0.5)); b.smoke.push(new THREE.Vector3(-2.5, 6.2, -0.5));
    hallWall(b, 0, 7.0);
    for (const x of [-5.3, 5.3]) b.cyl(0.7, 0.8, 0.9, m.hay, x * 0.85, 0, -3.8, 10);
    b.flag(-2.8, 6.05, 0, 3.3, 2.3);
  } else if (t === 1) {
    if (b.nativeParts) nativeGuildHall(b);
    else {
      b.room(9.4, 3.6, 5.6, m.timber, 0, 0, 0, 1.4, 2.3); b.box(9.5, 0.25, 5.7, m.darkwood, 0, 3.4, 0); b.joists(9.4, 3.2, 2.95, 9, 1); b.joists(9.4, 3.2, 2.95, 9, -1); b.gable(9.4, 5.6, 3.1, m.tile, 0, 3.6, 0, 0.7);
      b.box(1.4, 2.3, 0.15, m.door, 0, 0, 2.85); for (const x of [-3.2, -1.6, 1.6]) { b.window(x, 2.0, 2.88); b.shutters(x, 2.0, 2.9, m.shutterBlue, 0, 0.5); }
    }
    b.box(4, 3.1, 4.6, m.timber, 3.8, 0, 4.4); b.gable(4.6, 4, 2.4, m.tile, 3.8, 3.1, 4.4, 0.5);
    b.cyl(1.3, 1.4, 5.8, m.stone, -4.2, 0, 2.8, 14); b.cone(1.7, 2.7, m.slate, -4.2, 5.8, 2.8, 14);
    b.chimney(2.4, 5.6, -1.2, 1.6); b.flag(-4.2, 8.5, 2.8, 2.8, 2.3);
    hallWall(b, 1, 9.2);
  } else if (t === 2) {
    // Flemish cloth hall: arcaded ground floor, stepped gables, central belfry
    b.box(12, 0.5, 6.4, m.stone, 0, -0.1, 0);
    b.room(11, 5.2, 5.4, m.flemish, 0, 0.4, -0.3, 1.58, 2.42);
    if (b.nativeParts) b.box(1.58, 2.42, 0.15, m.door, 0, 0.4, 2.45);
    for (let i = 0; i < 7; i++) { const x = -4.5 + i * 1.5; b.cyl(0.26, 0.3, 3.2, m.stoneMat, x, 0.4, 2.8, 10); }
    if (b.nativeParts) {
      const art = landmarkMats();
      b.box(10.78, 0.065, 1.78, m.cobble, 0, 0.39, 2.78);
      b.box(10.9, 0.055, 0.93, art.gravel, 0, 0.34, 3.72);
      b.box(3.1, 0.17, 4.85, art.gravel, 0, 0.15, 6.29).rotation.x = 0.074;
      for (let i = 0; i < 7; i++) {
        const x = -4.5 + i * 1.5;
        b.box(0.66, 0.15, 0.67, m.darkstone, x, 0.45, 2.8);
        b.box(0.58, 0.11, 0.60, m.stone, x, 2.61, 2.8);
        if (i < 6) b.arcadeArch(x + 0.75, 2.68, 2.8, 0.49, 0.52);
      }
      for (const sign of [-1, 1]) {
        const x = sign * 4.5;
        b.cyl(0.30, 0.23, 0.49, m.clay, x, 0.43, 3.38, 12);
        b.underplant(x, 0.90, 3.38, 0.38, 0.62, sign * 52, 0xb7af81);
        for (let i = 0; i < 6; i++) {
          b.underplant(x + sign * .14, 0.62 + i * 0.41, 3.06, 0.30, 0.31, i + sign * 34, 0x899455);
        }
        b.table(sign * 2.93, 2.47, 1.15, 0.36, 0.83);
        for (const dz of [2.28, 2.55]) b.cyl(0.13, 0.10, 0.20, m.clay, sign * 2.8, 0.94, dz, 8);
      }
    }
    b.box(11.2, 0.5, 1.2, m.stoneMat, 0, 3.6, 2.5); b.box(11.2, 0.3, 1.3, m.stoneMat, 0, 0.4, 2.55).visible = false;
    for (let i = 0; i < 6; i++) { const x = -3.75 + i * 1.5; b.window(x, 2.4, 2.35, 0, 0.7, 1.5); b.window(x, 4.6, 2.43, 0, 0.55, 1.0); }
    if (b.nativeParts) b.pitchedCover(11, 5.4, 2.8, 0, 5.6, -.3, .42, 'shingle', m.flemish);
    else b.gable(11, 5.4, 2.8, m.slate, 0, 5.6, -0.3, 0.45);
    for (const sx of [-1, 1]) b.stepGable(5.4, 0.6, 5.6, sx * 5.4, m.flemish, 4, -0.3, 'x');
    // belfry
    b.box(3.2, 6.8, 3.2, m.flemish, 0, 4.0, -0.3); b.box(3.5, 0.4, 3.5, m.stoneMat, 0, 10.8, -0.3);
    b.box(2.7, 2.3, 2.7, m.stone, 0, 11.2, -0.3);
    for (const [x, z, ry] of [[0, 1.06, 0], [0, -1.66, 0], [1.36, -0.3, Math.PI / 2], [-1.36, -0.3, Math.PI / 2]] as const) b.box(0.9, 1.5, 0.16, m.iron, x, 11.5, z, ry);
    b.pyramid(3.2, 3.2, 3.8, m.slate, 0, 13.5, -0.3); b.box(0.16, 1.2, 0.16, m.gold, 0, 17.2, -0.3); b.sphere(0.32, m.gold, 0, 17.6, -0.3);
    for (const [x, z] of [[-1.3, 1.0], [1.3, 1.0], [-1.3, -1.6], [1.3, -1.6]]) b.cone(0.26, 1.1, m.slate, x, 13.5, z, 6);
    b.cyl(0.65, 0.65, 0.12, m.gold, 0, 8.6, 1.33, 16).rotation.x = Math.PI / 2;   // clock face
    b.flag(0, 17.9, -0.3, 3, 2.5);
    b.flag(-5.2, 5.6, 1.0, 2.4); b.flag(5.2, 5.6, 1.0, 2.4);
    hallWall(b, 2, 11.2);
  } else {
    // The Castle: a vast concentric fortress with a palace inside, in the manner of Harlech (curtain wall, drum towers, gatehouse, great hall, bakehouse, stables, wells and gardens
    // in the wards) and Blenheim (a palace of a great hall between two wings, corner pavilions, courts). Outer curtain 44 x 38 with sixteen towers; a barbican and a bridge in front (+z);
    // the outer ward holds stables, smithy, stalls, gardens and a training yard; an inner screen wall with its own gate opens on the palace court; the palace stands across the back
    // with a donjon rising behind its hall; the chapel, kitchens and granary stand in the side wards. Its footprint (30) is the largest of any building (see `footprint` in the core).
    const X = 22, Z = 19, wh = 6.2, Y = 0.2, black = new THREE.MeshStandardMaterial({ color: 0x0a0806, roughness: 1 });
    const lawn = groundMaterial(0x6f8a45), gravel = groundMaterial(0xb9ab8a);
    const hedge = new THREE.MeshStandardMaterial({ color: 0x2f5a2f, roughness: 0.95 }), leaf = new THREE.MeshStandardMaterial({ color: 0x3f7a35, roughness: 1 });
    const bloom = [0xe04a5a, 0xf2c14e, 0xf0f0f0, 0xd070d0], sack = new THREE.MeshStandardMaterial({ color: 0xcdb98a, roughness: 1 });
    const awn = [new THREE.MeshStandardMaterial({ color: 0xb03a2e, roughness: 1 }), new THREE.MeshStandardMaterial({ color: 0xe8e0cc, roughness: 1 })];
    const merlons = (x0: number, z0: number, x1: number, z1: number, y: number, step = 2.2) => { const n = Math.max(2, Math.round(Math.hypot(x1 - x0, z1 - z0) / step)); for (let i = 0; i < n; i++) { const f = (i + 0.5) / n; const alongX = Math.abs(x1 - x0) >= Math.abs(z1 - z0); b.box(alongX ? 1.05 : 0.5, 0.95, alongX ? 0.5 : 1.05, m.stone, x0 + (x1 - x0) * f, y, z0 + (z1 - z0) * f); } };   // a tooth as long as the wall is thin, not a cube
    // the doors of the two gates: two leaves hinged at the sides of the passage, standing open (swung in against the walls) and shutting while a battle is on (see `Effects.update`)
    const leaves = (hinge: number, z: number, h: number, th: number, mat: THREE.Material, bars: number[] = []) => {
      for (const s of [-1, 1]) {
        const leaf = new THREE.Group(); leaf.position.set(s * hinge, 0, z); leaf.userData.gate = true; leaf.userData.open = -s * Math.PI / 2; leaf.rotation.y = leaf.userData.open;
        const w = hinge, plank = new THREE.Mesh(new THREE.BoxGeometry(w, h, th), mat); plank.position.set(-s * w / 2, h / 2, 0); plank.castShadow = plank.receiveShadow = true; leaf.add(plank);
        for (const x of bars) if (Math.sign(x) === s || (x === 0 && s > 0)) { const bar = new THREE.Mesh(new THREE.BoxGeometry(0.12, h, 0.2), m.iron); bar.position.set(x - s * hinge, h / 2, 0.2); bar.castShadow = true; leaf.add(bar); }
        b.g.add(leaf); b.deck.push(leaf);
      }
    };
    const slit = (x: number, y: number, z: number, ry = 0) => { b.box(0.16, 0.9, 0.12, black, x, y, z, ry); };
    const round = (x: number, z: number, r: number, h: number, roof: number, flag = true) => {   // a drum tower: machicolated top, slate cone, arrow slits on the faces
      b.cyl(r, r + 0.2, h, m.stone, x, -0.2, z, 18); b.cyl(r + 0.3, r + 0.3, 0.55, m.darkstone, x, h - 0.6, z, 18); b.cone(r + 0.4, roof, m.slate, x, h - 0.05, z, 18);
      for (let k = 0; k < 4; k++) { const a = k * Math.PI / 2 + 0.4; slit(x + Math.cos(a) * (r + 0.02), h * 0.55, z + Math.sin(a) * (r + 0.02), -a + Math.PI / 2); }
      if (flag) b.flag(x, h + roof - 0.1, z, 2.2, 1.3);
    };
    // the ground: a stone plinth under the whole fortress, the lawn of the wards and a gravel way from the gate to the palace
    b.box(2 * X + 4, 3, 2 * Z + 4, m.darkstone, 0, -3, 0);
    b.box(2 * X + 4, 0.2, 2 * Z + 4, m.stone, 0, 0, 0);   // (as wide as the plinth: its top would otherwise lie in the ground beside the slab and flicker)
    b.box(2 * X - 1, 0.04, 2 * Z - 1, lawn, 0, Y, 0);
    b.box(4.4, 0.06, Z + 5.4 - 2.4, gravel, 0, Y, (Z + 5.4 + 2.4) / 2);
    for (const side of [-1, 1]) {
      const length = X - 1.5 - 2.2;
      b.box(length, 0.06, 2.4, gravel, side * (length / 2 + 2.2), Y, 6.3);
    }
    // ---- the outer curtain wall, with sixteen towers
    b.box(2 * X + 1.4, wh, 1.4, m.stone, 0, 0, -Z); merlons(-X, -Z - 0.3, X, -Z - 0.3, wh, 2.2);
    for (const sx of [-1, 1]) {
      b.box(1.4, wh, 2 * Z - 1.4, m.stone, sx * X, 0, 0); merlons(sx * (X + 0.3), -Z, sx * (X + 0.3), Z, wh, 2.2);
      const fw = X + 0.7 - 3.6; b.box(fw, wh, 1.4, m.stone, sx * (3.6 + fw / 2), 0, Z); merlons(sx * 3.6, Z + 0.3, sx * X, Z + 0.3, wh, 2.2);
    }
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) round(sx * X, sz * Z, 3.1, wh + 6.2, 4.4);                      // four great corner towers
    for (const sx of [-1, 1]) { for (const z of [-9.5, 0, 9.5]) round(sx * X, z, 1.9, wh + 3.0, 2.8, false); round(sx * 11, -Z, 1.9, wh + 3.0, 2.8, false); round(sx * 12, Z, 1.9, wh + 3.0, 2.8, false); }
    // the gatehouse: two big towers, a dark passage under a heavy lintel, a portcullis
    for (const sx of [-1, 1]) round(sx * 3.7, Z + 0.4, 2.1, wh + 4.6, 3.4);
    b.box(5.4, 2.6, 2.6, m.darkstone, 0, wh - 1.6, Z + 0.2); merlons(-2.6, Z + 1.4, 2.6, Z + 1.4, wh + 1.0, 1.8);
    if (b.nativeParts) {
      const art = landmarkMats();
      b.archSpandrel(0, 2.64, Z + 1.08, 1.54, 4.61, 2.18, 1.69, m.stone);
      b.arcadeArch(0, 2.64, Z + 1.93, 1.48, .48, art.limestone);
      for (const sign of [-1, 1]) {
        b.box(.594, 2.66, 1.67, m.stone, sign * 1.824, -.016, Z + 1.08);
        for (let i = 0; i < 7; i++) b.rubble(sign * 1.64, .375 * i, Z + 1.94,
          .416, .354, .441, 693 + sign + i);
      }
      for (const x of [-1.2, -.8, -.4, 0, .4, .8, 1.2]) b.box(.093, 1.21, .121, m.iron, x, 3.49, Z + 1.71);
    } else {
      b.box(3.2, 4.0, 0.3, black, 0, 0, Z + 1.55);
      for (const x of [-1.2, -0.4, 0.4, 1.2]) b.box(0.12, 4.0, 0.2, m.iron, x, 0, Z + 1.7);
    }
    // ---- the barbican: two walls run out from the gate to an outer arch, and a plank bridge crosses the ditch in front
    for (const sx of [-1, 1]) { b.box(1.0, wh - 1.0, 5.2, m.stone, sx * 2.7, 0, Z + 3.0); merlons(sx * 2.7, Z + 0.6, sx * 2.7, Z + 5.4, wh - 1.0, 1.9); round(sx * 2.7, Z + 5.4, 1.2, wh + 1.0, 1.8, false); }
    b.box(5.4, 1.5, 1.0, m.darkstone, 0, wh - 2.0, Z + 5.4); leaves(1.6, Z + 5.1, 3.8, 0.3, m.door, [-1.2, 0, 1.2]);
    b.box(3.4, 0.25, 3.4, m.darkwood, 0, 0, Z + 7.3); for (const sx of [-1, 1]) b.box(0.16, 1.0, 3.4, m.darkwood, sx * 1.6, 0, Z + 7.3);
    // ---- the inner screen wall and its gate, between the outer ward and the palace court
    const iz = 2.6;
    if (b.nativeParts) {
      for (const sign of [-1, 1]) b.box(13.87, 4.4, 1.0, m.stone, sign * 8.071, 0, iz);
      b.archSpandrel(0, 1.91, iz, 1.10, 2.44, 2.49, 1.01, m.stone);
      b.arcadeArch(0, 1.91, iz + .534, 1.065, .38);
    } else b.box(30, 4.4, 1.0, m.stone, 0, 0, iz);
    merlons(-15, iz, 15, iz, 4.4, 2.0);
    for (const sx of [-1, 1]) { round(sx * 2.4, iz + 0.4, 1.3, 7.2, 2.6); round(sx * 15, iz, 1.7, 7.6, 3.0); }
    b.box(3.0, 2.8, 1.6, m.darkstone, 0, 3.6, iz);
    if (!b.nativeParts) b.box(2.2, 3.0, 0.3, black, 0, 0, iz + 0.6);
    leaves(1.05, iz + 0.62, 2.8, 0.18, m.door);
    // ---- the palace: great hall pavilion between two wings, a back range, corner pavilions and a donjon behind
    b.box(28, 7, 6, m.stone, 0, 0, -14.2); b.gable(28, 6, 2.6, m.slate, 0, 7, -14.2, 0.5);
    for (const sx of [-1, 1]) { b.box(4.2, 5.6, 12.7, m.stone, sx * 11.9, 0, -4.85); b.gableZ(12.7, 4.2, 2.0, m.slate, sx * 11.9, 5.6, -4.85, 0.45); }
    b.box(10, 8.5, 3.6, m.stoneMat, 0, 0, -9.0); b.gableZ(3.6, 10, 3.0, m.slate, 0, 8.5, -9.0, 0.5);
    for (const x of [-3.6, -1.2, 1.2, 3.6]) { b.window(x, 3.4, -7.14, 0, 0.8, 2.6); b.window(x, 6.9, -7.14, 0, 0.6, 1.2); }
    b.box(3.4, 0.5, 1.8, m.stoneMat, 0, 0, -6.4); b.box(2.6, 0.4, 1.4, m.stoneMat, 0, 0.5, -6.3); b.box(1.5, 2.4, 0.12, m.door, 0, 0.9, -7.2);
    for (const x of [-1.8, 1.8]) b.box(0.4, 4.2, 0.4, m.stoneMat, x, 0, -6.2);
    b.box(4.4, 0.4, 2.0, m.stoneMat, 0, 4.2, -6.3); b.box(4.4, 0.7, 0.1, m.iron, 0, 4.6, -5.35);
    for (const sx of [-1, 1]) for (const z of [-9.5, -6.5, -3.5, -0.5]) for (const y of [1.6, 3.8]) b.window(sx * 9.76, y, z, -sx * Math.PI / 2, 0.55, 1.0);
    for (const x of [-12, -8, 8, 12]) { b.window(x, 2.2, -11.14, 0, 0.55, 1.3); b.window(x, 5.2, -11.14, 0, 0.5, 1.0); }
    // corner pavilions topped with copper cupolas (Blenheim's four towers)
    for (const sx of [-1, 1]) {
      b.box(5.2, 11.5, 5.2, m.stoneMat, sx * 14.9, 0, -14.2); b.box(5.8, 0.5, 5.8, m.darkstone, sx * 14.9, 11.5, -14.2); b.cyl(1.1, 1.3, 1.8, m.stone, sx * 14.9, 12.0, -14.2, 10); b.cone(1.5, 2.4, m.copper, sx * 14.9, 13.8, -14.2, 10);   /* copper cupolas gone green: the top tier's mark (painted.ts) */ b.sphere(0.3, m.gold, sx * 14.9, 16.4, -14.2); b.flag(sx * 14.9, 16.6, -14.2, 2.4, 1.3);
      for (const y of [3.0, 6.0, 9.0]) b.window(sx * 14.9, y, -11.54, 0, 0.6, 1.2);
    }
    // the donjon: a tall square tower rising out of the back range, with corner turrets and a spire
    const dz = -14.2;
    b.box(7.2, 15.5, 7.0, m.stone, 0, 0, dz); b.box(8.0, 0.6, 7.8, m.darkstone, 0, 15.0, dz);
    merlons(-3.8, dz - 3.8, 3.8, dz - 3.8, 15.6, 1.8); merlons(-3.8, dz + 3.8, 3.8, dz + 3.8, 15.6, 1.8); merlons(-3.8, dz - 3.8, -3.8, dz + 3.8, 15.6, 1.8); merlons(3.8, dz - 3.8, 3.8, dz + 3.8, 15.6, 1.8);
    for (const [x, z] of [[-3.6, dz - 3.6], [3.6, dz - 3.6], [3.6, dz + 3.6], [-3.6, dz + 3.6]]) { b.cyl(1.0, 1.1, 3.6, m.stone, x, 15.2, z, 10); b.cone(1.3, 2.6, m.slate, x, 18.8, z, 10); }
    for (const y of [10, 12.6]) for (const x of [-1.6, 1.6]) b.window(x, y, dz + 3.56, 0, 0.5, 1.2);
    b.cyl(2.2, 2.3, 1.2, m.darkstone, 0, 15.2, dz, 14); b.cone(2.4, 5.6, m.slate, 0, 16.4, dz, 14); b.sphere(0.4, m.gold, 0, 22.2, dz); b.flag(0, 22.5, dz, 3.4, 2.5);
    // ---- the palace court: lawns, hedged flower beds, gravel paths and a fountain
    b.box(19, 0.05, 8.4, lawn, 0, Y, -2.3);
    b.box(2.4, 0.07, 8.4, gravel, 0, Y, -2.3);
    for (const side of [-1, 1]) b.box(8.3, 0.07, 2.0, gravel, side * 5.35, Y, -2.3);
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) {
      const cx = sx * 5.2, cz = -2.3 + sz * 3.0;
      for (const [w, d, x, z] of [[4.2, 0.4, 0, -1.2], [4.2, 0.4, 0, 1.2], [0.4, 2.0, -2.1, 0], [0.4, 2.0, 2.1, 0]] as const) b.box(w, 0.5, d, hedge, cx + x, Y, cz + z);
      for (let k = 0; k < 4; k++) b.sphere(0.2, new THREE.MeshStandardMaterial({ color: bloom[(k + (sx > 0 ? 1 : 0) + (sz > 0 ? 2 : 0)) % 4], roughness: 0.8 }), cx - 1.0 + (k % 2) * 2.0, Y + 0.3, cz - 0.4 + Math.floor(k / 2) * 0.8);
    }
    if (b.nativeParts) {
      stoneBasin(b, 0, Y + .05, -2.3, 1.49, true);
      for (const sign of [-1, 1]) {
        b.yew(sign * 8.254, -.881, 588 + sign, 1.27);
        for (let i = 0; i < 31; i++) {
          const x = sign * (3.64 + .295 * (i % 12));
          const z = i < 16 ? .7 + Math.sin(i * 6.85) * .823 : -5.3 + Math.sin(i * 7.19) * .799;
          b.underplant(x, Y + .134, z, .309 + .041 * (i % 4), .251 + .073 * (i % 5), 514 + i * 7 + sign,
            bloom[(i + 1) % bloom.length]);
        }
      }
    } else {
      b.cyl(1.5, 1.6, 0.5, m.stone, 0, Y, -2.3, 16); b.cyl(1.2, 1.2, 0.2, m.glass, 0, Y + 0.45, -2.3, 16); b.cyl(0.22, 0.3, 1.5, m.stoneMat, 0, Y, -2.3, 8); b.sphere(0.3, m.stoneMat, 0, Y + 1.6, -2.3);
    }
    // ---- the west ward: a chapel with its bell tower, and the granary
    b.box(4.4, 4.6, 9.0, m.stone, -18, 0, -11.5); b.gableZ(9.0, 4.4, 2.4, m.slate, -18, 4.6, -11.5, 0.3);
    for (const z of [-14.5, -11.5, -8.5]) for (const sx of [-1, 1]) b.box(0.1, 2.0, 0.6, m.stained, -18 + sx * 2.22, 1.4, z);
    b.box(2.6, 9.0, 2.6, m.stone, -18, 0, -5.4); b.box(2.9, 0.4, 2.9, m.darkstone, -18, 7.4, -5.4); b.pyramid(3.0, 3.0, 3.4, m.slate, -18, 9.0, -5.4); b.box(0.12, 1.0, 0.12, m.gold, -18, 12.3, -5.4); b.box(0.5, 0.1, 0.1, m.gold, -18, 12.8, -5.4);
    for (const y of [5.0, 7.0]) b.box(0.9, 1.1, 0.14, m.iron, -18, y, -4.05); b.box(1.2, 2.2, 0.12, m.door, -18, 0, -4.05);
    b.box(5.0, 3.2, 5.0, m.wood, -18, 0, -0.4); b.gable(5.0, 5.0, 1.8, m.thatch, -18, 3.2, -0.4, 0.4); b.box(1.2, 1.9, 0.1, m.door, -18, 0, 2.15);
    for (let k = 0; k < 5; k++) b.box(0.6, 0.45, 0.5, sack, -19.8 + k * 0.7, Y, 3.0);
    // ---- the east ward: the great kitchen, the pantry and the bakehouse with its oven
    b.box(5.0, 3.8, 6.4, m.plaster, 18, 0, -12.6); b.gableZ(6.4, 5.0, 2.0, m.tile, 18, 3.8, -12.6, 0.35); b.chimney(16.5, 3.8, -14.0, 2.4); b.chimney(19.5, 3.8, -11.0, 2.4); b.box(1.1, 2.0, 0.1, m.door, 18, 0, -9.35);
    b.box(5.0, 3.0, 4.2, m.timber, 18, 0, -5.4); b.gableZ(4.2, 5.0, 1.6, m.tile, 18, 3.0, -5.4, 0.35); b.box(1.0, 1.9, 0.1, m.door, 18, 0, -3.25);
    b.box(4.6, 2.8, 3.2, m.stone, 18, 0, -0.2); b.gableZ(3.2, 4.6, 1.5, m.tile, 18, 2.8, -0.2, 0.3); b.cyl(1.0, 1.2, 2.0, m.brick, 20.6, 0, -0.2, 10); b.cone(1.1, 0.9, m.brick, 20.6, 2.0, -0.2, 10); b.chimney(16.6, 2.8, 0.6, 1.8); b.box(0.9, 1.8, 0.1, m.door, 18, 0, 1.45);
    // ---- the outer ward, west: the stables with their paddock, the herb and vegetable garden, a haystack and an orchard
    b.box(9.5, 3.0, 4.2, m.wood, -14, 0, 7.6); b.gable(9.5, 4.2, 1.8, m.thatch, -14, 3.0, 7.6, 0.4);
    for (let k = 0; k < 4; k++) b.box(1.1, 1.9, 0.1, m.door, -17.4 + k * 2.3, 0, 9.74);
    for (let k = 0; k < 7; k++) b.box(0.12, 1.1, 0.12, m.darkwood, -17.8 + k * 1.2, Y, 12.4); b.box(7.2, 0.1, 0.1, m.darkwood, -14.2, 0.7, 12.4); b.box(7.2, 0.1, 0.1, m.darkwood, -14.2, 0.35, 12.4);
    b.cone(1.1, 1.5, m.hay, -20, Y, 5.4, 8); b.cone(0.9, 1.2, m.hay, -19.4, Y, 12.0, 8);
    for (let r = 0; r < 3; r++) for (let c = 0; c < 2; c++) b.box(3.0, 0.3, 1.1, m.field, -9 - c * 3.6, Y, 13.8 + r * 1.5);
    for (const [x, z] of [[-19.4, 16.4], [-16.4, 16.8], [-8.0, 17.4]]) b.tree(1, 0.55, x, Y, z, x);
    // ---- the outer ward, east: the smithy, a training yard and the well
    b.box(5.4, 3.2, 4.2, m.timber, 15, 0, 7.6); b.gable(5.4, 4.2, 1.7, m.tile, 15, 3.2, 7.6, 0.35); b.chimney(16.8, 4.0, 7.0, 2.0); b.box(1.1, 1.9, 0.1, m.door, 15, 0, 9.74); b.box(0.9, 0.5, 0.9, m.glow, 17.8, Y, 8.0);
    for (const x of [12.6, 14.4]) { b.cyl(0.04, 0.04, 1.6, m.darkwood, x, Y, 15.2, 6); b.cyl(0.3, 0.32, 0.7, m.hay, x, 0.95, 15.2, 8); b.sphere(0.22, m.hay, x, 1.8, 15.2); }
    for (let k = 0; k < 3; k++) { b.box(1.0, 1.0, 0.5, m.hay, 16 + k * 1.6, Y, 17.2); b.box(0.9, 0.9, 0.12, m.gold, 16 + k * 1.6, 0.4, 16.9); }
    b.cyl(0.9, 1.0, 1.0, m.stone, 9.0, Y, 11.0, 12); b.box(0.12, 1.7, 0.12, m.darkwood, 8.2, 0.9, 11.0); b.box(0.12, 1.7, 0.12, m.darkwood, 9.8, 0.9, 11.0); b.box(2.0, 0.12, 1.2, m.darkwood, 9.0, 2.5, 11.0); b.gable(2.0, 1.4, 0.5, m.tile, 9.0, 2.6, 11.0, 0.15);
    for (const x of [-7, 7]) { b.box(2.4, 0.9, 1.2, m.darkwood, x, Y, 15.2); for (const sx of [-1, 1]) b.box(0.1, 2.2, 0.1, m.darkwood, x + sx * 1.1, Y, 15.8); b.box(2.6, 0.12, 1.8, awn[x > 0 ? 0 : 1], x, 2.4, 15.3); b.box(0.5, 0.3, 0.4, sack, x - 0.5, 1.1, 15.2); }
    // a few barrels and a crate by the gate
    for (const x of [-5.6, -4.8]) b.cyl(0.35, 0.35, 0.8, m.darkwood, x, Y, Z - 2.2, 8);
    b.box(0.8, 0.7, 0.8, m.darkwood, 5.2, Y, Z - 2.0);
  }
  if (t < 3) b.furnish(() => {
    const height = t === 2 ? 0.40 : 0.0;
    for (const x of [-2.4, 2.4]) {
      b.table(x, -0.7, 2.55, 0.72, height + 0.85);
      b.table(x, 0.05, 2.55, 0.28, height + 0.45);
      for (const dx of [-0.91, -0.30, 0.31, 0.92]) {
        b.cyl(0.105, 0.085, 0.16, m.clay, x + dx, height + 0.96, -0.71, 8);
      }
    }
    b.box(2.0, 0.04, 0.84, m.canvas[0], 0, height + 0.037, 0.51);
    b.box(0.72, 1.45, 0.045, m.canvas[2], 0, height + 0.91, -2.40);
    b.box(1.05, 0.08, 0.10, m.darkwood, 0, height + 2.34, -2.40);
  });
};


// Hunter's lodge: log cabin with trophies; grows into a hunting manor.
function nativeLodge(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = [4.2, 4.6, 5.0, 5.6][tier], depth = [3.4, 3.6, 3.8, 4.2][tier];
  const front = [1.9, 2.0, 2.1, 2.3][tier], face = depth * .50 - .022;
  const floor = .276, height = 2.58 + .281 * tier, doorH = 1.65 + .108 * tier;
  const wall = tier >= 2 ? m.plaster : m.darkwood, windowX = width * .302;
  const sill = .98 + .09 * tier, windowH = .69 + .06 * tier;
  b.pavedDisc(2.70 + .15 * tier, .057, art.gravel, .11, -.052, .38, 40, .12);
  b.box(width + .245, .376, depth + .234, m.darkstone, 0, -.085, 0);
  b.box(width, .074, depth, m.wood, 0, floor - .039, 0);
  b.rearWall(width, height, .198, wall, 0, floor, -face);
  b.piercedWall(width, height, .199, wall, 0, floor, face,
    [[0, 0, 1.06, doorH], [-windowX, sill, .66, windowH], [windowX, sill, .66, windowH]]);
  for (const sign of [-1, 1]) {
    const side = sign * width * .50;
    b.box(.193, height, depth * .55, wall, side, floor, -depth * .225);
    b.box(.193, height, depth * .267, wall, side, floor, depth * .3665);
    const bayZ = depth * .1415;
    b.box(.193, sill, depth * .183, wall, side, floor, bayZ);
    b.box(.193, height - sill - windowH, depth * .183, wall, side, floor + sill + windowH, bayZ);
    b.window(side - sign * .042, floor + sill + windowH * .50, bayZ,
      sign * Math.PI / 2, depth * .168, windowH * .96);
  }
  if (tier < 2) {
    const course = height / 10;
    for (let i = 0; i < 10; i++) {
      const y = course * (i + .50), logY = floor + y;
      const offset = (i % 2 - .50) * .044, radius = course * .491;
      b.cutLog(width + .26 + offset, radius, 0, logY, -face, Math.PI / 2, 198 + i);
      const edges: WallOpening[] = [[0, 0, 1.10, doorH], [-windowX, sill, .71, windowH], [windowX, sill, .71, windowH]];
      let prev = -width * .50 - .13;
      for (const [x, bottom, span, top] of edges.sort((a, b) => a[0] - b[0])) {
        if (y < bottom - radius * .44 || y > bottom + top + radius * .15) continue;
        const stop = x - span * .50;
        if (stop > prev + .069) b.cutLog(stop - prev, radius, (stop + prev) * .50, logY, face, Math.PI / 2, 277 + i);
        prev = x + span * .50;
      }
      const end = width * .50 + .13;
      if (end > prev + .069) b.cutLog(end - prev, radius, (end + prev) * .50, logY, face, Math.PI / 2, 321 + i);
      for (const side of [-1, 1]) {
        const x = side * width * .50, gap = depth * .097, bay = depth * .1415;
        const half = depth * .50 + .144 + offset;
        if (y >= sill - radius * .44 && y <= sill + windowH + radius * .15) {
          b.cutLog(half + bay - gap, radius, x, logY, (bay - gap - half) * .50, 0, 403 + i);
          b.cutLog(half - bay - gap, radius, x, logY, (half + bay + gap) * .50, 0, 430 + i);
        } else b.cutLog(2 * half, radius, x, logY, 0, 0, 450 + i);
      }
    }
  } else {
    for (const side of [-1, 1]) {
      for (const factor of [.104, .210, .395, .485]) {
        b.box(.147, height + .115, .159, m.darkwood, side * width * factor, floor - .034, face + .074);
      }
      b.brace(side * width * .265, floor + .12, side * width * .414, floor + .84, face + .107, .11, m.wood);
      b.brace(side * width * .201, floor + height - .124, side * width * .351,
        floor + sill + windowH + .11, face + .107, .123, m.darkwood);
      for (const z of [-face, -.21, face]) {
        b.box(.165, height + .073, .154, m.darkwood, side * width * .50, floor -.026, z);
      }
    }
    b.box(width + .185, .129, depth + .201, m.darkwood, 0, floor + height - .162, 0);
  }
  for (const sign of [-1, 1]) {
    b.window(sign * windowX, floor + sill + windowH * .50, face + .019, 0, .619, windowH * .96);
    if (tier >= 1) b.shutters(sign * windowX, floor + sill + windowH * .50, face + .113, m.shutter, 0, .446);
  }
  b.box(1.05, doorH, .139, m.door, 0, floor, front - .073);
  b.box(1.32, .114, .482, m.stone, 0, -.003, front + .149);
  b.box(1.22, .112, .401, m.stone, 0, .107, front + .020);
  b.pitchedCover(width + .17, depth + .058, 1.78 + tier * .267, 0, floor + height, 0, .48,
    tier === 0 ? 'thatch' : tier < 3 ? 'tile' : 'shingle', wall);
  const crestY = floor + doorH + .327;
  b.box(.567, .454, .074, m.darkwood, 0, crestY - .243, front + .033);
  b.sphere(.102, m.stoneMat, 0, crestY, front + .106).scale.set(.72, 1.19, .45);
  for (const sign of [-1, 1]) {
    b.brace(sign * .023, crestY + .013, sign * .229, crestY + .196, front + .112, .031, m.stoneMat);
    b.brace(sign * .228, crestY + .196, sign * .294, crestY + .421, front + .112, .025, m.stoneMat);
    b.brace(sign * .189, crestY + .174, sign * .115, crestY + .334, front + .113, .024, m.stoneMat);
    b.brace(sign * .266, crestY + .316, sign * .401, crestY + .428, front + .113, .021, m.stoneMat);
  }
  b.chimney(-width * .29, floor + height + .71, -.40, 1.51, m.stone);
  const rackX = width * .50 + .64, rackZ = .80;
  for (const dz of [-.50, .50]) {
    b.rubble(rackX, -.046, rackZ + dz, .286, .183, .28, 517 + dz);
    b.box(.104, 1.64, .102, m.darkwood, rackX, .108, rackZ + dz);
  }
  b.logH(1.32, .063, m.wood, rackX, 1.689, rackZ, 'z');
  for (const dz of [-.251, .252]) {
    b.box(.031, .68, .339, m.bark, rackX - .016, .916, rackZ + dz).rotation.x = dz * .32;
    b.box(.039, .333, .430, m.bark, rackX - .020, 1.132, rackZ + dz).rotation.x = dz * .32;
    for (const d of [-.116, .116]) b.cyl(.011, .011, .144, m.straw, rackX - .015, 1.552, rackZ + dz + d, 7);
  }
  if (tier >= 2) {
    b.table(-width * .55, 1.262, .83, .55, .587);
    b.cutLog(.69, .082, -width * .55, .694, 1.250, Math.PI / 2, 313);
    b.underplant(-width * .51, .01, 1.86, .27, .33, 733, 0xb19d79, false);
  }
  if (tier === 3) {
    const x = width * .50 + .035, z = -depth * .50 + .288;
    b.cyl(.749, .861, 4.57, m.stone, x, -.01, z, 22);
    b.cyl(.882, .862, .169, m.darkstone, x, 4.54, z, 22);
    b.cone(.913, 1.53, m.copper, x, 4.708, z, 22);
    b.window(x, 3.59, z + .719, 0, .282, .516);
    b.flag(-width * .16, floor + height + 2.54, -.022, 1.54, .91);
  }
  b.furnish(() => {
    b.table(-.91, -.39, 1.46, .71, .833);
    for (const z of [-.94, .164]) b.table(-.91, z, 1.39, .266, .414);
    for (const x of [-1.25, -.94, -.62]) b.cyl(.086, .071, .142, m.clay, x, .906, -.406, 11);
  });
}

const lodge: Model = b => {
  if (b.nativeParts) { nativeLodge(b); return; }
  const t = b.t, m = M(), w = [4.2, 4.6, 5.0, 5.6][t], d = [3.4, 3.6, 3.8, 4.2][t];
  b.box(w + 0.3, 0.5, d + 0.3, t >= 2 ? m.stone : m.earth, 0, -0.1, 0);
  const courses = 5 + t;
  for (let i = 0; i < courses; i++) {
    const y = 0.4 + i * 0.4;
    b.logH(w + 0.5, 0.21, m.log, 0, y + 0.2, -d / 2, 'x');
    if (b.nativeParts && y < 1.89) {
      const side = (w + 0.5 - 0.85) / 2;
      for (const sign of [-1, 1]) b.logH(side, 0.21, m.log, sign * (side + 0.85) / 2, y + 0.2, d / 2, 'x');
    } else b.logH(w + 0.5, 0.21, m.log, 0, y + 0.2, d / 2, 'x');
    for (const x of [-w / 2, w / 2]) b.logH(d + 0.5, 0.21, m.log, x, y + 0.4, 0, 'z');
  }
  const wh = 0.4 + courses * 0.4 + 0.3;
  b.room(w - 0.2, wh - 0.4, d - 0.2, m.darkwood, 0, 0.4, 0, 0.85, 1.5);
  b.gable(w, d, 1.8 + t * 0.3, t >= 1 ? m.tile : m.thatch, 0, wh, 0, 0.55);
  b.box(0.85, 1.5, 0.12, m.door, 0, 0.4, d / 2 + 0.2); b.window(w * 0.3, 1.5, d / 2 + 0.2);
  // antlers over the door
  b.box(0.04, 0.6, 0.04, m.stoneMat, -0.15, wh + 0.3, d / 2 + 0.25).rotation.z = 0.5; b.box(0.04, 0.6, 0.04, m.stoneMat, 0.15, wh + 0.3, d / 2 + 0.25).rotation.z = -0.5;
  // drying rack with pelts and a hanging carcass
  b.box(0.1, 1.9, 0.1, m.darkwood, w / 2 + 1.0, 0, 0.5); b.box(0.1, 1.9, 0.1, m.darkwood, w / 2 + 1.0, 0, 1.9); b.box(0.1, 0.1, 1.5, m.darkwood, w / 2 + 1.0, 1.8, 1.2);
  b.box(0.05, 0.9, 0.5, new THREE.MeshStandardMaterial({ color: 0x8a6a4a }), w / 2 + 1.0, 0.8, 0.8); b.box(0.05, 0.7, 0.5, new THREE.MeshStandardMaterial({ color: 0xb09070 }), w / 2 + 1.0, 1.0, 1.6);
  b.cyl(0.5, 0.55, 0.3, m.log, -w / 2 - 1, 0, 1.3, 8); b.box(0.1, 0.5, 0.1, m.darkwood, -w / 2 - 1, 0.3, 1.3);
  b.chimney(-w * 0.3, wh + 0.8, -d * 0.1, 1.3, m.stone);
  if (t >= 2) { b.box(1.6, 0.9, 0.12, m.darkwood, 0, wh + 0.05, d / 2 + 0.22); b.sphere(0.28, new THREE.MeshStandardMaterial({ color: 0x8a6a4a }), 0, 2.4, d / 2 + 0.4); }
  if (t === 3) { b.cyl(0.8, 0.9, 5.4, m.stone, w / 2 + 0.3, 0, -d / 2 + 0.2, 12); b.cone(1.1, 1.8, m.copper, w / 2 + 0.3, 5.4, -d / 2 + 0.2, 12); b.flag(-w * 0.2, wh + 1.4, 0, 1.8); }
  b.furnish(() => {
    b.table(-0.88, -0.32, 1.40, 0.65, 1.23);
    for (const z of [-0.94, 0.26]) b.table(-0.88, z, 1.36, 0.27, 0.83);
    for (const x of [-1.31, -0.92, -0.51]) b.cyl(0.09, 0.07, 0.14, m.clay, x, 1.34, -0.36, 8);
    for (const x of [0.53, 1.20]) {
      b.cyl(0.26, 0.24, 0.70, m.wood, x, 0.42, -1.06, 10);
      for (const y of [0.55, 0.95]) b.cyl(0.265, 0.265, 0.045, m.iron, x, y, -1.06, 10);
    }
  });
};

// Barracks: a timber drill yard that grows into a stone fortress.
function nativeBarracks(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 8.2, front = 4.55, back = -3.60;
  const base = .153, hallZ = -2.57, hallFace = -.932, hallBack = -4.18, high = 2.67 + .69 * tier;
  const wall = tier >= 2 ? m.stone : tier === 1 ? m.plaster : m.wood;
  b.box(width, .05, front - back, art.soil, 0, -.048, (front + back) / 2);
  b.box(2.94, .037, 5.34, art.gravel, 0, -.019, 1.816);
  b.box(6.26, .242, 3.32, m.darkstone, 0, -.084, hallZ);
  b.box(6.13, .066, 3.25, m.cobble, 0, base - .04, hallZ);
  b.rearWall(6.26, high, .237, wall, 0, base, hallBack);
  b.piercedWall(6.25, high, .239, wall, 0, base, hallFace,
    [[0, 0, 1.255, 1.929], [-1.912, .855, .603, .814], [1.912, .855, .603, .814]]);
  for (const sign of [-1, 1]) {
    const side = sign * 3.05;
    b.box(.237, high, 3.23, wall, side, base, hallZ);
    b.window(sign * 1.912, base + 1.262, hallFace + .043, 0, .555, .77);
    b.box(.192, high + .044, .200, tier >= 2 ? art.limestone : m.darkwood, side, base, hallFace + .064);
    b.box(.166, 2.076, .188, tier >= 2 ? art.limestone : m.darkwood, sign * .666, base, hallFace + .067);
  }
  b.box(1.237, 1.929, .143, m.door, 0, base, hallFace + .031);
  b.box(1.598, .158, .239, tier >= 2 ? art.limestone : m.darkwood, 0, 2.083, hallFace + .061);
  b.box(1.492, .121, .358, m.stone, 0, -.013, hallFace + .223);
  b.pitchedCover(6.29, 3.32, 1.62 + .27 * tier, 0, base + high, hallZ, .381,
    tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle', wall);

  const fenceH = 1.38 + tier * .38;
  for (const side of [-1, 1]) {
    const x = side * width * .50, span = front - back;
    if (tier < 2) {
      for (let i = 0; i < 24; i++) {
        const z = back + i * span / 23;
        const h = fenceH + .103 * Math.sin(i * 5.71);
        b.box(.133, h, span / 23 - .012, i % 4 ? m.wood : m.darkwood, x, .01, z);
      }
      for (const y of [.365, fenceH - .249]) b.box(.147, .112, span + .04, m.darkwood, x, y, (front + back) / 2);
    } else {
      b.box(.379, fenceH, span, m.stone, x, -.025, (front + back) / 2);
      for (let i = 0; i < 11; i++) {
        const z = back + (i + .5) * span / 11;
        b.box(.484, .133, span / 11 - .013, m.darkstone, x, fenceH - .068, z);
        if (tier >= 3 && i % 2 === 0) b.box(.493, .375, .432, m.stone, x, fenceH + .044, z);
      }
    }
    b.box(1.55, fenceH, .173, tier >= 2 ? m.stone : m.wood, side * 3.34, -.021, front);
    b.rubble(side * 1.507, -.034, front, .436, .210, .422, 680 + side);
    b.box(.274, fenceH + .263, .276, tier >= 2 ? m.darkstone : m.darkwood, side * 1.507, .133, front);
    b.pyramid(.345, .345, .127, tier >= 2 ? art.limestone : m.wood, side * 1.507, fenceH + .386, front);
  }
  for (const x of [-3.61, -2.31]) b.box(.121, 1.407, .121, m.darkwood, x, -.014, 1.249);
  b.box(1.48, .091, .124, m.darkwood, -2.96, 1.19, 1.247);
  for (let i = 0; i < 6; i++) {
    b.cyl(.034, .032, 1.47 + .058 * (i % 3), m.wood, -3.47 + .199 * i, .044, 1.301, 8).rotation.x = .096;
    b.cone(.041, .174, m.iron, -3.47 + .199 * i, 1.514 + .058 * (i % 3), 1.37, 7);
  }
  for (const x of [2.41, 3.22]) {
    b.box(.094, 1.59, .094, m.wood, x, .012, 2.105);
    const target = b.cyl(.331, .321, .122, m.hay, x, 0, 2.099, 23);
    target.rotation.x = Math.PI / 2;
    target.position.y = 1.205;
    const bull = b.cyl(.109, .109, .017, m.shutterRed, x, 0, 2.163, 16);
    bull.rotation.x = Math.PI / 2;
    bull.position.y = 1.205;
    b.brace(x - .241, .103, x, .596, 2.093, .074, m.darkwood);
  }
  if (tier >= 2) for (const sign of [-1, 1]) {
    const x = sign * 4.05, z = -3.50;
    b.cyl(.94, 1.082, 4.57, m.stone, x, -.052, z, 23);
    b.cyl(1.095, 1.032, .207, m.darkstone, x, 4.412, z, 22);
    b.cone(1.21, 1.869 + .249 * (tier - 2), m.slate, x, 4.589, z, 21);
    b.window(x, 3.21, z + .911, 0, .273, .593);
  }
  if (tier === 3) {
    const towerZ = -2.626, top = high + 3.29;
    b.box(2.19, 2.26, 2.20, m.stone, 0, top - 2.26, towerZ);
    b.window(0, top - .782, towerZ + 1.104, 0, .341, .682);
    b.box(2.43, .143, 2.44, art.limestone, 0, top - .076, towerZ);
    const parapet = new THREE.Group(), world = b.g;
    parapet.position.z = towerZ;
    world.add(parapet);
    b.g = parapet;
    b.battlements(2.39, 2.39, top + .059, m.stone, .372, 4);
    b.g = world;
    b.flag(0, top + .19, towerZ, 1.48, .98);
  }
  b.flag(-3.77, .063, 4.48, 3.44 + .34 * tier, 1.14);
  if (tier >= 1) b.chimney(2.21, high + 1.26, hallZ -.49, 1.23, m.stone);
  b.tileSurface(m.stone, 1.51, 1.70);
}

const barracks: Model = b => {
  if (b.nativeParts) { nativeBarracks(b); return; }
  const t = b.t, m = M(), W = 8.2;
  const wall = t >= 2 ? m.stone : t >= 1 ? m.timber : m.wood;
  // drill yard with weapon racks and straw dummies
  b.box(W, 0.06, W, m.earth, 0, 0.02, 0.5);
  for (const [x, z, w, d] of [[0, -W / 2 + 0.5, W, 0.3], [-W / 2, 0.5, 0.3, W], [W / 2, 0.5, 0.3, W]] as const) b.box(w, 1.5 + t * 0.9, d, t >= 1 ? wall : m.wood, x, 0, z);
  for (const x of [-3.4, 3.4]) b.box(1.6, 1.3 + t * 0.9, 0.3, wall, x, 0, W / 2 + 0.5 - 0.2);
  b.box(0.3, 2.2 + t * 0.9, 0.3, m.darkwood, -1.5, 0, W / 2 + 0.3); b.box(0.3, 2.2 + t * 0.9, 0.3, m.darkwood, 1.5, 0, W / 2 + 0.3);
  // main hall at the back
  const hh = 2.6 + t * 0.7; b.box(6.2, hh, 3.2, wall, 0, 0.1, -2.6); b.gable(6.2, 3.2, 1.7 + t * 0.3, t >= 1 ? (t >= 2 ? m.slate : m.tile) : m.thatch, 0, hh + 0.1, -2.6, 0.5);
  b.box(1.1, 1.8, 0.14, m.door, 0, 0.1, -0.95); b.window(-2.0, 1.7, -0.95); b.window(2.0, 1.7, -0.95);
  for (let i = 0; i < 3; i++) { b.box(0.08, 1.4, 0.08, m.darkwood, -3.2 + i * 0.5, 0, 1.5); }
  b.box(1.6, 0.08, 0.08, m.darkwood, -2.7, 1.2, 1.5); for (let i = 0; i < 4; i++) b.cyl(0.03, 0.03, 1.8, m.wood, -3.3 + i * 0.35, 0.1, 1.2, 5);
  for (const x of [2.6, 3.4]) { b.cyl(0.04, 0.04, 1.4, m.darkwood, x, 0, 1.7, 6); b.cyl(0.26, 0.28, 0.6, m.hay, x, 0.8, 1.7, 8); b.sphere(0.2, m.hay, x, 1.6, 1.7); }
  b.flag(-W / 2 + 0.4, 0, W / 2 + 0.2, 4 + t * 0.5);
  if (t >= 1) b.chimney(2.2, hh + 1.2, -2.6, 1.4);
  if (t >= 2) { for (const x of [-W / 2, W / 2]) { b.cyl(1.1, 1.25, 4.4, m.stone, x, 0, -W / 2 + 0.5, 12); b.cone(1.35, 1.8, m.slate, x, 4.4, -W / 2 + 0.5, 12); } b.battlements(W, 0.8, 1.5 + t * 0.9, m.stone, 0.4, 7); }
  if (t === 3) { b.box(2.6, 7, 2.6, m.stone, 0, 0, -3.2); b.battlements(2.8, 2.8, 7, m.stone, 0.5, 4); b.flag(0, 7.5, -3.2, 2.8); }
};

// Builders' yard: an open carpentry shed with timber stacks and scaffolding; grows into a masons' lodge and guild hall.
function nativeBuilders(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 6.05 + .60 * tier, high = 2.45 + .47 * tier;
  const rear = -3.4, front = -.994, centre = (rear + front) * .5;
  const wall = tier >= 2 ? m.stone : m.wood;
  b.pavedDisc(3.96, .07, art.gravel, .027, -.067, .28, 48, .16).scale.x = 1.08;
  b.box(width + .215, .194, 2.64, m.darkstone, 0, -.065, centre);
  b.box(width, .062, 2.48, tier >= 2 ? m.cobble : m.wood, 0, .118, centre);
  const posts = [-.5, -.177, .177, .5].map(offset => width * offset);
  for (const x of posts) for (const z of [rear, front]) {
    b.rubble(x, .023, z, .44, .232, .47, 731 + x + z);
    b.box(.227, high - .184, .233, m.darkwood, x, .229, z);
    for (const sign of [-1, 1]) {
      if (x + .41 * sign < -width / 2 || x + .41 * sign > width / 2) continue;
      b.brace(x, high - .54, x + .425 * sign, high - .045, z, .116, m.wood);
    }
  }
  const finish = tier === 0 ? 'thatch' : tier < 3 ? 'tile' : 'shingle';
  b.box(width + .156, .224, .198, m.darkwood, 0, high - .124, front);
  b.box(width + .156, .224, .198, m.darkwood, 0, high - .124, rear);
  b.pitchedCover(width + .092, 2.64, 1.26 + .21 * tier, 0, high + .078, centre, .36, finish);
  if (tier >= 1) {
    const openingWidth = .55;
    b.piercedWall(width, high - .143, .143, wall, 0, .194, rear,
      [[-width * .322, 1.11, openingWidth, .54], [width * .324, 1.11, openingWidth, .54]]);
    for (const x of [-width * .322, width * .324]) b.window(x, 1.572, rear + .039, Math.PI, .54, .53);
    b.chimney(-width * .347, high + .435, rear + .29, 1.38, m.stone);
  }
  for (const [i, x] of [-width * .34, 0, width * .34].entries()) {
    b.table(x, -2.44, width * .265, .77, .814);
    for (const z of [-2.64, -2.26]) b.box(width * .244, .067, .164, m.wood,
      x + .021 * i, .889, z, .071 * Math.sin(i * 5.37));
    b.box(.301, .058, .078, m.iron, x - .24, .966, -2.43, .535);
    b.box(.063, .154, .071, m.darkwood, x + .57, .874, -2.15);
  }
  if (tier >= 2) {
    for (let i = 0; i < 10; i++) {
      const x = width * .37 - .35 + (i % 3) * .319, z = -.51 + .309 * Math.floor(i / 3);
      b.rubble(x, .012 + .178 * (i % 2), z, .346, .166, .293, 839 + i);
    }
  }
  // Four standing posts, a plank stage and a ladder form a separate working scaffold.
  const scaffoldX = .11, scaffoldZ = 1.34, deckY = 2.15 + tier * .18;
  for (const dx of [-.99, .99]) for (const dz of [-.46, .46]) {
    b.rubble(scaffoldX + dx, -.037, scaffoldZ + dz, .323, .184, .311, 528 + dx + dz);
    b.box(.125, deckY + .61, .137, m.darkwood, scaffoldX + dx, .102, scaffoldZ + dz);
    for (const y of [.37, deckY, deckY + .491]) {
      b.box(.164, .057, .164, m.straw, scaffoldX + dx, y, scaffoldZ + dz);
    }
  }
  for (const dz of [-.467, .467]) {
    b.box(2.184, .145, .133, m.darkwood, scaffoldX, deckY - .15, scaffoldZ + dz);
    b.box(2.182, .096, .091, m.darkwood, scaffoldX, deckY + .481, scaffoldZ + dz);
  }
  b.brace(scaffoldX - .973, .274, scaffoldX + .975, deckY - .069, scaffoldZ - .470, .104, m.wood);
  for (let i = 0; i < 10; i++) b.box(.183, .074, 1.05, m.wood,
    scaffoldX - .952 + i * .193, deckY + .001, scaffoldZ, .017 * Math.sin(i * 7.15));
  const ladderX = scaffoldX + 1.32, ladderZ = scaffoldZ + .491;
  for (const dz of [-.225, .225]) {
    b.box(.063, deckY + .691, .067, m.wood, ladderX, .03, ladderZ + dz).rotation.z = .179;
  }
  for (let y = .327; y < deckY + .511; y += .299) b.box(.068, .059, .473, m.darkwood,
    ladderX - .179 * (y - (deckY + .69) / 2), y, ladderZ);

  for (let layer = 0; layer < 5 + tier; layer++) b.box(2.03 + .13 * Math.sin(layer * 8.16), .093,
    .54 - .043 * (layer % 3), layer % 4 ? m.wood : m.bark, -2.62 + .067 * Math.cos(layer * 5),
    .076 + .112 * layer, 2.39, .041 * Math.sin(layer));
  for (const z of [2.089, 2.693]) b.box(2.24, .082, .113, m.darkwood, -2.62, .006, z);
  for (let i = 0; i < 5; i++) b.cutLog(1.71 + .16 * (i % 3), .161 + .015 * (i % 2), 2.79,
    .175 + .246 * Math.floor(i / 3), 2.40 + .331 * (i % 3) + .158 * Math.floor(i / 3),
    Math.PI / 2 + .082 * Math.sin(i * 7), 682 + i);
  if (tier >= 2) {
    const x = -width * .53, z = .10, wind = high + .85;
    b.rubble(x, -.028, z, .61, .236, .607, 679);
    b.box(.217, wind - .098, .243, m.darkwood, x, .17, z);
    b.box(2.03, .202, .218, m.wood, x + .79, wind, z);
    b.brace(x, wind - .925, x + 1.01, wind - .036, z + .064, .129, m.wood);
    b.logH(.252, .153, m.darkwood, x + 1.712, wind + .062, z, 'z');
    b.cyl(.014, .014, 1.42, m.straw, x + 1.714, wind - 1.352, z - .057, 8);
    b.rubble(x + 1.718, wind - 1.617, z - .042, .42, .321, .44, 413);
    for (const dx of [-.094, .094]) b.box(.049, .247, .495, m.darkwood, x + 1.718 + dx, wind - 1.811, z - .042);
  }
  if (tier >= 3) b.flag(width * .413, high + 1.87, centre - .034, 1.76, 1.07);
  b.tileSurface(m.stone, 1.40, 1.54);
}

const builders: Model = b => {
  if (b.nativeParts) { nativeBuilders(b); return; }
  const t = b.t, m = M(), wall = t >= 2 ? m.stone : m.wood;
  b.box(9, 0.06, 8, m.earth, 0, 0.02, 0);
  // open workshop shed on posts at the back
  const sw = 6 + t * 0.6, sh = 2.4 + t * 0.5;
  for (const x of [-sw / 2, sw / 2]) for (const z of [-3.4, -1]) b.box(0.28, sh, 0.28, m.darkwood, x, 0, z);
  if (t >= 1) b.box(sw, sh - 0.2, 0.25, wall, 0, 0, -3.4);
  b.gable(sw + 0.6, 2.9, 1.3 + t * 0.3, t >= 1 ? m.tile : m.thatch, 0, sh, -2.2, 0.5);
  b.box(sw - 0.6, 0.12, 1.2, m.darkwood, 0, 0.85, -2.6);          // workbench
  b.box(0.1, 0.5, 0.1, m.darkwood, -1, 0.9, -2.6); b.box(0.9, 0.06, 0.3, m.wood, 1.3, 0.97, -2.6);
  // plank stacks and logs
  for (let i = 0; i < 4 + t; i++) b.box(2.2, 0.14, 0.7, m.wood, -3.0, 0.1 + i * 0.16, 2.2);
  for (let i = 0; i < 3; i++) b.logH(2.4, 0.26, m.log, 3.0, 0.3 + (i === 2 ? 0.45 : 0), 2.0 + (i % 2) * 0.55, 'x');
  if (t >= 1) for (let i = 0; i < 5; i++) b.box(0.7, 0.3, 0.4, m.stoneMat, 3.2 + (i % 2) * 0.5, 0.15 + Math.floor(i / 2) * 0.3, -0.2 + (i % 2) * 0.4);
  // scaffold with a ladder
  b.box(0.12, 3.2, 0.12, m.darkwood, -1, 0, 1.2); b.box(0.12, 3.2, 0.12, m.darkwood, 1, 0, 1.2); b.box(2.2, 0.1, 0.14, m.darkwood, 0, 1.4, 1.2); b.box(2.2, 0.1, 0.14, m.darkwood, 0, 2.6, 1.2);
  b.box(0.1, 3.0, 0.5, m.wood, 1.35, 0, 1.4).rotation.z = 0.12;
  if (t >= 2) { b.cyl(0.18, 0.2, 5.2, m.darkwood, -3.6, 0, -0.4, 6); b.box(3.4, 0.2, 0.2, m.darkwood, -2.1, 5.0, -0.4); b.box(0.04, 1.8, 0.04, m.wood, -0.9, 3.2, -0.4); b.box(0.5, 0.5, 0.5, m.stoneMat, -0.9, 2.7, -0.4); }
  if (t === 3) { b.box(2.2, 3.2, 2.2, m.stone, 4.2, 0, -2.8); b.battlements(2.4, 2.4, 3.2, m.stone, 0.4, 4); b.flag(4.2, 3.6, -2.8, 2.2); }
  if (t >= 1) b.chimney(-sw * 0.3, sh + 1.2, -2.6, 1.2);
};

// Spiked logs: a short row of sharpened logs (the placed fence is drawn by the Walls renderer; this is the preview).
const fence: Model = b => {
  const m = M();
  if (b.nativeParts) {
    for (let i = 0; i < 6; i++) {
      const x = -1.60 + .64 * i, radius = .209 + .023 * Math.sin(i * 5.19);
      const height = 1.94 + .24 * (1 + Math.cos(i * 3.71));
      const stake = b.cyl(radius * .967, radius * 1.06, height, m.bark, x, -.25, -.04, 12);
      stake.rotation.z = .024 * Math.sin(i * 6.93);
      b.cone(radius * 1.054, .51 + .078 * Math.sin(i * 6.14), m.wood, x, height - .25, -.04, 12).rotation.z = stake.rotation.z;
    }
    for (const y of [.61, 1.29]) b.box(3.57, .111, .126, m.darkwood, 0, y, -.219);
    return;
  }
  for (let i = 0; i < 6; i++) { const x = -1.6 + i * 0.64, h = 2.0 + ((i * 37) % 7) * 0.1; b.cyl(0.23, 0.25, h, m.log, x, -0.3, 0, 7); b.cone(0.23, 0.6, m.log, x, h - 0.3, 0, 7); }
};
// Gate: two pillars and a lintel (preview; the placed gate is drawn by the Walls renderer in line with the wall).
const gate: Model = b => {
  const t = b.t, m = M(), wm = [m.wood, m.timber, m.stone, m.stone][t];
  if (b.nativeParts) {
    const art = landmarkMats(), height = [5.4, 5.4, 5.8, 6.65][t], gap = 3.6;
    const post = [.72, .78, 1.22, 1.42][t], head = height - 1.08;
    const material = t === 0 ? m.wood : m.stone;
    for (const sign of [-1, 1]) {
      b.box(post * 2, height + .6, post * 2, material, sign * gap, -.60, 0);
      b.box(post * 2 + .191, .218, post * 2 + .20, t === 0 ? m.darkwood : art.limestone, sign * gap, height -.062, 0);
      b.box(post * 2 + .10, .208, post * 2 + .12, m.darkstone, sign * gap, .018, 0);
      if (t <= 1) b.brace(sign * (gap -.25), head - .723, sign * (gap -.935), head + .077, post + .088, .139, m.darkwood);
    }
    b.box(gap * 2, 1.00, post * 2 + .14, material, 0, head, 0);
    if (t >= 1) {
      const radius = gap - post, rise = radius * .53, spring = head - rise + .025;
      for (let i = 0; i < 15; i++) {
        const stone = b.voussoir(0, spring, 0, radius, radius + .225, i * Math.PI / 15 + .009,
          (i + 1) * Math.PI / 15 - .009, post * 2 + .207, art.limestone, false, .88 + (i % 5) * .026);
        stone.scale.y = .53;
      }
    }
    for (let i = -3; i <= 3; i++) b.box(.103, 1.00, .103, m.iron, i * .38, head - 1.0, 0);
    b.box(2.58, .109, .192, m.iron, 0, head - .225, .034);
    b.tileSurface(m.stone, 1.43, 1.65);
    return;
  }
  for (const s of [-1, 1]) b.box(1.5, 4.2, 1.5, wm, s * 2.3, -0.4, 0);
  b.box(5.9, 1.0, 1.7, wm, 0, 3.2, 0);
  for (let k = -3; k <= 3; k++) b.box(0.08, 1.0, 0.08, m.iron, k * 0.38, 2.2, 0);
};
// Drawbridge: a plank deck hinged at the inner end, with a winch frame; it is drawn up (swung to the vertical) while raiders attack.
const drawbridge: Model = b => {
  const m = M();
  if (b.nativeParts) {
    const art = landmarkMats(), frameZ = -6.60;
    for (const sign of [-1, 1]) {
      const x = sign * 1.77;
      b.box(.68, .21, .76, m.darkstone, x, -.07, frameZ);
      b.box(.58, .22, .61, art.limestone, x, .14, frameZ);
      b.box(.39, 3.25, .42, m.darkwood, x, .36, frameZ);
      b.box(.446, .118, .476, m.iron, x, .44, frameZ);
      b.box(.39, .223, 1.22, m.wood, x, 3.35, frameZ + .42);
      b.brace(sign * 1.23, 3.46, x, 2.64, frameZ + .14, .146, m.wood);
      for (const y of [.44, 2.94, 3.39]) b.cyl(.039, .039, .04, m.iron, x, y, frameZ + .24, 8).rotation.x = Math.PI / 2;
    }
    b.box(4.0, .34, .41, m.darkwood, 0, 3.43, frameZ);
    const axle = (r: number, width: number, mat: THREE.Material, x: number) => {
      const drum = b.cyl(r, r, width, mat, x, 1.55 - width / 2, frameZ, 16);
      drum.rotation.z = Math.PI / 2;
    };
    axle(.112, .83, m.iron, 1.96);
    axle(.199, .34, m.wood, 2.03);
    for (let i = 0; i < 7; i++) axle(.219, .034, m.straw, 1.914 + i * .039);
    for (const x of [1.84, 2.22]) axle(.249, .075, m.darkwood, x);
    b.box(.069, .39, .077, m.iron, 2.375, 1.17, frameZ);
    b.box(.17, .086, .091, m.darkwood, 2.44, 1.158, frameZ);

    const frame = b.g, deck = new THREE.Group();
    deck.position.set(0, -.10, -6.40);
    deck.userData.deck = true;
    b.g = deck;
    for (let i = 0; i < 29; i++) {
      const z = .30 + i * .44, width = 3.00 + .033 * Math.sin(i * 5.79);
      b.box(width, .22, .421, i % 7 === 2 ? m.darkwood : m.wood, 0, -.11, z);
      for (const sign of [-1, 1]) {
        b.cyl(.025, .025, .017, m.iron, sign * 1.11, .108, z, 7);
      }
    }
    for (const sign of [-1, 1]) {
      b.box(.208, .272, 12.63, m.darkwood, sign * 1.10, -.37, 6.42);
      b.box(.138, .151, 12.66, m.darkwood, sign * 1.56, .125, 6.42);
      b.box(.143, .102, 12.33, m.wood, sign * 1.56, .596, 6.42);
      for (let i = 0; i <= 6; i++) {
        const z = .30 + i * 2.04;
        b.box(.143, .575, .148, m.darkwood, sign * 1.56, .089, z);
        b.box(.174, .058, .172, m.wood, sign * 1.56, .669, z);
      }
    }
    b.g = frame;
    frame.add(deck);
    b.deck.push(deck);
    return;
  }
  for (const s of [-1, 1]) { b.box(0.5, 3.6, 0.5, m.darkwood, s * 1.7, 0, -6.6); b.box(0.3, 0.3, 1.5, m.darkwood, s * 1.7, 3.4, -5.9); }
  b.box(4.0, 0.4, 0.4, m.darkwood, 0, 3.5, -6.6);
  const deck = new THREE.Group(); deck.position.set(0, -0.1, -6.4); deck.userData.deck = true;   // (its top lies flush with the levelled ground at both ends)
  const plank = (w: number, d: number, x: number, z: number) => { const g = new THREE.Mesh(new THREE.BoxGeometry(w, 0.22, d), m.wood); g.position.set(x, 0, z); g.castShadow = g.receiveShadow = true; deck.add(g); };
  for (let i = 0; i < 29; i++) plank(3.0, 0.42, 0, 0.3 + i * 0.44);
  for (const s of [-1, 1]) { const rail = new THREE.Mesh(new THREE.BoxGeometry(0.16, 0.5, 12.8), m.darkwood); rail.position.set(s * 1.6, 0.3, 6.4); rail.castShadow = true; deck.add(rail); }
  b.g.add(deck); b.deck.push(deck);
};
// Moat: a patch of water marks where a ditch will be dug (the ditch itself is part of the terrain).
const moat: Model = b => {
  if (b.nativeParts) {
    const art = landmarkMats();
    b.pavedDisc(2.27, .114, art.pastureSod, 0, -.076, 0, 40, .11).scale.z = .92;
    b.pavedDisc(2.00, .033, art.clayBank, .013, .001, -.028, 38, .11).scale.z = .89;
    b.pavedDisc(1.81, .026, art.wet, .02, .03, -.036, 38, .092).scale.z = .88;
    b.pavedDisc(1.65, .025, art.basin, .027, .054, -.039, 38, .08).scale.z = .87;
    for (const [x, z, seed] of [[-1.6, -.70, 32], [-.83, -1.42, 46], [.58, -1.52, 94], [1.71, .28, 73]]) {
      b.rubble(x + .145, .032, z + .147, .276, .135, .23, seed);
      b.underplant(x, .066, z, .217, .29 + .058 * Math.sin(seed), seed, 0xaaa271);
    }
    return;
  }
  const g = new THREE.Mesh(new THREE.CylinderGeometry(2.3, 2.3, 0.1, 18), new THREE.MeshStandardMaterial({ color: 0x3f7fa0, roughness: 0.2, metalness: 0.1 }));
  g.position.y = 0.06; b.g.add(g);
};

// Storehouse: a long timber warehouse with a loading door, crates and barrels; it grows into a stone warehouse with a hoist.
function nativeStorehouse(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 6.4 + .7 * tier, depth = 4.4 + .30 * tier;
  const high = 2.38 + tier * .41, floor = .229, front = depth / 2;
  const entry = [2.2, 2.4, 2.5, 2.7][tier], opening = 1.99 + tier * .07, doorH = high - .427;
  const cladding = tier >= 2 ? m.stone : tier === 1 ? m.plaster : m.wood;
  b.box(width + .283, .321, depth + .323, m.darkstone, 0, -.087, 0);
  b.box(width, .070, depth, tier >= 2 ? m.cobble : m.wood, 0, floor - .039, 0);
  b.rearWall(width, high, .23, cladding, 0, floor, -front + .082);
  const vents = [-width * .327, width * .327], ventY = high - .83;
  b.piercedWall(width, high, .21, cladding, 0, floor, front - .074, [
    [0, 0, opening, doorH], ...vents.map(x => [x, ventY, .636, .490] as const),
  ]);
  for (const x of vents) {
    b.window(x, floor + ventY + .229, front - .061, 0, .591, .452);
    for (const dx of [-.205, 0, .205]) b.box(.068, .534, .07, m.iron, x + dx, floor + ventY - .03, front + .066);
  }
  for (const sign of [-1, 1]) {
    const side = sign * width / 2;
    b.box(.229, high, depth - .208, cladding, side, floor, 0);
    for (const y of [floor + .068, floor + high - .213]) {
      b.box(.169, .157, depth + .04, tier >= 2 ? m.stoneMat : m.darkwood, side, y, -.01);
    }
    if (tier < 2) {
      for (const z of [-front, -front * .31, front * .31, front]) {
        b.box(.177, high + .042, .183, m.darkwood, side, floor, z - .008);
      }
      for (const x of [sign * width * .491, sign * width * .365, sign * opening * .548]) {
        b.box(.14, high + .054, .187, m.darkwood, x, floor, front + .027);
      }
      b.brace(sign * width * .372, floor + .479, sign * opening * .55, floor + high - .121, front + .078, .116, m.wood);
    } else for (let i = 0; i < Math.floor(high / .348); i++) {
      b.rubble(side - sign * .049, floor + .348 * i, front -.077, .32 + .139 * (i % 2), .33, .322, 641 + i + sign);
    }
    const gateZ = entry + .029;
    const gateW = opening * .484, gateDepth = .13, yaw = sign * -.873;
    b.box(gateW, doorH, gateDepth, m.wood, sign * opening * .788, floor, gateZ + .356, yaw);
    for (const y of [floor + .472, floor + doorH - .438]) {
      b.box(gateW + .047, .089, .052, m.iron, sign * opening * .775, y, gateZ + .423, yaw);
    }
  }
  b.box(opening + .33, .168, .301, tier >= 2 ? m.stoneMat : m.darkwood, 0, floor + doorH - .006, front + .012);
  b.box(opening + .57, .086, .79, m.cobble, 0, .059, entry + .234);
  b.box(opening + .62, .072, .853, art.gravel, 0, -.014, entry + .848);
  b.pitchedCover(width, depth + .055, 1.64 + tier * .31, 0, floor + high + .013, 0, .47,
    tier === 0 ? 'thatch' : tier < 3 ? 'tile' : 'shingle', cladding);
  const crate = (x: number, y: number, z: number, size: number) => {
    b.box(size, size * .72, size * .89, m.wood, x, y, z);
    for (const dx of [-size * .40, size * .40]) {
      b.box(.082, size * .737, size * .93, m.darkwood, x + dx, y, z);
    }
    b.brace(x - .38 * size, y + .064, x + .367 * size, y + size * .632, z + size * .46, .076, m.darkwood);
  };
  for (const [x, z, size] of [[-width * .35, front + .78, .65], [-width * .473, front + .247, .82],
    [width * .37, front - .31, .75], [width * .39, front + .39, .59]] as const) {
    crate(x, .031, z, size);
  }
  for (const z of [1.01, .268, -.543]) {
    const x = width * .50 + .39;
    b.cyl(.242, .266, .631, m.wood, x, .011, z, 15);
    for (const y of [.133, .478]) b.cyl(.269, .266, .049, m.iron, x, y, z, 15);
    b.pavedDisc(.232, .015, m.darkwood, x, .644, z, 16);
  }
  if (tier >= 2) {
    const hoistX = width * .357, hoistZ = front + .78, beam = floor + high + .441;
    b.rubble(hoistX, -.046, hoistZ, .451, .189, .427, 499);
    b.box(.182, beam, .199, m.darkwood, hoistX, .03, hoistZ);
    b.box(1.69, .188, .194, m.wood, hoistX -.599, beam, hoistZ);
    b.brace(hoistX, beam - .79, hoistX - .844, beam + .007, hoistZ + .088, .133, m.wood);
    b.logH(.224, .123, m.iron, hoistX - 1.353, beam + .071, hoistZ, 'z');
    b.cyl(.019, .019, 1.303, m.straw, hoistX - 1.353, beam - 1.258, hoistZ + .06, 8);
    crate(hoistX - 1.353, beam - 1.791, hoistZ + .068, .52);
    for (const sign of [-1, 1]) b.brace(hoistX - 1.353 + .207 * sign, beam - 1.428,
      hoistX - 1.353, beam - 1.249, hoistZ + .067, .026, m.straw);
    if (tier === 3) b.flag(-width * .367, high + 1.755, -.046, 1.81, .947);
  }
  b.furnish(() => {
    for (const x of [-width * .386, width * .385]) for (const z of [-.75, -.034, .801]) {
      crate(x, floor, z, .575);
      crate(x, floor + .420, z, .501);
    }
  });
  b.tileSurface(m.stone, 1.51, 1.71);
}

const storehouse: Model = b => {
  if (b.nativeParts) { nativeStorehouse(b); return; }
  const t = b.t, m = M(), W = 6.4 + t * 0.7, D = 4.4 + t * 0.3, h = 2.3 + t * 0.4, wm = t >= 2 ? m.stone : t >= 1 ? m.timber : m.wood;
  b.box(W + 0.4, 0.4, D + 0.4, t >= 1 ? m.stone : m.earth, 0, -0.1, 0);
  b.box(W, h, D, wm, 0, 0.3, 0); b.gable(W, D, 1.7 + t * 0.3, t >= 1 ? m.tile : m.thatch, 0, h + 0.3, 0, 0.55);
  b.box(2.0, h - 0.4, 0.14, m.door, 0, 0.3, D / 2 + 0.03); b.box(0.12, h - 0.3, 0.2, m.darkwood, 0, 0.3, D / 2 + 0.05);
  b.box(2.5, 0.2, 0.3, m.darkwood, 0, h - 0.1, D / 2 + 0.1);
  for (const [x, z, s] of [[W / 2 + 0.9, 0.8, 0.9], [W / 2 + 1.0, -0.4, 0.7], [-W / 2 - 0.9, 1.0, 0.8]] as const) b.box(s, s, s, m.wood, x, 0, z);
  for (const [x, z] of [[-W / 2 - 0.8, -0.6], [-W / 2 - 1.5, 0.2]] as const) { b.cyl(0.45, 0.45, 0.9, m.wood, x, 0, z, 10); b.box(0.9, 0.08, 0.08, m.iron, x - 0.45, 0.45, z); }
  // a hand cart waiting at the door
  b.box(1.5, 0.3, 1.0, m.wood, -2.6, 0.5, D / 2 + 1.6); for (const z of [-0.55, 0.55]) b.cyl(0.4, 0.4, 0.12, m.darkwood, -2.6, 0.4, D / 2 + 1.6 + z, 10).rotation.x = Math.PI / 2;
  if (t >= 2) { b.box(0.22, h + 1.6, 0.22, m.darkwood, W / 2 - 0.4, 0.3, D / 2 + 0.5); b.box(2.0, 0.2, 0.2, m.darkwood, W / 2 - 1.3, h + 1.7, D / 2 + 0.5); b.box(0.05, 1.2, 0.05, m.iron, W / 2 - 2.1, h + 0.55, D / 2 + 0.5); }
  if (t === 3) b.flag(-W / 2 + 0.5, h + 1.6, 0, 2.2);
};
// Keep: a mound with a timber tower that grows into a great stone keep. Archers stand on the flat roof inside the parapet (see KEEP_TOP / KEEP_RING in army.ts).
const keep: Model = b => {
  const t = b.t, m = M(), parapet = (w: number, y: number, mat: THREE.Material) => b.battlements(w, w, y, mat, 0.7, 6);
  if (t === 0) {
    if (b.nativeParts) {
      const art = landmarkMats();
      b.cyl(3.49, 6.24, 2.57, art.clampEarth, 0, -.27, 0, 36);
      b.piercedWall(4.6, 3.9, .234, m.wood, 0, 2.3, 2.279,
        [[0, 0, 1.08, 1.94], [-1.46, 2.37, .392, .574], [1.46, 2.37, .392, .574]]);
      b.box(4.6, 3.9, .228, m.wood, 0, 2.3, -2.302);
      for (const sign of [-1, 1]) {
        b.box(.238, 3.90, 4.58, m.wood, sign * 2.31, 2.3, 0);
        b.box(.19, 3.87, .21, m.darkwood, sign * 2.241, 2.3, 2.355);
        b.brace(sign * 2.246, 2.5, sign * .722, 5.967, 2.382, .133, m.darkwood);
        b.window(sign * 1.46, 4.956, 2.315, 0, .35, .543);
        for (let i = 0; i < 13; i++) {
          const x = sign * (1.51 + .228 * i), z = 2.80 + 1.33 * Math.sin(i * 5.72);
          const r = Math.hypot(x, z);
          const ground = Math.min(2.30, -.27 + (6.24 - r) / 2.75 * 2.57);
          b.underplant(x, ground, z, .136, .175 + .058 * (i % 3), 927 + i * 7 + sign, 0x9f9368, i % 4 !== 0);
        }
      }
      for (let i = 0; i < 11; i++) {
        const z = 5.79 - .316 * i, y = Math.min(2.141, .127 + .286 * i);
        b.box(1.663, .191, .335, m.darkwood, 0, y, z);
        b.box(1.766, .051, .349, m.wood, 0, y + .167, z);
      }
    } else {
      b.cone(6.4, 2.6, m.mound, 0, -0.3, 0, 18);
      b.box(4.6, 3.9, 4.6, m.wood, 0, 2.3, 0);
      for (let i = 0; i < 4; i++) b.box(1.6 - i * 0.1, 0.18, 0.7, m.wood, 0, 0.5 + i * 0.5, 3.1 - i * 0.18);
    }
    b.box(5.2, 0.25, 5.2, m.darkwood, 0, 6.2, 0); for (const [x, z, w, d] of [[0, 2.5, 5.2, 0.2], [0, -2.5, 5.2, 0.2], [2.5, 0, 0.2, 5.2], [-2.5, 0, 0.2, 5.2]] as const) b.box(w, 0.9, d, m.wood, x, 6.4, z);
    b.box(1.0, 1.9, 0.2, m.door, 0, 2.3, 2.35);
  } else {
    const w = [0, 7.2, 8.4, 9.4][t], H = [0, 8.2, 10.6, 13.2][t];
    b.box(w + 1.6, b.nativeParts ? .70 : 1.0, w + 1.6, m.darkstone, 0, -0.3, 0);
    if (b.nativeParts) {
      const art = landmarkMats(), face = w / 2;
      const openings: WallOpening[] = [.35, .65].flatMap(level => [-1, 1].map(sign =>
        [sign * w / 4, H * level - .89, .518, 1.00] as const));
      for (const x of [-face + .109, face - .109]) b.box(.346, H, w - .332, m.stone, x, .4, 0);
      for (const sign of [-1, 1]) {
        const gaps: WallOpening[] = sign > 0 ? [[0, 0, 1.484, 2.762], ...openings] : openings;
        b.piercedWall(w, H, .408, m.stone, 0, .4, sign * (face - .151), gaps);
        for (const y of [.35, .65]) for (const x of [-w / 4, w / 4]) {
          b.window(x, H * y, sign * (face - .211), sign < 0 ? Math.PI : 0, .475, .92);
        }
        for (const y of [H * .30, H * .595, H - .1]) {
          b.box(w + .083, .149, .252, art.limestone, 0, y, sign * (face + .027));
        }
      }
      b.box(w - .322, .259, w - .321, m.cobble, 0, H + .332, 0);
      for (let i = 0; i < 11; i++) {
        const across = (i / 10 - .50) * (w - .50);
        for (const sign of [-1, 1]) {
          b.box(.269, .353, .386, m.darkstone, across, H + .123, sign * face);
          b.box(.388, .353, .263, m.darkstone, sign * face, H + .123, across);
        }
      }
      for (const sign of [-1, 1]) for (let i = 0; i < 7; i++) {
        b.rubble(sign * .842, .39 + i * .336, face + .15, .271 + .11 * (i % 2), .314, .446, 736 + sign + i);
      }
      b.arcadeArch(0, 2.536, face + .212, .750, .354, art.limestone);
      for (let i = 0; i < 4; i++) b.box(2.398, .113, .556, art.limestone, 0, .046 + i * .114, face + 1.16 - .207 * i);
      if (t >= 2) for (const x of [-face, face]) for (const z of [-face, face]) {
        for (const y of [.081, H * .54, H + 1.729]) b.cyl(1.565, 1.612, .121, m.darkstone, x, y, z, 22);
      }
      b.tileSurface(m.stone, 1.61, 1.87);
    } else {
      b.box(w, H, w, m.stone, 0, 0.4, 0);
      b.box(2.0, 0.3, 0.5, m.darkstone, 0, 3.0, w / 2 + 0.05);
      for (let i = 0; i < 5; i++) b.box(2.4, 0.2, 0.7, m.stoneMat, 0, 0.2 + i * 0.2, w / 2 + 1.2 - i * 0.2);
      for (const y of [H * 0.35, H * 0.65]) for (const x of [-w / 4, w / 4]) b.window(x, y, w / 2 + 0.02, 0, 0.45, 1.0);
    }
    b.box(w + 0.8, 0.5, w + 0.8, m.darkstone, 0, H + 0.4, 0); parapet(w + 0.6, H + 0.9, m.stone);
    b.box(1.4, 2.6, 0.3, m.door, 0, 0.4, w / 2 + 0.05);
    if (t >= 2) for (const sx of [-1, 1]) for (const sz of [-1, 1]) { b.cyl(1.5, 1.7, H + 2.2, m.stone, sx * (w / 2), -0.3, sz * (w / 2), 14); b.cone(1.8, 2.4, m.slate, sx * (w / 2), H + 1.9, sz * (w / 2), 14); }
    if (t === 3) { b.box(3.0, 3.6, 3.0, m.stone, 0, H + 0.4, 0); b.cone(2.4, 3.2, m.copper, 0, H + 4.0, 0, 4).rotation.y = Math.PI / 4; b.flag(0, H + 7, 0, 3.0); }
  }
};
// Courthouse: a hall with a columned porch, steps and a bell, the scales of justice over the door.
function nativeCourthouse(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 6.4 + tier * .60, depth = 5, base = .36, height = 3 + tier * .50;
  const face = depth / 2, windowY = 1.65 + .175 * tier;
  const wall = [m.wood, m.plaster, m.stone, m.stone][tier];
  const frontWindows = [-.324, -.175, .175, .324].map(offset => width * offset);
  b.box(width + .315, .457, depth + .317, m.darkstone, 0, -.076, 0);
  b.box(width, .073, depth, m.cobble, 0, base - .058, 0);
  b.rearWall(width, height, .242, wall, 0, base, -face + .049);
  b.piercedWall(width, height, .245, wall, 0, base, face - .079, [
    [0, 0, 1.37, 2.19],
    ...frontWindows.map(x => [x, windowY - base - .544, .57, 1.116] as const),
  ]);
  b.box(1.37, 2.19, .145, m.door, 0, base, face + .028);
  b.box(1.73, .171, .26, tier >= 2 ? m.stoneMat : m.darkwood, 0, base + 2.185, face + .039);
  for (const x of frontWindows) b.window(x, windowY, face - .047, 0, .56, 1.11);
  for (const sign of [-1, 1]) {
    const side = sign * width * .50;
    for (const [z, length] of [[-1.865, 1.139], [-.02, 1.66], [1.849, 1.176]]) {
      b.box(.242, height, length, wall, side, base, z);
    }
    for (const z of [-1.025, 1.097]) {
      const sill = windowY - .508 - base;
      b.box(.242, sill, .556, wall, side, base, z);
      b.box(.242, height - sill - 1.022, .556, wall, side, base + sill + 1.022, z);
      b.window(side - sign * .047, windowY, z, sign * Math.PI / 2, .54, 1.027);
    }
    if (tier <= 1) {
      for (const z of [-2.26, -.006, 2.26]) b.box(.132, height + .07, .139, m.darkwood, side, base, z);
      b.box(.129, .151, 4.98, m.darkwood, side, base + height - .249, 0);
    } else {
      b.box(.229, .117, depth + .155, m.stoneMat, side, base + .199, 0);
      b.box(.235, .168, depth + .136, m.stoneMat, side, base + height - .188, 0);
      for (const z of [-face + .08, face - .113]) for (let i = 0; i < Math.floor(height / .42); i++) {
        b.rubble(side - sign * .046, base + i * .42, z, .358 + .158 * (i % 2), .401, .346, 870 + i + z);
      }
    }
  }
  b.pitchedCover(width, depth, 1.82 + tier * .285, 0, base + height, 0, .43,
    tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle', wall);

  const porchWidth = width * .766, porchZ = 3.64, porchBack = 2.43, landing = base - .041;
  const pierX = [-.45, -.15, .15, .45].map(fraction => porchWidth * fraction);
  const archRadius = porchWidth * .115, porchSpring = base + height * .63;
  const cap = porchSpring + archRadius + .196;
  const masonry = tier >= 2 ? art.limestone : m.stone;
  b.box(porchWidth, .276, 1.68, m.cobble, 0, .01, 3.10);
  for (const [y, z, reach] of [[.016, 4.045, .79], [.121, 3.916, .64], [.215, 3.800, .49]]) {
    b.box(porchWidth + .119, .108, reach, masonry, 0, y, z);
  }
  for (const x of pierX) {
    b.box(.426, .105, .46, masonry, x, landing - .015, porchZ);
    if (tier <= 1) {
      b.box(.195, cap - landing - .106, .187, m.darkwood, x, landing + .089, porchZ);
      if (x < pierX[3]) b.brace(x, cap - .64, x + .32, cap - .105, porchZ, .115, m.wood);
      if (x > pierX[0]) b.brace(x, cap - .64, x - .32, cap - .105, porchZ, .115, m.wood);
    } else {
      b.cyl(.146, .178, porchSpring - landing - .269, masonry, x, landing + .123, porchZ, 20);
      b.cyl(.209, .147, .091, masonry, x, porchSpring - .147, porchZ, 18);
      b.box(.374, .102, .36, masonry, x, porchSpring - .071, porchZ);
    }
  }
  if (tier >= 2) for (let i = 0; i < pierX.length - 1; i++) {
    const centre = .5 * (pierX[i] + pierX[i + 1]);
    b.archSpandrel(centre, porchSpring, porchZ, archRadius + .031, porchWidth * .3,
      cap - porchSpring, .214, m.stone);
    b.arcadeArch(centre, porchSpring, porchZ + .036, archRadius, .248, masonry);
  }
  b.box(porchWidth + .29, .159, .215, tier >= 2 ? masonry : m.darkwood, 0, cap - .048, porchZ);
  const run = porchZ - porchBack + .408, rise = .438;
  const canopy = b.box(porchWidth + .411, .139, Math.hypot(run, rise),
    tier === 0 ? m.thatch : tier === 1 ? m.tile : m.slate,
    0, cap + .176, .5 * (porchBack + porchZ) + .022);
  canopy.rotation.x = Math.atan2(rise, run);
  for (let i = 0; i < 13; i++) b.box(.095, .147, .265, m.darkwood,
    (i / 12 - .5) * (porchWidth + .237), cap - .124, porchZ + .100).rotation.x = .27;
  for (const x of [-porchWidth * .54, porchWidth * .54]) {
    b.underplant(x, .033, 3.52, .33, .351 + .061 * tier, 921 + x, 0xada178, false);
    b.table(x + Math.sign(-x) * .369, 2.936, .70, .29, .43);
    if (tier >= 2) {
      b.cyl(.224, .155, .319, m.clay, x + Math.sign(x) * .08, .027, 3.923, 14);
      b.cyl(.232, .229, .057, m.clay, x + Math.sign(x) * .08, .318, 3.923, 14);
      b.underplant(x + Math.sign(x) * .08, .346, 3.923, .23, .389, 747 + x, 0xa59599);
    }
  }
  // Scales hang beneath the eave on the centreline of the entrance.
  const emblemZ = porchZ + .235, bar = cap - .123;
  b.box(.046, .372, .054, m.castmetal, 0, bar - .231, emblemZ);
  b.box(.61, .043, .048, m.castmetal, 0, bar + .019, emblemZ);
  for (const x of [-.247, .247]) {
    for (const offset of [-.077, .077]) {
      b.brace(x, bar + .010, x + offset, bar - .213, emblemZ, .013, m.iron);
    }
    b.cyl(.105, .073, .040, art.rawGold, x, bar - .225, emblemZ, 14);
  }

  const turret = base + height + 1.59 + .23 * tier;
  b.box(1.179, .138, 1.166, m.stone, 0, turret, -.249);
  for (const x of [-.401, .401]) for (const z of [-.649, .151]) {
    b.box(.163, .712, .168, tier >= 2 ? masonry : m.darkwood, x, turret + .117, z);
  }
  b.cyl(.127, .240, .321, art.rawGold, 0, turret + .258, -.249, 16);
  b.cyl(.063, .063, .102, m.iron, 0, turret + .197, -.249, 12);
  b.box(1.18, .109, 1.178, m.stoneMat, 0, turret + .803, -.249);
  if (tier === 3) {
    b.dome(.790, m.copper, 0, turret + .901, -.249, .91);
    b.cyl(.037, .058, .335, art.rawGold, 0, turret + 1.59, -.249, 9);
  } else b.pyramid(1.326, 1.326, .805, tier === 0 ? m.tile : m.slate, 0, turret + .901, -.249);
  b.chimney(-width * .305, base + height + .849, -.80, 1.39, m.stone);
  if (tier >= 1) b.flag(width * .325, base + height + 1.91 + .20 * tier, -.07, 1.76, 1.04);
  b.tileSurface(m.stone, 1.49, 1.71);
}

const courthouse: Model = b => {
  if (b.nativeParts) { nativeCourthouse(b); return; }
  const t = b.t, m = M(), W = 6.4 + t * 0.6, D = 5.0, h = 3.0 + t * 0.5, wm = t >= 2 ? m.stone : t >= 1 ? m.plaster : m.wood;
  b.box(W + 0.6, 0.5, D + 0.6, m.stoneMat, 0, -0.1, 0); b.box(W, h, D, wm, 0, 0.4, 0); b.gable(W, D, 1.8 + t * 0.3, t >= 1 ? m.slate : m.thatch, 0, h + 0.4, 0, 0.5);
  b.box(1.3, 2.2, 0.14, m.door, 0, 0.4, D / 2 + 0.03); b.window(-W * 0.3, 2.0, D / 2 + 0.02); b.window(W * 0.3, 2.0, D / 2 + 0.02);
  b.box(W * 0.62, 0.18, 1.5, m.darkwood, 0, h - 0.2, D / 2 + 0.75);
  for (const x of [-W * 0.27, -W * 0.09, W * 0.09, W * 0.27]) b.cyl(0.17, 0.2, h - 0.5, t >= 2 ? m.stoneMat : m.log, x, 0.4, D / 2 + 1.3, 8);
  for (let i = 0; i < 3; i++) b.box(W * 0.7, 0.18, 0.6, m.stoneMat, 0, 0.1 + i * 0.18, D / 2 + 1.8 - i * 0.2);
  b.box(0.9, 0.9, 0.9, m.wood, 0, h + 2.0, 0); b.pyramid(1.3, 1.3, 0.9, m.slate, 0, h + 2.9, 0); b.sphere(0.2, m.gold, 0, h + 2.4, 0.5);
  b.box(0.04, 0.5, 0.04, m.iron, 0, h - 0.1 + 0.9, D / 2 + 1.7); b.box(0.9, 0.05, 0.05, m.iron, 0, h + 0.5 + 0.7, D / 2 + 1.7);
  if (t >= 1) b.flag(W / 2 - 0.4, h + 1.6, 0, 2.2); b.chimney(-W * 0.3, h + 1.4, -0.6, 1.2, m.stone);
  if (t === 3) b.dome(1.4, m.gold, 0, h + 3.0, 0, 0.8);
};
// Library: a scriptorium (a long timber hall with a reading porch) that grows into a stone library with tall windows, then a bell tower, and at the
// top a domed university with a gilded lantern.
function nativeLibrary(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 6 + .8 * tier, depth = 4.6 + .3 * tier, height = 2.8 + .6 * tier;
  const floor = .286, front = depth * .50, side = width * .50;
  const wall = tier >= 1 ? m.stone : m.plaster;
  const head = floor + 1.94 + .18 * tier, sill = floor + .672;
  const radius = .353 + .031 * tier, surround = radius * 2 + .242;
  const bays = [-.34, -.168, .168, .34].map(part => part * width);
  b.box(width + .359, .357, depth + .384, m.darkstone, 0, -.067, 0);
  b.box(width -.11, .069, depth - .072, m.wood, 0, floor - .039, 0);
  b.rearWall(width, height, .236, wall, 0, floor, -front + .069);
  for (const x of [-side, side]) {
    const openingZ = depth * .239, span = .576, end = front - .09;
    b.box(.227, height, 2 * openingZ - span, wall, x, floor, 0);
    for (const sign of [-1, 1]) {
      const z = sign * openingZ, length = end - openingZ - span / 2;
      const windowHeight = .93 + .133 * tier, centre = head - .472;
      const lower = centre - windowHeight / 2, upper = centre + windowHeight / 2;
      b.box(.227, height, length, wall, x, floor, sign * (end - length / 2));
      b.box(.227, lower - floor, span, wall, x, floor, z);
      b.box(.227, floor + height - upper, span, wall, x, upper, z);
      b.window(x - Math.sign(x) * .057, centre, z, Math.sign(x) * Math.PI / 2, .54, windowHeight);
      b.box(.354, .115, .704, art.limestone, x + Math.sign(x) * .039, sill - .151, z);
    }
  }
  b.piercedWall(width, height, .215, wall, 0, floor, front - .086, [
    [0, 0, 1.27, 2.193],
    ...bays.map(x => [x, sill - floor, surround, head + radius + .165 - sill] as const),
  ]);
  b.box(1.27, 2.193, .146, m.door, 0, floor, front + .030);
  b.box(1.552, .129, .207, art.limestone, 0, floor + 2.169, front + .055);
  for (const x of bays) {
    for (const sign of [-1, 1]) b.box(.126, head - sill, .266, art.limestone,
      x + sign * (radius + .059), sill, front - .047);
    b.archSpandrel(x, head, front - .086, radius - .031, surround, radius + .165, .209, wall);
    b.arcadeArch(x, head, front + .045, radius, .178, art.limestone);
    b.box(radius * 1.933, head - sill, .023, art.chapelGlass, x, sill, front - .15);
    b.voussoir(x, head, front - .15, .001, radius * .972, 0, Math.PI, .028, art.chapelGlass);
    b.box(.038, head + radius - sill - .029, .042, m.lead, x, sill, front - .122);
    for (const y of [sill + .405, sill + .80, head - .164]) {
      b.box(radius * 1.925, .039, .038, m.lead, x, y, front - .121);
    }
    if (tier >= 1) for (const sign of [-1, 1]) b.box(.029, head - sill + radius * .70, .037, m.lead,
      x + sign * radius * .44, sill, front - .119);
    b.box(surround + .16, .089, .327, art.limestone, x, sill - .098, front + .041);
  }
  b.box(width + .168, .145, depth + .199, art.limestone, 0, floor + height - .089, 0);
  b.pitchedCover(width, depth, 1.67 + .247 * tier, 0, floor + height + .075, 0, .418,
    tier === 0 ? 'tile' : 'shingle', wall);

  const landing = floor - .055, near = front + 1.15, canopy = width * .517;
  const eave = floor + height - .285;
  b.box(canopy + .40, .245, 1.58, m.cobble, 0, -.025, front + .59);
  b.box(canopy + .29, .116, .405, art.limestone, 0, .03, front + 1.48);
  for (const sign of [-1, 1]) {
    const x = sign * canopy * .456;
    b.box(.324, .114, .348, art.limestone, x, landing - .012, near);
    b.box(.158, eave - landing - .055, .167, m.darkwood, x, landing + .089, near);
    b.brace(x, eave - .49, x - sign * .419, eave - .059, near, .088, m.wood);
    b.table(x + sign * .382, front + .432, .942, .293, .455);
    b.underplant(x + sign * .46, .023, front + 1.042, .245, .223 + .052 * tier,
      528 + sign, 0xaaa198, false);
  }
  b.box(canopy + .222, .181, .182, m.darkwood, 0, eave - .124, near);
  b.pitchedCover(canopy, 1.38, .486 + .077 * tier, 0, eave, front + .502, .187,
    tier <= 1 ? 'tile' : 'shingle');
  if (tier >= 2) {
    const towerX = side - .772, towerZ = -front + .731, towerY = floor + height + 1.45;
    b.box(1.48, towerY, 1.47, wall, towerX, 0, towerZ);
    b.box(1.64, .128, 1.68, art.limestone, towerX, towerY, towerZ);
    for (const dx of [-.589, .589]) for (const dz of [-.58, .58]) {
      b.box(.26, .918, .257, art.limestone, towerX + dx, towerY + .117, towerZ + dz);
    }
    b.cyl(.116, .271, .417, art.rawGold, towerX, towerY + .274, towerZ, 20);
    b.pyramid(1.86, 1.84, 1.26, m.slate, towerX, towerY + 1.004, towerZ);
    b.flag(towerX, towerY + 2.239, towerZ, 1.28, .71);
  }
  if (tier === 3) {
    const spring = floor + height + 2.03;
    b.cyl(1.15, 1.19, .479, art.limestone, -.53, spring, -.38, 24);
    b.cyl(1.18, 1.189, .071, art.limestone, -.53, spring + .422, -.38, 24);
    b.dome(1.146, m.copper, -.53, spring + .456, -.38, .98);
    b.cyl(.116, .189, .523, art.rawGold, -.53, spring + 1.562, -.38, 12);
  }
  b.furnish(() => {
    for (const x of [-1.63, 1.63]) {
      b.table(x, .123, 1.42, .71, .813);
      for (let i = 0; i < 3; i++) b.box(.169, .035 + .017 * i, .249,
        i % 2 ? m.shutterRed : m.wood, x + (i - 1) * .257, .886, .107, Math.sin(i * 3.75) * .086);
    }
    for (const x of [-1.51, 1.51]) for (let row = 0; row < 3; row++) {
      const y = .323 + .488 * row;
      b.box(1.41, .071, .342, m.wood, x, y, -front + .442);
      for (let i = 0; i < 9; i++) b.box(.106, .201 + .026 * (i % 3), .16,
        [m.darkwood, m.shutterRed, m.shutterBlue][(i + row) % 3], x - .597 + .135 * i,
        y + .073, -front + .45, .05 * Math.sin(i * 7.3));
    }
  });
  b.tileSurface(m.stone, 1.39, 1.56);
}

const library: Model = b => {
  if (b.nativeParts) { nativeLibrary(b); return; }
  const t = b.t, m = M(), W = 6.0 + t * 0.8, D = 4.6 + t * 0.3, h = 2.8 + t * 0.6, wm = t >= 1 ? m.stone : m.plaster;
  b.box(W + 0.6, 0.45, D + 0.6, m.stoneMat, 0, -0.1, 0);
  b.box(W, h, D, wm, 0, 0.35, 0);
  b.gable(W, D, 1.6 + t * 0.3, t >= 1 ? m.slate : m.thatch, 0, h + 0.35, 0, 0.45);
  b.box(1.2, 2.1, 0.14, m.door, 0, 0.35, D / 2 + 0.03);
  const n = 2 + t;   // tall reading windows along the front, more as it grows
  for (let k = 0; k < n; k++) { const x = -W / 2 + W * (k + 0.5) / n; if (Math.abs(x) < 0.9) continue; b.window(x, 1.9, D / 2 + 0.02, 0, 0.55, 1.1); }
  b.box(W * 0.5, 0.15, 1.3, m.darkwood, 0, h - 0.4, D / 2 + 0.65);   // the porch roof
  for (const x of [-W * 0.22, W * 0.22]) b.cyl(0.14, 0.16, h - 0.75, t >= 1 ? m.stoneMat : m.log, x, 0.35, D / 2 + 1.2, 8);
  for (let k = 0; k < 3; k++) b.box(0.25, 0.32, 0.18, [m.wood, m.darkwood, m.wood][k], -0.5 + k * 0.3, 0.35, D / 2 + 1.0);   // books on a lectern by the door
  if (t >= 2) {   // a bell tower at the back corner
    const tx = W / 2 - 0.9, tz = -D / 2 + 0.9, th = h + 3.4;
    b.box(1.6, th, 1.6, m.stone, tx, 0.35, tz); b.pyramid(2.0, 2.0, 1.6, m.slate, tx, th + 0.35, tz); b.flag(tx, th + 1.9, tz, 1.8);
  }
  if (t >= 3) { b.cyl(1.5, 1.6, 0.6, m.stone, 0, h + 1.7, 0, 16); b.dome(1.5, m.copper, 0, h + 2.3, 0, 1.0); b.cyl(0.25, 0.3, 0.7, m.gold, 0, h + 3.7, 0, 8); b.sphere(0.25, m.gold, 0, h + 4.5, 0); }
};
// Market: stalls with striped awnings round a market cross and a well.
function nativeMarket(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  b.pavedDisc(5.18, .088, art.gravel, 0, -.076, .011, 52, .10);
  b.box(1.37, .042, 9.81, art.gravel, 0, .003, .072);
  if (tier >= 1) {
    for (const x of [-2.92, 2.92]) b.box(2.31, .068, 7.59, m.cobble, x, -.003, .013);
  }
  const positions = [[-2.67, -2.57], [2.67, -.07], [-2.67, 2.54], [2.67, -2.68],
    [2.67, 2.54], [-2.67, -.02]];
  const world = b.g;
  for (const [i, [x, z]] of positions.slice(0, 3 + tier).entries()) {
    const stall = new THREE.Group();
    stall.position.set(x, .012, z);
    stall.rotation.y = Math.sign(-x) * Math.PI / 2;
    world.add(stall);
    b.g = stall;
    const high = 1.98 + .083 * (i % 3), length = 2.09 + .157 * (i % 2);
    for (const dx of [-length * .5, length * .5]) for (const dz of [-.581, .581]) {
      b.rubble(dx, -.031, dz, .236, .171, .262, 484 + dx + dz);
      b.box(.109, high - .112, .117, m.darkwood, dx, .110, dz);
      b.brace(dx, high -.428, dx * .717, high -.051, dz, .085, m.wood);
    }
    b.box(length + .211, .118, .115, m.darkwood, 0, high -.084, .628);
    b.box(length + .211, .119, .139, m.darkwood, 0, high -.084, -.613);
    const clothLength = length + .296, clothSpan = 1.414;
    const shade = new THREE.PlaneGeometry(clothLength, clothSpan, 18, 8).rotateX(-Math.PI / 2);
    const positions = shade.getAttribute('position');
    for (let k = 0; k < positions.count; k++) {
      const x = positions.getX(k), z = positions.getZ(k), v = z * 2 / clothSpan;
      const fold = Math.sin(x * 13.42) * .023;
      positions.setY(k, high + .065 + .225 * (1 - v * v) - .067 * v + fold * v * v);
    }
    shade.computeVertexNormals();
    const cloth = new THREE.Mesh(shade, m.canvas[i % 4]);
    cloth.name = 'market-awning';
    cloth.userData.fixed = true;
    cloth.castShadow = true;
    cloth.receiveShadow = true;
    stall.add(cloth);
    const trim = b.box(clothLength, .125, .021, m.canvas[i % 4], 0, high - .123, clothSpan * .50);
    trim.userData.fixed = true;
    b.table(0, .388, length, .524, .782);
    for (let k = 0; k < 12; k++) b.box(.151, .543, .085, k % 5 ? m.wood : m.darkwood,
      -.959 + .174 * k, .143, .608);
    b.box(length + .009, .067, .141, m.darkwood, 0, .691, .637);
    for (let box = 0; box < 3; box++) {
      const hx = -.65 + .65 * box, hz = .396;
      for (const dz of [-.162, .162]) b.box(.489, .114, .046, m.wood, hx, .881, hz + dz);
      for (const dx of [-.228, .228]) b.box(.038, .114, .352, m.wood, hx + dx, .881, hz);
      for (let k = 0; k < 8; k++) {
        const px = hx -.163 + .105 * (k % 4), pz = hz -.094 + .164 * Math.floor(k / 4);
        const fruit = [m.shutterRed, m.hay, m.shutter, m.clay][(i + box) % 4];
        b.sphere(.042 + .011 * Math.sin(k * 8.19) ** 2, fruit, px, .951, pz).scale.set(.91, .78, 1.12);
      }
    }
    for (const dx of [-.712, .471]) {
      b.sphere(.193, SACK, dx, .197, -.471).scale.set(.84, 1.07, .848);
      b.cyl(.052, .057, .109, SACK, dx, .342, -.471, 9);
    }
    b.g = world;
  }
  if (tier >= 2) {
    b.pavedDisc(.858, .136, art.limestone, 0, .024, -1.83, 14, .02);
    b.cyl(.171, .241, 1.19, m.stone, 0, .142, -1.83, 12);
    b.box(.584, .129, .180, art.limestone, 0, 1.198, -1.83);
    b.cyl(.136, .143, .192, art.limestone, 0, 1.314, -1.83, 11);
    if (tier === 3) b.flag(0, 1.421, -1.83, 1.35, .91);
  }
}

const market: Model = b => {
  if (b.nativeParts) { nativeMarket(b); return; }
  const t = b.t, m = M(), awn = m.canvas, goods = [0xb8402f, 0x2f6aa8, 0x4f8a3a, 0xd0a030].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.9 })), n = 3 + t;   // striped canvas (painted.ts) over the stalls, fruit and cloth in flat colours
  b.cyl(5.2, 5.4, 0.12, t >= 1 ? m.cobble : m.earth, 0, -0.05, 0, 24);
  for (let i = 0; i < n; i++) {
    const a = (i / n) * Math.PI * 2 + 0.5, x = Math.cos(a) * 3.4, z = Math.sin(a) * 3.4, rot = -a + Math.PI / 2;
    const g = new THREE.Group(); g.position.set(x, 0, z); g.rotation.y = rot;
    const add = (geo: THREE.BufferGeometry, mat: THREE.Material, px: number, py: number, pz: number) => { const q = new THREE.Mesh(geo, mat); q.position.set(px, py, pz); q.castShadow = true; g.add(q); return q; };
    for (const sx of [-1, 1]) for (const sz of [-0.6, 0.6]) add(new THREE.BoxGeometry(0.12, 2.1, 0.12), m.darkwood, sx * 1.1, 1.05, sz);
    add(new THREE.BoxGeometry(2.6, 0.9, 0.12), m.wood, 0, 0.45, 0.6); const cloth = add(new THREE.BoxGeometry(2.3, 0.1, 1.0), awn[i % 4], 0, 2.15, 0);
    cloth.name = 'market-awning'; cloth.userData.fixed = true; cloth.rotation.x = 0.18;
    for (let k = 0; k < 4; k++) add(new THREE.SphereGeometry(0.2, 6, 5), goods[(i + k) % 4], -0.8 + k * 0.5, 1.0, 0.5);
    b.g.add(g);
  }
  b.cyl(0.35, 0.45, 1.6, m.stone, 0, 0, 0, 8); b.sphere(0.3, m.stone, 0, 1.8, 0);
  if (t >= 2) { b.cyl(0.9, 1.0, 0.7, m.stone, 0, 0, 0, 12); b.cyl(0.35, 0.45, 2.2, m.stone, 0, 0.7, 0, 8); b.flag(0, 2.6, 0, 1.6); }
};
// Waterwheel: a mill house with a big paddle wheel on its side, turning while it works.
const waterwheel: Model = b => {
  const t = b.t, m = M(), W = 4.2 + t * 0.5, D = 3.6, h = 2.5 + t * 0.4, wm = t >= 2 ? m.stone : t >= 1 ? m.timber : m.wood;
  // the stone footing only covers the land side: from behind the house to the bank (FOOT, as the core's WHEEL_FOOT); the wheel hangs beyond it over the water
  const FOOT = 3.2, back = -(W / 2 + 0.2), footing = b.box(FOOT - back, 0.4, D + 0.4, m.stone, (FOOT + back) / 2, -0.1, 0);
  footing.name = 'footing';
  if (b.nativeParts) {
    const face = D / 2, shell = t >= 2 ? m.stone : t === 1 ? m.plaster : m.wood;
    b.piercedWall(W, h, .226, shell, 0, .30, face - .061,
      [[0, 0, .965, 1.70], [-W * .286, .871, .591, .719], [W * .286, .871, .591, .719]]);
    b.box(W, h, .223, shell, 0, .30, -face + .069);
    for (const sign of [-1, 1]) {
      b.box(.227, h, D - .251, shell, sign * W / 2, .30, 0);
      b.box(.14, h + .027, .18, m.darkwood, sign * W * .485, .30, face + .023);
      b.window(sign * W * .286, 1.53, face - .005, 0, .57, .69);
      if (t <= 1) b.brace(sign * W * .47, .439, sign * W * .206, 1.12, face + .063, .105, m.darkwood);
    }
    b.box(W, .071, D, m.wood, 0, .245, 0);
    b.box(1.34, .134, .364, m.darkstone, 0, .06, face + .242);
    b.box(1.18, .111, .279, m.stone, 0, .176, face + .108);
    b.box(1.24, .141, .221, m.darkwood, 0, 1.95, face + .063);
    b.pitchedCover(W, D, 1.6 + t * .30, 0, h + .30, 0, .416, t === 0 ? 'thatch' : t === 3 ? 'shingle' : 'tile', shell);
    b.furnish(() => {
      b.table(-W * .277, -.931, 1.09, .588, .86);
      b.cyl(.604, .643, .211, m.stone, .824, .302, -.117, 18);
      b.cyl(.556, .593, .169, m.darkstone, .824, .513, -.117, 18);
      b.cyl(.060, .067, .647, m.iron, .824, .651, -.117, 12);
      b.logH(.88, .046, m.wood, .824, 1.286, -.117);
    });
  } else {
    b.box(W, h, D, wm, 0, 0.3, 0);
    b.gable(W, D, 1.6 + t * 0.3, t >= 1 ? m.tile : m.thatch, 0, h + 0.3, 0, 0.5);
    b.window(W * 0.28, 1.6, D / 2 + 0.02);
  }
  b.box(0.9, b.nativeParts ? 1.70 : 1.60, 0.14, m.door, 0, 0.3, D / 2 + 0.03);
  b.chimney(-W * 0.3, h + 1.2, -0.4, 1.2);
  // the wheel hangs out over the water on a long axle (the core snaps the house to the bank so the point WHEEL_REACH out from its middle is over the water) and dips below the pad
  const R = 1.7 + t * 0.15, AX = 5.2, DIP = 0.9;
  b.slot('millrace', {}, () => {
    const pivot = new THREE.Group(); pivot.position.set(AX, R - DIP, 0); pivot.rotation.y = Math.PI / 2; pivot.name = 'wheel'; b.g.add(pivot);
    const wheel = new THREE.Group(); pivot.add(wheel);
    const part = (geo: THREE.BufferGeometry, mat: THREE.Material) => { const q = new THREE.Mesh(geo, mat); q.castShadow = true; return q; };
    const detail = b.nativeParts?.level === 0, paddles = b.nativeParts ? 16 : 8;
    for (const s of [-0.5, 0.5]) {
      const rim = part(new THREE.TorusGeometry(R, 0.1, 6, detail ? 44 : b.nativeParts ? 24 : 20), m.darkwood);
      rim.position.z = s;
      wheel.add(rim);
    }
    for (let i = 0; i < paddles; i++) {
      const a = (i / paddles) * Math.PI * 2;
      if (!b.nativeParts) {
        const arm = part(new THREE.BoxGeometry(.12, R * 2, .12), m.darkwood);
        arm.rotation.z = a;
        wheel.add(arm);
      } else if (i % 2 === 0) for (const z of [-.386, .386]) {
        const spoke = part(new THREE.BoxGeometry(.145, R, .116), m.wood);
        spoke.position.set(-Math.sin(a) * R / 2, Math.cos(a) * R / 2, z);
        spoke.rotation.z = a;
        wheel.add(spoke);
      }
      const padGeometry = b.nativeParts ? new THREE.BoxGeometry(.288, .075, 1.12) : new THREE.BoxGeometry(.2, .5, 1.1);
      const pad = part(padGeometry, m.wood);
      pad.position.set(Math.cos(a) * R, Math.sin(a) * R, 0);
      pad.rotation.z = a + (b.nativeParts ? Math.PI / 2 : 0);
      wheel.add(pad);
    }
    wheel.add(part(new THREE.CylinderGeometry(0.22, 0.22, 1.3, 8).rotateX(Math.PI / 2), m.iron));
    b.spin.push(wheel);
    b.box(AX - W / 2 + 0.2, 0.22, 0.22, m.iron, (AX + W / 2) / 2 - 0.1, R - DIP - 0.11, 0);   // the axle running back into the mill house
    const flume = R * 2 - DIP + .41;
    if (b.nativeParts) {
      const art = landmarkMats();
      b.box(.67, .075, 2.63, m.darkwood, AX, flume, -.501);
      for (const x of [AX - .326, AX + .326]) b.box(.083, .21, 2.63, m.wood, x, flume + .064, -.501);
      b.box(.552, .023, 2.61, art.basin, AX, flume + .095, -.495);
    } else b.box(0.8, 0.5, 2.6, new THREE.MeshStandardMaterial({ color: 0x4a7fa0, roughness: 0.2 }), AX - 0.3, flume, 0);
    for (const z of [-1.4, 1.4]) { b.box(0.14, R * 2 + 0.6, 0.14, m.darkwood, AX, -DIP, z); b.box(0.14, R * 2 + 0.6, 0.14, m.darkwood, W / 2 + 0.3, -DIP, z); b.box(AX - W / 2 - 0.1, 0.12, 0.14, m.darkwood, (AX + W / 2) / 2 + 0.1, R * 2 - DIP + 0.1, z); }
  });
  b.box(0.6, 0.6, 0.6, m.wood, -W / 2 - 0.7, 0, 0.8); b.box(0.5, 0.5, 0.5, m.wood, -W / 2 - 0.6, 0, -0.4);
  if (t === 3) b.flag(-W / 2 + 0.4, h + 1.7, 0, 2.0);
};
// Garden: fenced beds of vegetables and herbs with a scarecrow, a tool shed, then trellises and a fountain.
function nativeGarden(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const edge = 4.4;
  b.box(8.71, .066, 8.67, art.soil, 0, -.063, -.018);
  b.box(1.09, .029, 8.55, art.gravel, .029, -.005, -.037);
  b.box(8.53, .028, .758, art.gravel, 0, .003, -.461);
  const fence = (x: number, z: number, length: number, rotated: boolean) => {
    const yaw = rotated ? Math.PI / 2 : 0;
    for (const y of [.231, .493]) b.box(length, .079, .104, m.darkwood, x, y, z, yaw);
    const posts = Math.ceil(length / .555);
    for (let i = 0; i <= posts; i++) {
      const offset = (i / posts - .5) * length;
      const px = x + (rotated ? 0 : offset), pz = z + (rotated ? offset : 0);
      const height = .61 + .088 * Math.sin(i * 5.96 + x + z);
      b.box(.095, height, .087, i % 4 === 1 ? m.darkwood : m.wood, px, .012, pz, yaw);
      b.pyramid(.106, .105, .064, m.wood, px, height, pz);
    }
  };
  for (const sign of [-1, 1]) {
    fence(sign * edge, 0, edge * 2, true);
    fence(sign * 2.61, edge, 3.58, false);
    b.rubble(sign * .792, -.044, edge, .272, .236, .289, 778 + sign);
    b.box(.163, .893, .169, m.darkwood, sign * .792, .152, edge);
  }
  fence(0, -edge, edge * 2, false);
  for (let row = 0; row < 4; row++) for (let col = 0; col < 2; col++) {
    const x = -2.6 + row * 1.75, z = -2.3 + col * 3.4;
    // Keep every bed at the coordinates and soil height used by the live crops.
    b.box(1.30, .224, 2.57, art.soil, x, .011, z);
    for (const side of [-1, 1]) {
      const rx = x + side * .617;
      b.box(.085, .21, 2.64, tier >= 2 ? art.limestone : m.wood, rx, .016, z);
      b.box(1.31, .213, .089, tier >= 2 ? art.limestone : m.wood, x, .016, z + side * 1.275);
      b.box(.106, .072, .105, m.darkwood, rx, .167, z + side * 1.257);
    }
    const hue = [0x967ea7, 0xc3aa65, 0xaab6a0, 0xb18a91][row];
    const plants = b.nativeParts?.level === 0 ? 13 : 7;
    for (let i = 0; i < plants; i++) {
      const dx = (i % 2 - .50) * .827;
      const progress = 2 * Math.floor(i / 2) / Math.ceil(plants / 2) - 1;
      const dz = progress * 1.02 + .119 * Math.sin(i * 8.57 + row + col);
      b.underplant(x + dx, .234, z + dz,
        .136 + .023 * (i % 3), .157 + .043 * (i % 4), 804 + i + row * 11 + col * 73, hue, false);
    }
  }
  const sx = 3.18, sz = 3.24, high = 1.48 + .077 * tier;
  b.box(1.40, .129, 1.19, m.stone, sx, -.034, sz);
  b.box(1.40, high, .105, m.wood, sx, .09, sz - .51);
  for (const dx of [-.657, .657]) b.box(.118, high, 1.04, m.wood, sx + dx, .09, sz);
  b.piercedWall(1.40, high, .131, m.wood, sx, .09, sz + .53,
    [[-.11, 0, .726, 1.32]]);
  for (const x of [sx - .676, sx + .682]) b.box(.138, high + .060, .146, m.darkwood, x, .077, sz + .53);
  b.box(.894, .134, .179, m.darkwood, sx - .111, 1.375, sz + .543);
  b.pitchedCover(1.47, 1.12, .53 + .060 * tier, sx, high + .086, sz, .225,
    tier >= 2 ? 'tile' : 'thatch', m.wood);
  const waterX = -2.19, waterZ = 3.25;
  if (tier >= 2) stoneBasin(b, waterX, .019, waterZ, .647, tier === 3);
  else {
    b.cyl(.275, .237, .577, m.wood, waterX, .011, waterZ, 14);
    for (const y of [.11, .466]) b.cyl(.289, .286, .043, m.iron, waterX, y, waterZ, 14);
    b.pavedDisc(.232, .024, art.basin, waterX, .593, waterZ, 18);
  }
  if (tier >= 1) for (const x of [-2.86, -.01, 2.75]) {
    const z = -3.64;
    for (const side of [-1, 1]) b.box(.068, 1.57, .091, m.darkwood, x + side * .49, .06, z);
    for (const y of [.414, .776, 1.138, 1.492]) b.box(1.027, .046, .051, m.wood, x, y, z);
    for (const xStep of [-.317, 0, .317]) b.box(.046, 1.195, .052, m.wood, x + xStep, .337, z + .006);
    for (let i = 0; i < 7; i++) {
      b.underplant(x + Math.sin(i * 4.87) * .390, .198 + .141 * i, z + .069,
        .148, .191, i + 809 + x, 0xaf9e91, false);
    }
  }
}

const garden: Model = b => {
  if (b.nativeParts) { nativeGarden(b); return; }
  const t = b.t, m = M(), veg = [0x4f8a2f, 0xc2532a, 0x7ab03a, 0xd9a02a, 0x8a3a6a].map(c => new THREE.MeshStandardMaterial({ color: c, roughness: 0.9 })), soil = m.field;
  const R = 4.4;
  for (const [x, z, w, d] of [[0, -R, R * 2, 0.12], [0, R, R * 2, 0.12], [-R, 0, 0.12, R * 2], [R, 0, 0.12, R * 2]] as const) b.box(w, 0.7, d, m.wood, x, 0, z);
  for (let r = 0; r < 4; r++) for (let c = 0; c < 2; c++) {
    const x = -2.6 + r * 1.75, z = -2.3 + c * 3.4; b.box(1.3, 0.25, 2.6, m.earth, x, 0, z);
    if (!b.nativeCropRows) for (let k = 0; k < 5; k++) b.sphere(0.24 + (k % 2) * 0.04, veg[(r + c + k) % 5], x, 0.45, z - 1.0 + k * 0.5);
  }
  b.box(0.08, 1.6, 0.08, m.darkwood, 0, 0, 0); b.box(1.0, 0.08, 0.08, m.darkwood, 0, 1.1, 0); b.sphere(0.2, m.hay, 0, 1.7, 0);
  b.box(1.6, 1.4, 1.3, m.wood, R - 1.2, 0, R - 1.0); b.gable(1.6, 1.3, 0.7, m.thatch, R - 1.2, 1.4, R - 1.0, 0.3);
  b.box(1.0, 0.4, 0.5, m.stoneMat, 0, 0, R - 0.3);
  if (t >= 1) for (const x of [-3, 0, 3]) { b.box(0.08, 1.8, 0.08, m.darkwood, x, 0, -R + 0.4); b.box(1.2, 0.06, 0.06, m.darkwood, x + 0.5, 1.8, -R + 0.4); }
  if (t >= 2) { b.cyl(0.9, 1.0, 0.6, m.stone, 0, 0, -1.6, 12); b.cyl(0.14, 0.2, 1.4, m.stone, 0, 0.6, -1.6, 8); }
};
/** A real rim around a water surface, with a damp inner course and a lower stone bed. */
function stoneBasin(b: B, x: number, y: number, z: number, radius: number, fountain: boolean) {
  const m = M(), art = landmarkMats(), count = fountain ? 8 : 13;
  const wall = radius * 0.18;
  const top = fountain ? 0.48 : 0.30;
  b.cyl(radius, radius + 0.06, 0.08, m.darkstone, x, y, z, count);
  b.pavedDisc(radius - wall * 0.66, 0.026, art.basin, x, y + top - 0.11, z, count);
  for (let i = 0; i < count; i++) {
    const a = i * Math.PI * 2 / count, next = (i + 1) * Math.PI * 2 / count;
    const height = top + (fountain ? 0.0 : Math.sin(i * 5.2) * 0.073);
    const colour = 0.87 + ((i * 13) % 17) / 17 * 0.29;
    b.voussoir(x, y + 0.02, z, radius - wall, radius, a + 0.014, next - 0.014, height, art.ashlar, true, colour);
    b.voussoir(x, y + height - 0.095, z, radius - wall * 1.17, radius - wall * 0.88, a, next, 0.08, art.wet, true, colour);
    if (fountain) b.voussoir(x, y + height + 0.01, z, radius - wall * 1.15, radius + 0.04, a + 0.014, next - 0.014, 0.105, m.stoneMat, true, colour);
  }
  if (fountain) {
    b.cyl(radius * 0.35, radius * 0.43, 0.18, m.stone, x, y + top - 0.10, z, 10);
    b.cyl(radius * 0.13, radius * 0.23, 0.65, m.stone, x, y + top + 0.08, z, 12);
    b.cyl(radius * 0.43, radius * 0.22, 0.19, m.stoneMat, x, y + top + 0.72, z, 18);
    b.pavedDisc(radius * 0.37, 0.022, art.basin, x, y + top + 0.902, z, 18);
    b.cyl(0.026, 0.036, 0.18, m.castmetal, x, y + top + 0.90, z, 8);
    const spout = new THREE.Object3D();
    spout.name = 'landmark-fountain-spout';
    spout.position.set(x, y + top + 1.08, z);
    b.g.add(spout);
  }
}

function plantedCourt(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  b.pavedDisc(4.55, 0.14, art.gravel, 0, -0.035, 0, 48, 0.11);
  b.box(6.6, 0.115, 2.08, m.cobble, 0, 0, -2.35);
  const bay = 1.80, spring = 1.62, front = -1.48;
  for (let i = 0; i <= 3; i++) {
    const x = bay * (i - 1.5);
    for (const z of [front, -3.08]) {
      b.box(0.47, 0.15, 0.48, m.darkstone, x, 0.11, z);
      b.box(0.38, 0.13, 0.39, m.stone, x, 0.26, z);
      b.cyl(0.135, 0.19, 1.19, m.stone, x, 0.39, z, 11);
      b.box(0.41, 0.14, 0.43, m.stoneMat, x, 1.53, z);
    }
    if (i < 3) {
      b.arcadeArch(x + bay / 2, spring + 0.03, front, 0.732, 0.49);
      b.arcadeArch(x + bay / 2, spring + 0.03, -3.08, 0.732, 0.40);
    }
    b.box(0.13, 0.19, 2.05, m.darkwood, x, 2.53, -2.28);
  }
  b.box(6.12, 0.22, 0.38, m.darkwood, 0, 2.44, front);
  b.box(6.12, 0.22, 0.38, m.darkwood, 0, 2.44, -3.08);
  b.gable(5.8, 2.00, 0.91, m.slate, 0, 2.72, -2.27, 0.39);
  stoneBasin(b, 0, 0.13, 1.25, 0.93 + 0.085 * tier, true);
  for (const side of [-1, 1]) {
    const x = side * 2.64, z = 1.70;
    b.box(1.34, 0.24, 2.75, m.darkstone, x, 0.10, z);
    b.box(1.23, 0.245, 2.63, art.soil, x, 0.10, z);
    for (let i = 0; i < 7; i++) {
      const step = z - 1.14 + i * 0.38;
      b.underplant(x + side * 0.23, 0.345, step, 0.33, 0.20 + (i % 3) * .14, i + side * 21, [0xa68bbd, 0xe7dcb2, 0xc07a6d][i % 3]);
      if (i < 5) b.underplant(x - side * 0.32, 0.345, step + 0.15, 0.24, 0.28 + i * 0.046, i * 3 + side, 0xc3b7d8);
    }
    for (let i = 0; i < 4; i++) b.underplant(side * 2.69, 0.32 + i * 0.48, front + 0.13, 0.24, 0.33, i + side * 8, 0x838356);
    const tx = side * 3.55, tz = -0.09;
    const trunk = b.cyl(0.055, 0.108, 1.65 + 0.11 * tier, m.bark, tx, 0.10, tz, 9);
    trunk.rotation.z = side * 0.09;
    for (let i = 0; i < 7; i++) {
      const a = i * 2.4 + side, length = 0.40 + 0.06 * (i % 3);
      const height = 1.28 + i * 0.103 + 0.06 * tier;
      const dx = Math.cos(a), dz = Math.sin(a);
      const start = new THREE.Vector3(tx - side * 0.065, height, tz);
      const end = start.clone().add(new THREE.Vector3(dx * length, 0.34, dz * length));
      const limb = b.cyl(0.016, 0.033, start.distanceTo(end), m.bark, 0, 0, 0, 6);
      limb.position.copy(start.clone().lerp(end, 0.5));
      limb.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), end.clone().sub(start).normalize());
      b.underplant(end.x, end.y - 0.08, end.z, 0.54, 0.62, 17 + side * i, 0x9ca86f);
    }
    const bx = side * 1.69, bz = 2.72;
    for (const dx of [-0.38, 0.38]) b.box(0.16, 0.42, 0.40, m.darkstone, bx + dx, 0.12, bz);
    for (let i = 0; i < 4; i++) b.box(0.98, 0.07, 0.082, m.wood, bx, 0.54, bz - 0.16 + i * .103);
  }
}

/** Surviving wall courses, a cistern and fallen timbers on a masonry ruin's original plot. */
export function buildStoneRuin(kit: BuildingParts) {
  const b = new B(2, 0x7d6040), m = M(), art = landmarkMats();
  b.nativeParts = kit;
  const front = -1.45;
  b.pavedDisc(3.79, 0.10, art.soil, 0, -0.076, -0.01, 35, 0.16);
  for (const [x, width, tall] of [[-2.69, .72, 2.98], [-.30, .65, 3.27], [2.28, .76, 2.18]] as const) {
    b.box(width + .30, .20, .92, m.darkstone, x, 0, front);
    for (let course = 0; course < Math.floor(tall / .31); course++) {
      const shift = .067 * Math.sin(course * 4.1 + x);
      const depth = .56 + .09 * Math.cos(course * 2.7 + x);
      const block = width + .11 * Math.sin(course * 2.5);
      const y = .18 + course * .31, seed = course + Math.round((x + 3) * 21);
      if (course % 3 === 1) {
        const left = block * (.45 + .11 * Math.sin(course * 1.7 + x));
        b.rubble(x + shift - (block - left) * .5, y, front, left, .282, depth, seed);
        b.rubble(x + shift + left * .5, y - .018, front - .035, block - left, .31, depth, seed + 1);
      } else {
        b.rubble(x + shift, y, front, block, .305, depth, seed);
      }
    }
    b.rubble(x + .06, tall - .21, front - .03, width * .81, .22, .61, Math.round(x * 13));
  }
  b.arcadeArch(-1.51, 1.94, front, .88, .61);
  for (let i = 0; i < 9; i++) {
    if (i === 3 || i === 4) continue;
    const a = i * Math.PI / 11;
    b.voussoir(1.0, 1.72, front, .91, 1.19 + .025 * Math.sin(i), a + .022, a + .265, .55, m.stone, false, .82 + .05 * (i % 5));
  }
  for (let i = 0; i < 9; i++) {
    const x = -2.91 + i * .69, z = -2.34 + Math.sin(i * 5.2) * .08;
    const courses = Math.floor(2.5 + 1.65 * Math.cos(i * .77) + (i > 6 ? 1.4 : 0));
    for (let course = 0; course < courses; course++) {
      const offset = .07 * Math.cos(i * 1.83 + course * 2.57);
      b.rubble(x + offset, course * .25, z, .67 - .06 * course + .14 * Math.sin(i + course), .25, .67 - .037 * course, i * 4 + course + 91);
    }
    b.rubble(x - .08, courses * .25 - .025, z - .07, .32 + .07 * (i % 3), .17, .45, i + 143);
  }
  for (const [side, length] of [[-1, 4], [1, 3]] as const) {
    const x = side * 3.05;
    for (let step = 0; step < length; step++) {
      const z = front + .41 + step * .51;
      for (let course = 0; course < length - step - 1; course++) {
        b.rubble(x + .07 * Math.sin(course * 3 + step), .25 * course, z, .57, .258, .58, 11 * step + 3 * course + side * 59);
      }
    }
  }
  stoneBasin(b, .66, .026, 1.26, 1.03, false);
  for (const [x, z, len, turn] of [[-1.6, .76, 2.05, .73], [2.60, -.19, 1.68, -.64]] as const) {
    const log = b.logH(len, .13, m.bark, x, .24, z, 'x');
    log.rotation.y += turn;
    b.logH(.68, .055, m.log, x + .36, .34, z - .26, 'x').rotation.y += turn - .74;
  }
  for (let i = 0; i < 23; i++) {
    const x = -3.2 + ((i * 13) % 25) * .26, z = -2.13 + ((i * 7) % 21) * .22;
    if ((x - .66) ** 2 + (z - 1.26) ** 2 < 1.24 ** 2 || (Math.abs(x + 1.5) < .56 && z < -.6)) continue;
    b.underplant(x, .05, z, .21 + (i % 4) * .059, .24 + (i % 5) * .098, i * 5.1, 0x938e63, i % 3 !== 0);
    if (i % 3 === 0) {
      const rock = b.sphere(.23 + (i % 4) * .065, m.darkstone, x + .22, .10, z + .14);
      rock.scale.set(1.24, .65, .89);
      rock.rotation.y = i * 1.34;
    }
  }
  for (let i = 0; i < 6; i++) {
    b.underplant(-2.74 + i * .12, .70 + .29 * i, front + .32, .25, .48, i * 5.2, 0x81925c);
  }
  bake(b.g, new Set());
  return b.g;
}

// Park: gravel paths, trees, benches and a fountain.
const park: Model = b => {
  if (b.nativeParts) {
    plantedCourt(b);
    const m = M(), art = landmarkMats(), tier = b.t;
    for (const sign of [-1, 1]) {
      const x = sign * 2.64, z = 1.70;
      for (const edge of [-1, 1]) {
        b.box(.119, .106, 2.86, art.limestone, x + edge * .666, .327, z);
        b.box(1.235, .107, .119, art.limestone, x, .327, z + edge * 1.37);
      }
      for (let i = 0; i < 7; i++) {
        b.underplant(x + sign * .45, .343, z - 1.10 + i * .355, .156,
          .20 + (i % 3) * .044, 113 + sign * i, [0x9086b4, 0xd5ccab, 0xb48773][i % 3]);
      }
      b.yew(sign * 3.42, -2.22, 532 + sign, .675 + tier * .067);
      for (let i = 0; i < 5; i++) {
        const along = -1.65 + i * .43;
        const spread = 3.76 + .061 * Math.sin(i * 5.26);
        b.underplant(sign * spread, .097, along, .251, .252 + .105 * (i % 3), 912 + sign * i, 0xa39ab8);
        b.rubble(sign * (spread + .19), .061, along + .11, .26, .129, .247, 514 + i + sign);
      }
      const benchX = sign * 1.69, benchZ = 2.72;
      for (const dx of [-.40, .40]) {
        b.box(.076, .43, .082, m.castmetal, benchX + dx, .568, benchZ + .177).rotation.x = .085;
        b.box(.083, .064, .344, m.darkwood, benchX + dx, .708, benchZ + .009);
      }
      for (const y of [.759, .899]) b.box(.988, .097, .087, m.wood, benchX, y, benchZ + .181);
      if (tier >= 1) {
        b.ivy({
          width: .43, height: 2.32,
          at: (s, h) => [sign * 2.70 - .215 + s, h + .12, -1.27],
          out: () => [0, 1],
        }, tier * 4.1 + sign * 1.8);
      }
    }
    return;
  }
  const t = b.t, m = M(), pale = new THREE.MeshStandardMaterial({ color: 0xcfc3a4, roughness: 1 });
  b.cyl(4.6, 4.8, 0.06, groundMaterial(0x6f9a4a), 0, 0, 0, 24);
  b.box(8.6, 0.08, 1.1, pale, 0, 0.04, 0); b.box(1.1, 0.08, 8.6, pale, 0, 0.04, 0);
  for (const [x, z, k] of [[-2.8, -2.8, 0], [2.9, -2.6, 1], [-2.7, 2.9, 2], [3.0, 2.8, 0]] as const) b.tree(k === 1 ? 2 : 1, 0.42 + t * 0.07, x, 0, z, x * 1.3 + z);
  b.cyl(1.0, 1.1, 0.5, m.stone, 0, 0, 0, 14); b.cyl(0.9, 0.9, 0.1, new THREE.MeshStandardMaterial({ color: 0x4a8ab0, roughness: 0.15 }), 0, 0.5, 0, 14); b.cyl(0.14, 0.18, 1.2, m.stone, 0, 0.5, 0, 8); b.sphere(0.28, m.stone, 0, 1.8, 0);
  for (const [x, z, r] of [[0, 1.9, 0], [0, -1.9, Math.PI], [1.9, 0, Math.PI / 2], [-1.9, 0, -Math.PI / 2]] as const) { const bn = b.box(1.1, 0.12, 0.4, m.wood, x, 0.45, z); bn.rotation.y = r; b.box(1.1, 0.4, 0.08, m.wood, x, 0.55, z).rotation.y = r; }
  for (let i = 0; i < 6; i++) { const a = i * 1.05 + 0.3; b.sphere(0.16, [new THREE.MeshStandardMaterial({ color: 0xd9505a }), new THREE.MeshStandardMaterial({ color: 0xe8c04a }), new THREE.MeshStandardMaterial({ color: 0xb07ad0 })][i % 3], Math.cos(a) * 3.6, 0.2, Math.sin(a) * 3.6); }
  if (t >= 2) { for (const sx of [-1, 1]) for (const sz of [-1, 1]) b.cyl(0.1, 0.1, 2.2, m.stoneMat, sx * 1.4 + 3.0, 0, sz * 1.4 + 0.0, 6); b.pyramid(3.6, 3.6, 1.0, m.tile, 3.0, 2.2, 0); }
};
// Previews for the terraforming pieces (the changed ground itself comes from the terrain).
const riverPiece: Model = b => {
  const g = new THREE.Mesh(new THREE.CylinderGeometry(2.6, 2.6, 0.1, 18), new THREE.MeshStandardMaterial({ color: 0x4f8fb0, roughness: 0.2 })); g.position.y = 0.06; b.g.add(g);
  b.box(0.3, 0.2, 2.2, M().iron, 0, 0.2, 0); b.cone(0.5, 0.7, M().iron, 0, 0.2, 1.4, 4).rotation.x = Math.PI / 2;
};
const moundPiece: Model = b => { b.cone(2.6, 1.8, M().mound, 0, 0, 0, 14); };
const pitPiece: Model = b => { const g = new THREE.Mesh(new THREE.CylinderGeometry(2.4, 1.6, 0.4, 14), new THREE.MeshStandardMaterial({ color: 0x2f2a22, roughness: 1 })); g.position.y = 0.02; b.g.add(g); };

const portWarehouse = (tier: number) => ({ width: 5.6 + tier * 0.6, depth: 3.8, x: -1.5, z: -1.0 });
function portFooting(b: B, mat: THREE.Material, height = 0.45) {
  const { width, depth, x, z } = portWarehouse(b.t);
  b.box(width + 0.6, height, depth + 0.6, mat, x, 0.35 - height, z);
}
// The port snaps onto a shore with its pier extending along local +Z.
const port: Model = b => {
  const t = b.t, m = M(), { width: W, depth: D, x, z } = portWarehouse(t);
  const h = 2.6 + t * 0.4, wm = t >= 2 ? m.stone : t >= 1 ? m.timber : m.wood;
  b.slot('warehouseFooting', {}, () => portFooting(b, t >= 1 ? m.stone : m.earth));
  if (b.nativeParts) {
    const art = landmarkMats(), front = z + D / 2, shell = t === 1 ? m.plaster : wm;
    b.box(W, .059, D, m.wood, x, .318, z);
    b.box(W, h, .203, shell, x, .35, z - D / 2);
    b.piercedWall(W, h, .248, shell, x, .35, front,
      [[0, 0, 1.81, h - .44], [-W * .324, h - 1.218, .594, .597], [W * .324, h - 1.218, .594, .597]]);
    for (const sign of [-1, 1]) {
      b.box(.217, h, D - .206, shell, x + sign * W / 2, .35, z);
      b.box(.136, h + .028, .179, m.darkwood, x + sign * W * .492, .35, front + .036);
      b.window(x + sign * W * .324, h - .578, front + .015, 0, .557, .567);
      b.box(.676, .145, .716, m.wood, x + sign * W * .38, .053, front + .64);
      b.rubble(x + sign * W * .423, -.017, front + .66, .344, .181, .479, 491 + sign);
    }
    b.pitchedCover(W, D, 1.60 + t * .3, x, h + .35, z, .43,
      t === 0 ? 'thatch' : t === 3 ? 'shingle' : 'tile', shell);
    b.box(2.07, .109, .383, m.stone, x, .186, front + .189);
    b.box(2.18, .046, .54, art.gravel, x, .018, front + .438);
    b.box(2.31, .154, .183, m.darkwood, x, h - .09, front + .073);
    b.tileSurface(m.stone, 1.43, 1.61);
  } else {
    b.box(W, h, D, wm, x, 0.35, z);
    b.gable(W, D, 1.6 + t * 0.3, t >= 1 ? m.tile : m.thatch, x, h + 0.35, z, 0.5);
    b.box(2.2, 0.2, 0.3, m.darkwood, -1.5, h - 0.05, D / 2 - 0.85);
  }
  b.box(1.8, h - 0.4, 0.14, m.door, -1.5, 0.35, D / 2 - 0.9);
  for (const [x, z, s] of [[1.8, -2.4, 0.9], [2.8, -1.4, 0.7], [-5.2, 0.4, 0.8]] as const) b.box(s, s, s, m.wood, x, 0, z);
  b.cyl(0.45, 0.45, 0.9, m.wood, 2.4, 0, 0.6, 10);
  // the pier: planks on posts, running out over the water
  const L = 11;
  const boards = b.nativeParts ? 42 : 22, interval = L / boards;
  for (let i = 0; i < boards; i++) {
    const z = 2 + (i + .5) * interval;
    b.box(2.8, .2, interval - .01, i % 4 === 0 ? m.log : m.wood, 2.2, .5, z);
    if (b.nativeParts?.level === 0) for (const x of [1.01, 3.36]) {
      b.box(.031, .012, .032, m.iron, x, .698, z);
    }
  }
  for (let z = 2.5; z < L + 2; z += 2.2) for (const x of [0.9, 3.5]) {
    b.slot(`port-pile-${x}-${z}`, { x, z }, () => {
      if (b.nativeParts) {
        b.cyl(.16, .197, 2.6, m.bark, x, -2.1, z, 12);
        b.cyl(.186, .185, .091, m.darkwood, x, .315, z, 12);
      } else b.box(0.28, 2.6, 0.28, m.darkwood, x, -2.1, z);
    });
  }
  for (const x of [0.98, 3.42]) b.cyl(0.14, 0.17, 0.57, m.darkwood, x, 0.7, 12.65, 8);
  // a crane at the quayside
  const craneY = 4.2 + t * .60;
  b.box(0.3, 4.0 + t * 0.6, 0.3, m.darkwood, 3.2, 0.5, 2.6);
  b.box(3.0, 0.25, 0.25, m.darkwood, 1.9, craneY, 2.6);
  b.box(.034, 1.59, .035, b.nativeParts ? m.straw : m.iron, .60, craneY - 1.50, 2.60);
  if (b.nativeParts) {
    b.brace(3.2, craneY - 1.326, 1.71, craneY + .082, 2.617, .179, m.wood);
    b.logH(.231, .193, m.wood, .593, craneY + .126, 2.61, 'z');
    b.box(.61, .319, .593, m.wood, .60, craneY - 2.013, 2.61);
    for (const offset of [-.236, .236]) b.brace(.60 + offset, craneY - 1.71, .60, craneY - 1.496, 2.626, .028, m.straw);
    for (const x of [1.014, 3.385]) b.box(.158, .154, L, m.darkwood, x, .363, 7.5);
  }
  if (t >= 2) { b.cyl(1.0, 1.2, 5.5, m.stone, -4.8, -0.2, 1.4, 12); b.cone(1.3, 1.8, m.slate, -4.8, 5.3, 1.4, 12); b.flag(-4.8, 7.0, 1.4, 2.2); }
};

/** A toll post: a keeper's hut beside the road and a striped barrier pole across it; better tiers add a stone gatehouse and a flag. */
// Toll post: the road runs through it. Two posts stand either side of the road (along the model's z axis; the core snaps the building onto a road so that this axis lies along it, see toll_snap),
// a striped barrier arm is swung up over the road, and the toll keeper's hut stands beside it. The ground between the posts is left bare: the road is drawn through (crates/game-core/src/lib.rs).
function nativeToll(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const home = 2.39, door = 1.50, depth = 1.61, width = 1.81, z = -.20;
  const base = .123, high = 1.83 + .191 * tier, wall = tier >= 2 ? m.stone : m.wood;
  b.box(width + .169, .182, depth + .163, m.darkstone, home, -.056, z);
  b.box(width, .062, depth, m.wood, home, base - .044, z);
  b.box(.152, high, depth, wall, home + width / 2, base, z);
  b.rearWall(width, high, .153, wall, home, base, z - depth * .50);
  b.piercedWall(width, high, .153, wall, home, base, z + depth * .50, [[0, .834, .478, .49]]);
  b.window(home, base + 1.078, z + depth * .50, 0, .439, .473);
  for (const sign of [-1, 1]) b.box(.148, high, .522, wall, door, base, z + sign * .544);
  b.box(.151, high - 1.473, .575, wall, door, base + 1.473, z);
  b.box(.114, 1.47, .553, m.door, door - .037, base, z);
  b.box(.269, .092, .651, m.stone, door - .173, .012, z);
  b.box(.219, .103, .734, tier >= 2 ? art.limestone : m.darkwood, door - .059, base + 1.439, z);
  b.pitchedCover(width + .069, depth, .87 + .106 * tier, home, base + high, z, .227,
    tier === 0 ? 'thatch' : tier === 3 ? 'shingle' : 'tile', wall);
  for (const sign of [-1, 1]) {
    const x = sign * 1.27;
    b.rubble(x, -.043, -.06, .403, .178, .416, 774 + sign);
    b.box(.216, 1.299, .221, m.darkwood, x, .098, -.06);
    b.box(.265, .099, .268, m.iron, x, 1.184, -.06);
    b.box(.262, .105, .256, m.wood, x, 1.394, -.06);
  }
  const pivot = -1.27, angle = .76, pivotY = 1.32;
  for (let i = 0; i < 10; i++) {
    const d = -.589 + (i + .5) * .321;
    const beam = b.box(.326, .094, .117, i % 2 ? art.fireDoor : m.wood,
      pivot + Math.cos(angle) * d, pivotY + Math.sin(angle) * d - .045, -.07);
    beam.rotation.z = angle;
  }
  b.rubble(pivot - .403, .746, -.073, .288, .239, .277, 813);
  b.logH(.292, .087, m.iron, pivot, pivotY, -.060, 'z');
  b.box(.452, .339, .071, m.darkwood, 1.41, .704, .275);
  for (const y of [.774, .841, .923]) b.box(.303, .023, .017, art.limestone, 1.41, y, .316);
  if (tier >= 2) {
    b.cyl(.074, .089, 1.50, m.darkwood, -1.27, .019, -.81, 10);
    b.box(.211, .252, .204, m.iron, -1.27, 1.514, -.81);
    b.box(.151, .164, .212, m.straw, -1.27, 1.553, -.81);
    b.pyramid(.237, .228, .128, m.iron, -1.27, 1.761, -.81);
  }
  if (tier === 3) b.flag(home + .48, base + high + .84, z, 1.44, .86);
  b.tileSurface(m.stone, 1.43, 1.70);
}

const toll: Model = b => {
  if (b.nativeParts) { nativeToll(b); return; }
  const t = b.t, m = M();
  b.box(1.8, 1.9, 1.6, t >= 2 ? m.stone : m.wood, 2.4, 0.1, -0.2); b.gable(2.0, 1.8, 0.9, t >= 1 ? m.tile : m.thatch, 2.4, 2.0, -0.2, 0.25);
  b.box(0.1, 1.4, 0.5, m.door, 1.5, 0.1, -0.2);   // the keeper's door looks onto the road
  for (const x of [-1.3, 1.3]) b.box(0.32, 1.7, 0.32, m.darkwood, x, 0, 0);
  b.box(0.1, 0.5, 0.5, m.plaster, 1.3, 1.0, 0.2);   // the board with the tariff
  // the barrier arm, swung up from the left post: striped red and white, with a counterweight behind the post
  const ang = 0.7;
  for (let i = 0; i < 6; i++) { const seg = b.box(0.5, 0.16, 0.16, i % 2 ? m.shutterRed : m.plaster, -1.3 + Math.cos(ang) * (0.3 + 0.5 * i), 1.45 + Math.sin(ang) * (0.3 + 0.5 * i), 0); seg.rotation.z = ang; }
  b.box(0.35, 0.35, 0.35, m.stone, -1.3 - 0.35, 1.3, 0);
  b.cyl(0.07, 0.07, 1.8, m.darkwood, 3.4, 0, 0.9, 6);
  if (t >= 2) b.flag(3.4, 2.0, 0.9, 1.8);
};

/** The ghost shown while placing a bridge (the real bridge is drawn by spans.ts): ten units of deck with posts, stretched to the real length. */
/** The ghost of a road piece: a patch of beaten earth. */
/** A plaza: a paved square with a node on each of its four sides (a post on either hand of each) where roads join it, and a medallion in the middle. Its benches, trees, fountain and lanterns are options. */
function nativePlaza(b: B) {
  const m = M(), art = landmarkMats();
  b.box(10.43, .074, 10.43, art.soil, 0, -.048, 0);
  b.box(9.71, .096, 9.71, m.cobble, 0, -.025, 0);
  for (const swapped of [false, true]) {
    for (const direction of [-1, 1]) {
      const rx = swapped ? direction : 0, rz = swapped ? 0 : direction, yaw = swapped ? Math.PI / 2 : 0;
      const approach = b.pavedDisc(1.37, .054, art.gravel, rx * 5.19, -.029, rz * 5.19, 28, .15);
      approach.rotation.y = yaw;
      approach.scale.z = .73;
      const bond = [2.41, 2.98, 3.55, 4.12, 4.69];
      for (const side of [-1, 1]) for (let i = 0; i < bond.length; i++) {
        const x = swapped ? rx * 4.954 : side * bond[i], z = swapped ? side * bond[i] : rz * 4.954;
        b.box(.552, .089, .298, i % 4 === 3 ? m.darkstone : art.limestone,
          x, .011, z + .009 * Math.sin(i * 7.19), yaw);
      }
      for (const side of [-1, 1]) {
        const x = swapped ? rx * 5.30 : side * 1.50, z = swapped ? side * 1.50 : rz * 5.30;
        b.box(.492, .102, .492, m.darkstone, x, .018, z);
        b.box(.329, .554, .331, art.limestone, x, .115, z);
        b.box(.426, .121, .426, art.limestone, x, .668, z);
        b.pyramid(.394, .394, .095, art.wet, x, .787, z);
      }
    }
    for (let i = -7; i <= 7; i++) {
      if (Math.abs(i) < 3) continue;
      for (let row = 0; row < 3; row++) {
        const across = (row - 1) * .794;
        const through = i * .629 + .078 * (row % 2);
        b.box(.777, .058, .610, art.limestone, swapped ? through : across, .057,
          swapped ? across : through, swapped ? Math.PI / 2 : 0);
      }
    }
  }
  b.pavedDisc(1.682, .054, art.gravel, 0, .079, 0, 40);
  const sectors = 24;
  for (let i = 0; i < sectors; i++) {
    const angle = 2 * Math.PI * i / sectors, next = 2 * Math.PI * (i + 1) / sectors;
    b.voussoir(0, .112, 0, 1.525, 1.732, angle + .009, next - .009, .045,
      i % 2 ? art.limestone : art.wet, true, .94 + .067 * (i % 3));
    b.voussoir(0, .119, 0, .62, 1.52, angle + .008, next - .008, .027, art.limestone, true,
      .88 + (i % 3 === 1 ? .13 : .04));
    b.voussoir(0, .116, 0, .214, .604, angle + .013, next - .013, .040, art.wet, true);
  }
  b.pavedDisc(.217, .035, art.limestone, 0, .116, 0, 12);
  for (const sx of [-1, 1]) for (const sz of [-1, 1]) {
    const x = sx * 4.12, z = sz * 4.12;
    b.pavedDisc(.629, .123, art.soil, x, .011, z, 17, .082);
    for (let i = 0; i < 13; i++) {
      const angle = 2 * Math.PI * i / 13;
      b.rubble(x + .584 * Math.sin(angle), .021, z + .584 * Math.cos(angle),
        .18 + .038 * (i % 3), .161, .216, i + 72 + 9 * sx + 3 * sz);
      if (i % 2 === 0) b.underplant(x + .32 * Math.sin(angle), .135, z + .32 * Math.cos(angle),
        .143 + .030 * (i % 3), .227 + .059 * (i % 4), 417 + i + 29 * sx + 11 * sz,
        i % 3 ? 0xb48ba0 : 0xaaa270);
    }
  }
}

const plaza: Model = b => {
  if (b.nativeParts) { nativePlaza(b); return; }
  const m = M();
  // worn ground round the kerb (feet and carts leave the grass bare where the square meets it), widest where the roads come in
  b.box(10.9, 0.03, 10.9, m.trampled, 0, 0, 0);
  for (const [x, z] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) b.box(x ? 1.2 : 3.4, 0.035, z ? 1.2 : 3.4, m.trampled, x * 5.7, 0, z * 5.7);
  b.box(10.2, 0.12, 10.2, m.stone, 0, 0, 0);                               // the kerb all round
  b.box(9.6, 0.16, 9.6, m.cobble, 0, 0, 0);                               // cobbles
  b.box(2.2, 0.18, 9.6, m.stone, 0, 0, 0); b.box(9.6, 0.18, 2.2, m.stone, 0, 0, 0);   // a cross of flagstones between the nodes, where the carts go
  // the market cross in the middle: three octagonal steps, a shaft and a cross head (a fountain, an option, takes the steps into its basin)
  b.cyl(1.3, 1.35, 0.2, m.stone, 0, 0.12, 0, 8); b.cyl(0.95, 1.0, 0.2, m.stone, 0, 0.32, 0, 8); b.cyl(0.6, 0.65, 0.2, m.darkstone, 0, 0.52, 0, 8);
  b.cyl(0.13, 0.17, 2.5, m.stone, 0, 0.72, 0, 8); b.box(0.2, 0.62, 0.2, m.stone, 0, 3.15, 0); b.box(0.7, 0.18, 0.18, m.stone, 0, 3.4, 0);
  for (const [x, z] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {   // the node of this side: a low post on either hand, where the road comes in
    const px = x ? x * 5.3 : 0, pz = z ? z * 5.3 : 0, sx = x ? 0 : 1.5, sz = z ? 1.5 : 0;
    for (const s of [-1, 1]) { b.box(0.5, 0.7, 0.5, m.stone, px + sx * s, 0, pz + sz * s); b.box(0.62, 0.12, 0.62, m.darkstone, px + sx * s, 0.7, pz + sz * s); }
  }
};

const pastureGrass = groundMaterial(0x788d4b, { vertexColors: true });
function nativeLivestockPen(b: B, pigs: boolean) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = PEN_HALF_WIDTH, depth = PEN_HALF_DEPTH, gap = .9;
  b.box(width * 2.013, .045, depth * 2.013, pigs ? m.trampled : art.pastureSod, 0, -.044, 0);
  b.pavedDisc(1.13, .028, art.soil, .033, -.011, depth - .793, 27, .164).scale.z = 1.16;
  for (let i = 0; i < (pigs ? 6 : 13); i++) {
    const side = i % 2 ? -1 : 1, x = side * (2.03 + .76 * Math.sin(i * 3.483));
    const z = pigs ? -2.04 + .389 * Math.cos(i * 6.831) : .79 + 1.76 * Math.cos(i * 6.831);
    b.underplant(x, .009, z, .180 + .035 * (i % 5), .126 + .029 * (i % 3), 891 + i, 0xa59f78, i % 3 !== 0);
  }
  const rail = (x: number, z: number, length: number, turn: number) => {
    for (const y of [.394, .749]) b.box(length, .132, .105, m.wood, x, y, z, turn);
    const intervals = Math.ceil(length / 1.65);
    for (let i = 0; i <= intervals; i++) {
      if (turn !== 0 && (i === 0 || i === intervals)) continue;
      const step = length * (i / intervals - .5), px = x + step * Math.cos(turn), pz = z + step * Math.sin(turn);
      b.box(.193, 1.101 + .048 * Math.sin(i * 5.37), .203, tier >= 2 ? m.stone : m.darkwood, px, -.023, pz);
      b.pyramid(.206, .209, .083, tier >= 2 ? art.limestone : m.wood, px, 1.066 + .048 * Math.sin(i * 5.37), pz);
    }
  };
  rail(0, -depth, 2 * width, 0);
  for (const sign of [-1, 1]) {
    rail(sign * width, 0, 2 * depth, Math.PI / 2);
    rail(sign * (width + gap) * .5, depth, width - gap, 0);
    b.rubble(sign * gap, -.034, depth, .321, .154, .329, 718 + sign);
    b.box(.247, .252, .246, m.darkwood, sign * gap, 1.01, depth);
    for (let i = 0; i < 9; i++) b.underplant(sign * (width - .339), .007,
      -depth + .47 + (2 * depth - .94) * i / 8, .211, .181 + .076 * (i % 3), 718 + sign + i * 7, 0xa59f78, i % 4 === 1);
  }
  const sx = -2.52, sz = -3.08, shedW = 2.53 + tier * .444, roofH = 1.70 + tier * .14;
  b.box(shedW, .049, 1.47, art.soil, sx, -.015, sz);
  b.box(shedW, roofH - .10, .145, m.wood, sx, .021, sz - .759);
  if (pigs) {
    for (const x of [sx - shedW * .485, sx + shedW * .485]) {
      for (let i = 0; i < 8; i++) b.box(.119, .661 + .031 * (i % 3), .145, m.wood,
        x, .031, sz - .666 + .186 * i);
    }
    b.pavedDisc(1.59, .044, art.clayBank, 1.64, -.027, .857, 34, .18).scale.z = .836;
    b.pavedDisc(1.293, .021, m.wallow, 1.64, .019, .857, 32, .156).scale.z = .734;
    b.pavedDisc(.976, .016, art.muddyWater, 1.711, .037, .886, 33, .239).scale.z = .698;
    for (let i = 0; i < 13; i++) {
      const a = i * Math.PI * 2 / 13, r = 1.34 + .11 * Math.sin(i * 4.86);
      b.scarredRock(1.64 + r * Math.cos(a), -.033, .857 + .80 * r * Math.sin(a),
        .18 + .061 * (i % 3), .047 + .029 * (i % 3), .238, 876 + i, art.clayBank);
    }
    b.pavedDisc(.694, .026, m.trampled, -2.77, -.01, 1.23, 24, .12);
  }
  for (const dx of [-shedW * .463, shedW * .463]) for (const dz of [-.708, .708]) {
    b.rubble(sx + dx, -.037, sz + dz, .261, .152, .267, 681 + dx + dz);
    b.box(.152, roofH - .079, .166, m.darkwood, sx + dx, .103, sz + dz);
    b.brace(sx + dx, roofH - .493, sx + dx * .691, roofH - .017, sz + dz, .086, m.wood);
  }
  b.pitchedCover(shedW + .104, 1.64, .70 + .131 * tier, sx, roofH, sz, .293,
    tier >= 2 ? 'tile' : 'thatch');
  for (let i = 0; i < (b.nativeParts?.level === 0 ? 23 : 12); i++) {
    b.box(.121 + .079 * (i % 3), .018, .028, m.straw,
      sx + .87 * Math.sin(i * 8.19), .037, sz + .613 * Math.cos(i * 7.67), i * 1.66);
  }
  const tx = 2.52, tz = -3.67;
  b.box(2.42, .12, .636, m.wood, tx, .141, tz);
  for (const dx of [-1.13, 1.13]) {
    b.box(.179, .181, .606, m.darkwood, tx + dx, .019, tz);
    b.box(.096, .273, .622, m.wood, tx + dx, .226, tz);
  }
  for (const dz of [-.289, .289]) b.box(2.43, .258, .079, m.wood, tx, .258, tz + dz);
  b.box(2.107, .061, .485, pigs ? m.clay : m.hay, tx, .305, tz);
  if (pigs) {
    b.box(.483, .067, .459, m.stone, tx, .328, tz);
    for (const x of [tx - .633, tx + .662]) {
      for (let i = 0; i < 10; i++) b.sphere(.034 + .013 * (i % 3), m.hay,
        x - .203 + .103 * (i % 5), .375, tz - .097 + .168 * Math.floor(i / 5));
    }
  }
  if (tier >= 1) {
    b.cyl(.285, .244, .444, m.wood, tx + .699, .019, tz + .779, 16);
    for (const y of [.11, .38]) b.cyl(.292, .292, .038, m.iron, tx + .699, y, tz + .779, 16);
    b.pavedDisc(.232, .015, art.basin, tx + .699, .455, tz + .779, 18);
  }
}
const livestockPen = (pigs: boolean): Model => b => {
  if (b.nativeParts) { nativeLivestockPen(b, pigs); return; }
  const m = M(), x = PEN_HALF_WIDTH, z = PEN_HALF_DEPTH;
  const post = b.t === 2 ? m.stone : m.darkwood;
  b.box(2 * x, 0.07, 2 * z, pigs ? m.trampled : pastureGrass, 0, 0.025, 0);
  if (pigs) {
    const mud = b.cyl(1.51, 1.74, 0.05, m.wallow, 1.65, 0.095, 0.9, 13);
    mud.scale.z = 0.72;
    b.box(0.86, 0.36, 1.7, m.darkwood, -3.45, 0, 1.8);
    b.box(0.68, 0.08, 1.53, m.hay, -3.45, 0.31, 1.8);
  }
  for (const side of [-1, 1]) {
    for (const dz of [-z, 0, z]) b.box(0.22, 1.18, 0.22, post, side * x, 0, dz);
    b.box(0.22, 1.28, 0.22, post, side * 0.9, 0, z);
    b.box(0.22, 1.18, 0.22, post, side * x / 2, 0, -z);
    for (const y of [0.35, 0.75]) {
      b.box(0.12, 0.14, 2 * z, m.wood, side * x, y, 0);
      b.box(x - 0.9, 0.14, 0.12, m.wood, side * (x + 0.9) / 2, y, z);
    }
  }
  for (const y of [0.35, 0.75]) b.box(2 * x, 0.14, 0.12, m.wood, 0, y, -z);
  const shed = b.t > 0 ? 3.4 : 2.5;
  b.box(shed, 1.55, 0.18, m.wood, -2.5, 0.07, -3.95);
  for (const dx of [-1, 1]) b.box(0.19, 1.68, 0.2, m.darkwood, -2.5 + dx * (shed / 2 - 0.18), 0, -2.3);
  b.gable(shed + 0.4, 2.03, 0.65, b.t === 2 ? m.tile : m.thatch, -2.5, 1.65, -3.1, 0.24);
  b.box(2.5, 0.44, 0.67, m.wood, 2.51, 0, -3.73);
  b.box(2.27, 0.08, 0.44, m.hay, 2.51, 0.38, -3.73);
};
function nativeStable(b: B) {
  const m = M(), art = landmarkMats();
  const width = 7.2, depth = 5.3, front = depth / 2, high = 2.81, foot = .139;
  b.box(width + .30, .208, depth + .246, m.darkstone, 0, -.076, 0);
  b.box(width, .062, depth, m.cobble, 0, foot - .055, 0);
  b.rearWall(width, high, .233, m.mud, 0, foot, -front + .073);
  for (const sign of [-1, 1]) {
    const side = sign * width * .50, opening = .83;
    for (const z of [-1, 1]) {
      const length = front - .087 - opening / 2;
      b.box(.227, high, length, m.mud, side, foot, z * (length + opening) / 2);
    }
    b.box(.227, 1.084, opening, m.mud, side, foot, 0);
    b.box(.227, high - 1.967, opening, m.mud, side, foot + 1.967, 0);
    b.window(side - sign * .033, foot + 1.537, 0, sign * Math.PI / 2, .768, .841);
    for (const z of [-front, -1.02, .97, front]) b.box(.186, high + .083, .196, m.darkwood, side, foot, z);
    b.box(.194, .169, depth, m.darkwood, side, foot + high - .117, 0);
    b.box(.202, .136, depth, m.darkwood, side, foot + .274, 0);
  }
  for (const x of [-3.48, -1.23, 1.23, 3.48]) {
    b.rubble(x, .042, front - .032, .427, .23, .462, 738 + x);
    b.box(.233, high - .129, .253, m.darkwood, x, .211, front - .033);
    const direction = x < 0 ? 1 : -1;
    b.brace(x, high -.573, x + .426 * direction, high -.013, front -.026, .116, m.wood);
  }
  b.box(width + .207, .208, .279, m.darkwood, 0, foot + high - .116, front - .036);
  b.pitchedCover(width, depth, 1.84, 0, foot + high, 0, .45, 'tile', m.mud);
  b.box(2.42, .088, .586, art.gravel, 0, .012, front + .289);
  for (let i = 0; i < 7; i++) b.rubble(-1.111 + i * .378, -.041, front + .418, .359, .13, .452, 718 + i);
  for (const sign of [-1, 1]) {
    const x = sign * 2.34, stallW = 1.998;
    for (let i = 0; i < 13; i++) b.box(.143, .964, .119, i % 4 === 1 ? m.darkwood : m.wood,
      x - stallW / 2 + i * .153 + .079, foot, front - .037);
    for (const y of [.272, .788]) b.box(stallW + .069, .124, .103, m.darkwood, x, y, front + .030);
    b.brace(x - .904, .241, x + .904, .996, front + .095, .103, m.wood);
    b.box(.342, .061, .041, m.iron, x + sign * .66, .772, front + .108);
    for (const z of [-front + .29, -.784, .835, front -.282]) {
      b.box(.149, 1.181, .159, m.darkwood, sign * 1.217, foot, z);
    }
    for (const y of [.378, .822]) b.box(.113, .264, depth - .485, m.wood, sign * 1.211, y, 0);
    const feedingZ = -1.845;
    b.box(1.62, .104, .625, m.wood, x, foot + .205, feedingZ);
    for (const dz of [-.307, .307]) b.box(1.68, .354, .079, m.wood, x, foot + .264, feedingZ + dz);
    for (const dx of [-.796, .796]) b.box(.078, .354, .579, m.darkwood, x + dx, foot + .264, feedingZ);
    b.box(1.462, .093, .482, m.hay, x, foot + .345, feedingZ);
    for (let i = 0; i < 10; i++) {
      b.box(.192 + .041 * (i % 3), .018, .029, m.straw,
        x + .671 * Math.sin(i * 9.79), .153, -.50 + .371 * Math.cos(i * 5.72), i * .914);
    }
    const pet = sign > 0 ? .844 : .921;
    b.cyl(.224, .198, .415, m.wood, x + sign * .839, .016, front + pet, 15);
    b.cyl(.234, .228, .045, m.iron, x + sign * .839, .390, front + pet, 15);
    b.pavedDisc(.196, .017, art.basin, x + sign * .839, .442, front + pet, 18);
  }
}

const stable: Model = b => {
  if (b.nativeParts) { nativeStable(b); return; }
  const m = M(), width = 7.2, depth = 5.3, top = 2.75;
  b.box(width, 0.16, depth, m.stone, 0, 0, 0);
  b.box(width, top, 0.22, m.timber, 0, 0, -depth / 2);
  for (const x of [-3.5, 3.5]) b.box(0.22, top, depth, m.timber, x, 0, 0);
  for (const x of [-3.5, -1.25, 1.25, 3.5]) b.box(0.24, top, 0.24, m.darkwood, x, 0, depth / 2);
  b.box(width, 0.25, 0.26, m.darkwood, 0, top - 0.25, depth / 2);
  b.gable(width, depth, 1.8, m.tile, 0, top, 0, 0.48);
  for (const x of [-2.32, 2.32]) {
    b.box(1.94, 1.06, 0.15, m.wood, x, 0.16, depth / 2);
    b.box(1.55, 0.56, 0.63, m.darkwood, x, 0.16, -1.8);
    b.box(1.31, 0.1, 0.48, m.hay, x, 0.65, -1.8);
    b.box(0.96, 0.36, 1.35, m.hay, x, 0.15, -0.45);
  }
};
/** Where the little halls of the other cities stand inside the embassy's wall, from the front outwards (x, z): four down each side of the courtyard, their doors to the middle. */
export const EMBASSY_HALL_SLOTS: [number, number][] = [[-12, 2.2], [12, 2.2], [-12, 6.6], [12, 6.6], [-12, -2.2], [12, -2.2], [-12, -6.6], [12, -6.6]];
/** The embassy: a very large walled rectangle in the manner of a castle (32 x 36). Across the back stand the keep's buildings: a granary, a chapel, the great hall with its porch and door, an armoury
 *  and a blacksmith. The courtyard in front has a gravel way from the gate to the hall, a garden either side of it and a well to one side. Down each side stands a row of little halls, one for every
 *  other city with that city's own flag on its roof (up to eight). By the gate stand two guard houses, with the archery range on one side and the dungeon on the other. Every building has its own
 *  plot, so nothing overlaps. Upgrades raise the walls, make the roofs slate and gild the great hall's dome. */
const embassy: Model = b => {
  const m = M(), t = b.t, X = 16, ZB = -18, ZF = 18, wh = 1.7 + 0.3 * t, roof = t >= 2 ? m.slate : m.tile;
  const art = landmarkMats();
  const lawn = groundMaterial(0x6f8a45), hedge = new THREE.MeshStandardMaterial({ color: 0x2f5a2f, roughness: 0.95 });
  const bloom = [0xe04a5a, 0xf2c14e, 0xf0f0f0, 0xd070d0], sack = new THREE.MeshStandardMaterial({ color: 0xcdb98a, roughness: 1 });
  b.box(2 * X + 1.4, 0.2, ZF - ZB + 1.4, lawn, 0, 0, 0);   // the ground of the compound: its top is at 0.2, and everything flat on it starts there
  // the wall: a back and two sides, and a front with the gate between two towers
  b.box(2 * X, wh, 0.6, m.stone, 0, 0, ZB); for (const sx of [-1, 1]) b.box(0.6, wh, ZF - ZB, m.stone, sx * X, 0, 0);
  for (const sx of [-1, 1]) b.box(X - 2.9, wh, 0.6, m.stone, sx * (X + 2.9) / 2, 0, ZF);
  for (const sx of [-1, 1]) for (const z of [ZB, ZF]) { b.cyl(1.4, 1.55, wh + 2.4, m.stone, sx * X, 0, z, 14); b.cone(1.7, 1.8, m.slate, sx * X, wh + 2.4, z, 14); }
  for (const sx of [-1, 1]) { b.cyl(1.0, 1.15, wh + 2.0, m.stone, sx * 1.9, 0, ZF, 12); b.cone(1.3, 1.5, m.slate, sx * 1.9, wh + 2.0, ZF, 12); }
  if (b.nativeParts) {
    const spring = wh + .183;
    b.archSpandrel(0, spring, ZF, .904, 2.43, 1.112, .683, m.stone);
    b.arcadeArch(0, spring, ZF + .333, .874, .426, art.limestone);
    b.box(2.51, .124, .824, m.darkstone, 0, spring + 1.09, ZF);
    for (const sign of [-1, 1]) for (let i = 0; i < 7; i++) {
      b.rubble(sign * 1.102, i * spring / 7, ZF + .241, .319 + .044 * (i % 2), spring / 7, .428, 626 + sign + i);
    }
  } else b.box(2.8, 0.35, 0.6, m.darkwood, 0, wh + 1.2, ZF);
  // the keep, across the back (each building 4.6 wide, 5.5 deep, 0.6 apart)
  const hz = -13.2, D = 5.5, Y = 0.2;
  const block = (x: number, w: number, h: number, wall: THREE.Material, rf: THREE.Material, rise = 1.7) => { b.box(w, h, D, wall, x, Y, hz); b.gable(w, D, rise, rf, x, Y + h, hz, 0.35); };
  // granary: timber, thatched, with sacks stacked at its door
  block(-11.8, 4.6, 2.8, m.wood, m.thatch); b.box(1.2, 1.7, 0.1, m.door, -11.8, Y, hz + D / 2 + 0.03);
  for (let k = 0; k < 4; k++) b.box(0.6, 0.45, 0.5, sack, -12.8 + k * 0.7, Y, hz + D / 2 + 0.6);
  // chapel: a stone nave with a bell tower and a cross
  block(-6.6, 4.6, 3.0, m.stone, m.slate); b.box(0.9, 1.7, 0.1, m.door, -6.6, Y, hz + D / 2 + 0.03);
  b.box(1.3, 3.0, 1.3, m.stone, -8.0, Y, hz - 1.4); b.box(1.3, 1.3, 1.3, m.stone, -8.0, Y + 3.0, hz - 1.4);
  b.pyramid(1.7, 1.7, 1.5, m.slate, -8.0, Y + 4.3, hz - 1.4); b.box(0.1, 0.7, 0.1, m.gold, -8.0, Y + 5.8, hz - 1.4); b.box(0.45, 0.1, 0.1, m.gold, -8.0, Y + 6.3, hz - 1.4);
  // the great hall, with its porch and the door that the road from the door leaves by
  const hallFace = hz + D / 2;
  if (b.nativeParts) {
    const wall = t >= 2 ? m.stone : m.plaster;
    const windows = [-2.64, -1.60, 1.60, 2.64];
    b.box(7.18, .171, D + .194, m.darkstone, 0, Y - .121, hz);
    b.box(7.0, 4.0, .246, wall, 0, Y, hz - D / 2 + .071);
    for (const sign of [-1, 1]) b.box(.227, 4.0, D - .203, wall, sign * 3.47, Y, hz);
    b.piercedWall(7, 4, .254, wall, 0, Y, hallFace - .107,
      [[0, 0, 1.298, 2.224], ...windows.map(x => [x, 1.322, .747, 1.37] as const)]);
    for (const x of windows) {
      b.window(x, Y + 2.037, hallFace - .039, 0, .719, 1.297);
      if (t <= 1) b.shutters(x, Y + 2.037, hallFace + .057, m.shutterBlue, 0, .499);
      else b.arcadeArch(x, Y + 2.498, hallFace + .109, .380, .213, art.limestone);
    }
    b.pitchedCover(7.02, D, 2.0, 0, Y + 4.0, hz, .392, t >= 2 ? 'shingle' : 'tile', wall);
    const porchZ = hallFace + 1.12, spring = Y + 2.084, arch = .803;
    for (const sign of [-1, 1]) {
      b.box(.367, .137, .361, art.limestone, sign * 1.015, Y + .025, porchZ);
      b.cyl(.131, .168, 1.701, art.limestone, sign * 1.015, Y + .176, porchZ, 18);
      b.box(.324, .114, .324, art.limestone, sign * 1.015, spring - .097, porchZ);
      b.box(.178, 2.42, 1.15, wall, sign * 1.256, Y, hallFace + .517);
    }
    b.arcadeArch(0, spring, porchZ, arch, .226, art.limestone);
    b.archSpandrel(0, spring, porchZ - .078, arch + .052, 2.58, arch + .175, .201, wall);
    b.box(2.68, .132, 1.419, art.limestone, 0, spring + arch + .151, hallFace + .732);
    b.pitchedCover(2.515, 1.36, .558, 0, spring + arch + .28, hallFace + .742, .221,
      t >= 2 ? 'shingle' : 'tile');
  } else {
    b.box(7.0, 4.0, D, m.plaster, 0, Y, hz);
    b.gable(7.0, D, 2.0, roof, 0, Y + 4.0, hz, 0.45);
    b.box(2.6, 2.6, 1.5, m.plaster, 0, Y, hz + D / 2 + 0.6);
    b.gable(2.6, 1.5, 0.9, roof, 0, Y + 2.6, hz + D / 2 + 0.6, 0.3);
    for (const x of [-2.6, -1.6, 1.6, 2.6]) b.box(0.6, 0.9, 0.06, m.glass, x, Y + 1.8, hz + D / 2 + 0.04);
  }
  for (const x of [-3.5, 3.5]) { b.box(0.3, 4.0, 0.3, m.darkwood, x, Y, hz + D / 2); b.box(0.3, 4.0, 0.3, m.darkwood, x, Y, hz - D / 2); }
  b.box(1.1, 1.9, 0.12, m.door, 0, Y, hz + D / 2 + 1.38);
  if (t >= 3) {
    b.cyl(1.4, 1.5, 0.8, m.stone, 0, Y + 6.0, hz, 14);
    if (b.nativeParts) b.dome(1.29, m.copper, 0, Y + 6.74, hz, .931);
    else b.sphere(1.1, m.gold, 0, Y + 6.9, hz);
  }
  b.flag(0, t >= 3 ? Y + 7.95 : Y + 6.0, hz, 2.4, 1.4);   // (on the middle of the roof, on top of the orb from the top tier: it used to stand behind it)
  // armoury: stone, with racks of spears and shields at the door
  block(6.6, 4.6, 3.0, m.stone, m.slate); b.box(1.2, 1.7, 0.1, m.door, 6.6, Y, hz + D / 2 + 0.03);
  for (const dx of [-1.6, 1.6]) { for (const k of [-0.4, 0, 0.4]) b.cyl(0.03, 0.03, 1.8, m.iron, 6.6 + dx + k, Y, hz + D / 2 + 0.7, 5); b.box(1.0, 0.12, 0.12, m.darkwood, 6.6 + dx, Y + 1.1, hz + D / 2 + 0.7); }
  for (const dx of [-0.9, 0.9]) b.box(0.5, 0.6, 0.08, new THREE.MeshStandardMaterial({ color: 0x9b2c22, roughness: 0.8 }), 6.6 + dx, Y + 1.6, hz + D / 2 + 0.06);
  // blacksmith: timber, with a chimney, a glowing forge and an anvil
  block(11.8, 4.6, 2.8, m.wood, m.tile); b.chimney(13.3, Y + 2.3, hz - 1.4, 2.2, m.stone); b.box(1.2, 1.7, 0.1, m.door, 11.8, Y, hz + D / 2 + 0.03);
  b.box(1.0, 0.8, 0.8, m.stone, 10.6, Y, hz + D / 2 + 0.7); b.box(0.7, 0.1, 0.5, m.glow, 10.6, Y + 0.8, hz + D / 2 + 0.7);
  b.box(0.4, 0.5, 0.4, m.darkwood, 12.8, Y, hz + D / 2 + 0.7); b.box(0.8, 0.2, 0.4, m.iron, 12.8, Y + 0.5, hz + D / 2 + 0.7);
  // the courtyard: a gravel way from the gate to the great hall (x -1..1), with a garden either side (x 2..7.5, z -7.5..1.5)
  const way0 = hz + D / 2 + 1.5, way1 = ZF - 0.6;
  b.box(2.0, 0.06, way1 - way0, m.stone, 0, Y, (way0 + way1) / 2);
  for (const sx of [-1, 1]) b.box(0.18, 0.1, way1 - way0, m.darkstone, sx * 1.09, Y, (way0 + way1) / 2);   // (the cobbled way, edged in dark stone)
  for (const sx of [-1, 1]) {
    const gx = sx * 4.75, gz = -3.0;
    b.box(5.5, 0.12, 9.0, m.earth, gx, Y, gz);
    b.box(5.5, 0.45, 0.25, hedge, gx, Y, gz - 4.5); b.box(5.5, 0.45, 0.25, hedge, gx, Y, gz + 4.5); b.box(0.25, 0.45, 9.0, hedge, sx * 2.0, Y, gz); b.box(0.25, 0.45, 9.0, hedge, sx * 7.5, Y, gz);
    if (b.nativeParts) for (let r = 0; r < 8; r++) for (let c = 0; c < 5; c++) {
      b.underplant(gx - 1.94 + c * .98 + .083 * Math.sin(c + r * 6.75), Y + .12,
        gz - 3.59 + r * 1.02 + .11 * Math.sin(r * 6.8 + c), .296 + .042 * ((r + c) % 4),
        .235 + .066 * (r % 4), 844 + r * 11 + c * 7 + sx, bloom[(r + c + (sx > 0 ? 1 : 0)) % 4]);
    } else for (let r = 0; r < 4; r++) for (let c = 0; c < 4; c++) b.sphere(0.13, new THREE.MeshStandardMaterial({ color: bloom[(r + c + (sx > 0 ? 1 : 0)) % 4] }), gx - 1.9 + c * 1.25, Y + 0.4, gz - 3.0 + r * 2.0);
  }
  // the well, to one side of the way, on a paved ring
  b.cyl(2.0, 2.0, 0.06, m.stone, -5.0, Y, 6.5, 20); b.cyl(0.9, 1.0, 0.8, m.stone, -5.0, Y + 0.06, 6.5, 14);
  for (const dx of [-0.7, 0.7]) b.cyl(0.08, 0.08, 1.6, m.darkwood, -5.0 + dx, Y + 0.86, 6.5, 6);
  b.box(2.0, 0.1, 0.5, m.darkwood, -5.0, Y + 2.46, 6.5); b.pyramid(2.2, 1.2, 0.7, m.tile, -5.0, Y + 2.56, 6.5);
  b.cyl(0.12, 0.2, 1.4, m.darkwood, 5.0, Y, 6.5, 8); b.box(0.4, 0.4, 0.4, m.glow, 5.0, Y + 1.4, 6.5);   // a lantern post on the other side
  // a little hall for each other city, with that city's flag on its roof (3.6 x 3.0, in the columns x = -12 and 12)
  b.foreign.slice(0, EMBASSY_HALL_SLOTS.length).forEach((f, i) => {
    const [x, z] = EMBASSY_HALL_SLOTS[i], inward = x < 0 ? 1 : -1;
    b.box(3.6, 1.8, 3.0, m.plaster, x, Y, z); b.gable(3.6, 3.0, 1.0, m.tile, x, Y + 1.8, z, 0.2); b.box(0.06, 1.2, 0.8, m.door, x + inward * 1.83, Y, z);
    b.flagOf(f, x, Y + 2.0, z, 1.7, 1.0);
  });
  // by the gate: a guard house either side (x 2.8..5.6, z 12.4..15.6)
  for (const sx of [-1, 1]) { b.box(2.8, 2.2, 3.2, m.plaster, sx * 4.2, Y, 14); b.gable(2.8, 3.2, 1.0, roof, sx * 4.2, Y + 2.2, 14, 0.25); b.box(0.7, 1.4, 0.06, m.door, sx * 4.2, Y, 15.63); }
  // the archery range (left of the gate, x -13.8..-7.4, z 11.5..16.4): a fenced lane with three targets and a shed
  {
    const cx = -10.6, cz = 13.95, w = 6.4, d = 4.9, paper = new THREE.MeshStandardMaterial({ color: 0xd9c9a0, roughness: 0.9 }), red = new THREE.MeshStandardMaterial({ color: 0xb02a2a, roughness: 0.9 });
    for (const dz of [-d / 2, d / 2]) b.box(w, 0.7, 0.12, m.wood, cx, Y, cz + dz);
    for (const dx of [-w / 2, w / 2]) b.box(0.12, 0.7, d, m.wood, cx + dx, Y, cz);
    for (const dx of [-2.0, 0, 2.0]) {
      b.box(0.16, 1.4, 0.16, m.darkwood, cx + dx, Y, cz - 1.8);
      b.cyl(0.55, 0.55, 0.1, paper, cx + dx, Y + 0.95, cz - 1.7, 16).rotation.x = Math.PI / 2;
      b.cyl(0.2, 0.2, 0.12, red, cx + dx, Y + 0.95, cz - 1.62, 12).rotation.x = Math.PI / 2;
    }
    b.box(1.6, 1.6, 1.2, m.wood, cx + 2.3, Y, cz + 1.4); b.gable(1.6, 1.2, 0.6, m.thatch, cx + 2.3, Y + 1.6, cz + 1.4, 0.2);
  }
  // the dungeon (right of the gate, x 7.4..13.8, z 11.5..16.4): low dark stone with barred slits and a heavy door
  {
    const cx = 10.6, cz = 13.95;
    b.box(6.4, 2.3, 4.9, m.darkstone, cx, Y, cz); for (let k = 0; k < 6; k++) for (const sz of [-1, 1]) b.box(0.6, 0.5, 0.4, m.darkstone, cx - 3.2 + (k + 0.5) * (6.4 / 6), Y + 2.3, cz + sz * 2.25);   // (battlements round the roof edge)
    for (const dx of [-2.2, -0.7, 0.7, 2.2]) b.box(0.4, 0.6, 0.06, m.iron, cx + dx, Y + 1.3, cz + 2.47);
    b.box(1.3, 1.7, 0.1, m.door, cx, Y, cz + 2.47);
    for (const k of [-0.4, 0, 0.4]) b.box(0.06, 0.5, 0.06, m.iron, cx + k, Y + 1.7, cz + 2.55);
  }
  // the guest house, where envoys stay (x 5.6..8.8, z 5.0..8.2): a two-storey timber house with a gabled roof, a chimney and lit windows
  {
    const cx = 7.2, cz = 6.6;
    b.box(3.2, 2.0, 3.2, m.plaster, cx, Y, cz); b.box(3.3, 1.8, 3.3, m.wood, cx, Y + 2.0, cz); b.gable(3.3, 3.3, 1.3, roof, cx, Y + 3.8, cz, 0.3);
    b.box(0.9, 1.5, 0.06, m.door, cx - 1.0, Y, cz + 1.63); for (const dx of [0.2, 1.1]) b.box(0.5, 0.6, 0.06, m.glow, cx + dx, Y + 1.0, cz + 1.63);
    for (const dx of [-0.9, 0, 0.9]) b.box(0.5, 0.6, 0.06, m.glow, cx + dx, Y + 2.7, cz + 1.68);
    b.chimney(cx + 1.2, Y + 3.2, cz - 0.9, 1.8, m.stone);
  }
  // the scriptorium, where the treaties are written (x -9.6..-7.2, z 8.8..11.2): a small stone house with a tall window, a lectern and a lamp
  {
    const cx = -8.4, cz = 10.0;
    b.box(2.4, 2.2, 2.4, m.stone, cx, Y, cz); b.gable(2.4, 2.4, 1.0, m.slate, cx, Y + 2.2, cz, 0.25);
    b.box(0.7, 1.5, 0.06, m.door, cx, Y, cz + 1.23); for (const dx of [-0.8, 0.8]) b.box(0.4, 0.9, 0.06, m.glow, cx + dx, Y + 1.0, cz + 1.23);
    b.box(0.1, 0.9, 0.1, m.darkwood, cx + 1.6, Y, cz + 0.9); b.box(0.6, 0.1, 0.45, m.darkwood, cx + 1.6, Y + 0.9, cz + 0.9);
  }
  // the treasury (x 6.0..8.8, z 8.7..11.1): a squat stone vault with an iron door and a gilded roof
  {
    const cx = 7.4, cz = 9.9;
    b.box(2.8, 2.0, 2.4, m.darkstone, cx, Y, cz); b.pyramid(3.0, 2.6, 1.0, m.gold, cx, Y + 2.0, cz); b.box(0.9, 1.4, 0.08, m.iron, cx, Y, cz + 1.23);
    for (const dx of [-0.9, 0.9]) b.box(0.18, 1.0, 0.18, m.stone, cx + dx, Y, cz + 1.3);
  }
  // cypress trees down the two strips between the gardens and the little halls
  for (const sx of [-1, 1]) for (const z of [-6, -2, 2]) {
    if (b.nativeParts) b.yew(sx * 8.9, z, 702 + z + sx, 1.16);
    else {
      b.cyl(0.14, 0.2, 0.9, m.log, sx * 8.9, Y, z, 6);
      b.cone(0.75, 3.0, hedge, sx * 8.9, Y + 0.7, z, 8);
    }
  }
  // lamp posts along the cobbled way, just off it
  for (const sx of [-1, 1]) for (const z of [-6, -1, 4, 9]) { b.cyl(0.07, 0.09, 1.6, m.iron, sx * 1.5, Y, z, 6); b.box(0.3, 0.32, 0.3, m.glow, sx * 1.5, Y + 1.6, z); }
  // the steps up to the great hall's porch
  b.box(2.8, 0.2, 0.9, m.stone, 0, Y, hz + D / 2 + 1.95); b.box(2.4, 0.2, 0.6, m.stone, 0, Y + 0.2, hz + D / 2 + 1.85);
  // the guards at the front gate: a spearman with a shield either side of it, outside the wall, and another pair inside, all facing out
  if (!b.nativeParts) {
    const tabard = new THREE.MeshStandardMaterial({ color: b.banner, roughness: 0.8 }), skin = new THREE.MeshStandardMaterial({ color: 0xd9a77e, roughness: 0.9 });
    const guard = (gx: number, gz: number, y0: number) => {
      for (const dx of [-0.11, 0.11]) b.cyl(0.09, 0.1, 0.8, m.darkwood, gx + dx, y0, gz, 6);
      b.cyl(0.24, 0.2, 0.75, tabard, gx, y0 + 0.8, gz, 8); b.sphere(0.16, skin, gx, y0 + 1.72, gz); b.cyl(0.18, 0.2, 0.2, m.iron, gx, y0 + 1.78, gz, 8); b.cone(0.18, 0.2, m.iron, gx, y0 + 1.97, gz, 8);
      b.cyl(0.025, 0.025, 2.3, m.darkwood, gx + 0.34, y0, gz + 0.05, 5); b.cone(0.05, 0.22, m.iron, gx + 0.34, y0 + 2.3, gz + 0.05, 5);   // the spear
      b.box(0.1, 0.62, 0.42, m.iron, gx - 0.3, y0 + 0.85, gz + 0.1);                                                                     // the shield
    };
    for (const sx of [-1, 1]) { guard(sx * 3.7, ZF + 1.0, 0); guard(sx * 3.3, ZF - 1.2, Y); }
  }
  // the gate: its two doors thrown open, and a banner on each tower
  for (const sx of [-1, 1]) b.box(0.15, wh + 1.1, 1.0, m.darkwood, sx * 0.95, 0, ZF - 0.75);
  for (const sx of [-1, 1]) b.flag(sx * 1.9, wh + 2.0 + 1.3, ZF, 1.8, 1.0);
  // battlements along the wall (a merlon every 1.6) and, from the second tier, a flag on every corner tower
  for (let x = -X + 1.6; x < X - 1.0; x += 1.6) { b.box(1.0, 0.9, 0.5, m.stone, x, wh, ZB); if (Math.abs(x) > 3.1) b.box(1.0, 0.9, 0.5, m.stone, x, wh, ZF); }
  for (let z = ZB + 1.6; z < ZF - 1.0; z += 1.6) for (const sx of [-1, 1]) b.box(0.5, 0.9, 1.0, m.stone, sx * X, wh, z);
  if (t >= 2) for (const sx of [-1, 1]) for (const z of [ZB, ZF]) b.flag(sx * X, wh + 2.4 + 1.5, z, 1.8, 1.0);
};
const roadPiece: Model = b => { b.box(2.2, 0.12, 2.2, M().mud, 0, 0.02, 0); };

const bridgeGhost: Model = b => {
  const m = M();
  if (b.nativeParts) {
    const art = landmarkMats(), stone = b.t >= 2;
    const span = { length: 10, tier: b.t, options: 0, hA: 0, hB: 0, bed: () => -1.2 };
    for (const part of planSpan(span)) {
      const { s, t, y, ls, lt, lh, pitch } = part;
      const deck = deckHeight(span, s), trim = y > deck + .61;
      const mat = stone
        ? trim || lh === .32 ? art.limestone : y < deck - .4 ? m.darkstone : m.stone
        : y > deck + .90 || lh === .14 ? m.wood : m.darkwood;
      b.box(ls, lh, lt, mat, s, y - lh / 2, t).rotation.z = pitch;
    }
    return;
  }
  for (let s = -4.75; s <= 4.75; s += 0.5) b.box(0.46, 0.14, 2.4, m.wood, s, 0.55, 0);
  for (const side of [-1, 1]) for (let s = -4.8; s <= 4.81; s += 2.4) b.box(0.2, 1.1, 0.2, m.darkwood, s, 0.5, side * 1.1);
};

// Infirmary: a long ward with a gabled roof, a herb bed and a red cross over the door.
function nativeInfirmary(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const length = 6 + 1.4 * tier, depth = 3.4 + .5 * tier, height = 2.4 + .5 * tier;
  const base = .21, front = depth / 2, annex = -length * .25;
  const wall = tier >= 2 ? m.stone : tier === 1 ? m.plaster : m.wood;
  const finish = tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle';
  const doorX = .598, sill = .882, windowH = .975 + .106 * tier;
  const windows = [-.392, -.248, -.105, .256, .390].map(offset => offset * length)
    .filter(x => Math.abs(x - doorX) > 1.03);
  b.box(length + .25, .284, depth + .306, m.darkstone, 0, -.076, 0);
  b.box(length, .063, depth, m.cobble, 0, base - .048, 0);
  b.rearWall(length, height, .195, wall, 0, base, -front + .078);
  for (const sign of [-1, 1]) {
    const side = sign * length * .50, wing = front - .344, gap = .62;
    for (const z of [-1, 1]) b.box(.227, height, wing, wall, side, base, z * (wing + gap) * .50);
    b.box(.227, sill, gap, wall, side, base, 0);
    b.box(.227, height - sill - windowH, gap, wall, side, base + sill + windowH, 0);
    b.window(side - sign * .059, base + sill + .50 * windowH, 0, sign * Math.PI / 2, .589, windowH * .962);
    b.box(.338, .095, .803, art.limestone, side + sign * .059, base + sill -.093, 0);
  }
  b.piercedWall(length, height, .213, wall, 0, base, front - .066, [
    [doorX, 0, 1.085, 1.778 + .098 * tier],
    ...windows.map(x => [x, sill, .66, windowH] as const),
  ]);
  b.box(1.075, 1.778 + .098 * tier, .127, m.door, doorX, base, front + .036);
  b.box(1.375, .102, .374, m.stone, doorX, .041, front + .169);
  for (const x of windows) {
    b.window(x, base + sill + windowH * .50, front - .031, 0, .62, windowH * .953);
    if (tier > 0) b.shutters(x, base + sill + .55 * windowH, front + .077, m.shutter, 0, .433);
  }
  for (const x of [-length * .494, -.4, 1.77, length * .50]) {
    b.box(.132, height + .064, .165, m.darkwood, x, base - .028, front + .033);
  }
  b.pitchedCover(length + .097, depth, 1.50 + .39 * tier, 0, base + height, 0, .43, finish, wall);
  const wingWidth = depth * .81, wingZ = front + .71, wingHeight = height * .821;
  for (const x of [annex - wingWidth / 2, annex + wingWidth / 2]) {
    b.box(.169, wingHeight, 1.79, wall, x, base, wingZ);
  }
  const wingFace = wingZ + .878, wingWindow = [.0, .933, .679, 1.05 + .12 * tier] as const;
  b.piercedWall(wingWidth, wingHeight, .179, wall, annex, base, wingFace, [wingWindow]);
  b.window(annex, base + wingWindow[1] + wingWindow[3] * .50, wingFace + .023, 0, .626, wingWindow[3]);
  b.box(wingWidth + .198, .206, 1.805, m.darkstone, annex, -.021, wingZ);
  b.pitchedCover(1.77, wingWidth, .94 + .241 * tier, annex, base + wingHeight, wingZ, .29, finish, wall, true);

  const courtyardW = length * .50, porchX = length * .255, porchFront = front + 1.20;
  const canopy = tier >= 2 ? .845 : .275;
  const pierInterval = courtyardW / 3, porchBase = base + 1.95 + .185 * tier;
  const radius = pierInterval * .366;
  const top = porchBase + (tier >= 2 ? radius + .176 : .217);
  b.box(courtyardW + .108, .104, 1.53, m.cobble, porchX, .062, front + .635);
  for (let i = 0; i < 4; i++) {
    const x = porchX + (i - 1.5) * pierInterval;
    b.box(.305, .141, .35, art.limestone, x, .139, porchFront);
    if (tier >= 2) {
      b.cyl(.116, .144, porchBase - .301, art.limestone, x, .281, porchFront, 16);
      b.box(.271, .115, .291, art.limestone, x, porchBase - .099, porchFront);
      if (i < 3) {
        b.archSpandrel(x + pierInterval / 2, porchBase, porchFront, radius + .046, pierInterval,
          top - porchBase, .198, wall);
        b.arcadeArch(x + pierInterval / 2, porchBase, porchFront + .055, radius, .234, art.limestone);
      }
    } else {
      b.box(.151, top - .288, .148, m.darkwood, x, .279, porchFront);
      const direction = i > 1 ? -1 : 1;
      b.brace(x, top -.542, x + direction * .30, top - .110, porchFront, .106, m.wood);
    }
  }
  b.box(courtyardW + .211, .136, .208, tier >= 2 ? art.limestone : m.darkwood,
    porchX, top - .022, porchFront);
  const slope = b.box(courtyardW + .231, .092, 1.613, tier === 0 ? m.thatch : tier === 1 ? m.tile : m.slate,
    porchX, top + .225 * (1 + canopy), front + .625);
  slope.rotation.x = .258 + .05 * tier;
  const symbol = m.shutterRed;
  b.box(.493, .452, .061, art.limestone, doorX, base + 2.015 + .10 * tier, front + .097);
  b.box(.097, .284, .020, symbol, doorX, base + 2.105 + .10 * tier, front + .137);
  b.box(.292, .087, .020, symbol, doorX, base + 2.208 + .10 * tier, front + .138);
  const herbX = length * .363, herbZ = front + 2.099;
  b.box(1.6, .139, .752, art.soil, herbX, .027, herbZ);
  for (const dz of [-.365, .365]) b.box(1.687, .145, .099, art.limestone, herbX, .021, herbZ + dz);
  for (const dx of [-.78, .78]) b.box(.093, .146, .762, art.limestone, herbX + dx, .021, herbZ);
  for (let i = 0; i < 8; i++) b.underplant(herbX -.579 + .389 * (i % 4), .159,
    herbZ -.174 + .302 * Math.floor(i / 4), .181, .205 + .05 * (i % 3), 429 + i, 0xaa9ab7);
  if (tier >= 2) stoneBasin(b, length * .54 + .485, .021, -.508, .692, false);
  b.furnish(() => {
    for (let i = 0; i < 3 + tier; i++) {
      const x = -length / 2 + .682 + i * (length - 1.36) / (2 + tier);
      b.table(x, -front + .943, .623, 1.48, .279);
      b.box(.559, .153, 1.381, m.dove, x, .354, -front + .952);
      b.box(.541, .065, .91, m.canvas[i % 4], x, .491, -front + 1.112);
      b.box(.479, .084, .274, m.dove, x, .488, -front + .435);
    }
  });
  if (tier > 0) b.chimney(length * .27, base + height + 1.112, -.78, 1.14, m.stone);
  b.tileSurface(m.stone, 1.45, 1.69);
}

const hospital: Model = b => {
  if (b.nativeParts) { nativeInfirmary(b); return; }
  const t = b.t, m = M(), wm = t === 0 ? m.wood : t === 1 ? m.plaster : m.stone, rm = t >= 2 ? m.slate : t === 1 ? m.tile : m.thatch;
  const len = 6 + t * 1.4, dep = 3.4 + t * 0.5, h = 2.4 + t * 0.5;
  b.box(len, h, dep, wm, 0, 0, 0); b.gable(len, dep, 1.5 + t * 0.4, rm, 0, h, 0, 0.5);
  b.box(dep, h, 2.6, wm, -len / 4, 0, dep / 2 + 1.0); b.gable(dep, 2.6, 1.2, rm, -len / 4, h, dep / 2 + 1.0, 0.4);
  b.box(1.0, 1.7, 0.1, m.darkwood, 0.6, 0, dep / 2 + 0.05);
  const red = new THREE.MeshStandardMaterial({ color: 0xb02a2a, roughness: 0.8 });
  b.box(0.2, 0.8, 0.06, red, 0.6, h - 0.1, dep / 2 + 0.1); b.box(0.8, 0.2, 0.06, red, 0.6, h + 0.2, dep / 2 + 0.1);
  for (let i = 0; i < 3; i++) b.box(0.6, 0.6, 0.06, m.glass, -len / 2 + 1.0 + i * 1.1, 1.0, dep / 2 + 0.04);
  const bed = new THREE.MeshStandardMaterial({ color: 0x4f8a2f, roughness: 0.9 });
  for (let i = 0; i < 3; i++) { b.box(1.8, 0.25, 0.7, m.earth, len / 2 - 0.2, 0, -1.2 + i * 1.0); b.sphere(0.25, bed, len / 2 - 0.2, 0.45, -1.2 + i * 1.0); }
  if (t >= 2) b.cyl(0.9, 1.0, 0.6, m.stone, len / 2 + 1.4, 0, -1.4, 12);
};
// Graveyard: a low wall round rows of headstones and crosses, a lych-gate and yew trees.
function nativeGraveyard(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const radius = 4.2 + tier * .80, gap = 1.99;
  b.box(radius * 2.014, .047, radius * 2.018, pastureGrass, 0, -.042, 0);
  b.box(.952, .028, radius * 2 - .177, art.gravel, .029, .005, -.075);
  for (const z of [-radius * .477, radius * .414]) {
    b.box(radius * 1.732, .030, .509, art.gravel, 0, .004, z);
  }
  const wall = (x: number, z: number, run: number, turn: number, seed: number) => {
    if (tier === 0) {
      const count = Math.ceil(run / .469);
      for (let i = 0; i <= count; i++) {
        const offset = (i / count - .50) * run;
        const px = x + offset * Math.cos(turn), pz = z + offset * Math.sin(turn);
        const height = .57 + .079 * Math.sin(i * 16.91 + seed);
        b.box(.092, height, .10, m.darkwood, px, -.061, pz, turn);
        b.box(.324, .079, .123, m.wood, px, .278, pz, turn);
      }
      b.box(run + .083, .091, .124, m.darkwood, x, .433, z, turn);
      return;
    }
    b.box(run, .479, .313, m.stone, x, -.052, z, turn);
    const stones = Math.ceil(run / (b.nativeParts?.level === 0 ? .482 : .73));
    for (let i = 0; i < stones; i++) {
      const offset = ((i + .50) / stones - .50) * run;
      const px = x + offset * Math.cos(turn), pz = z + offset * Math.sin(turn);
      const size = run / stones * .945;
      b.rubble(px, .414 + .019 * Math.sin(i * 7.18), pz,
        turn === 0 ? size : .386, .136, turn === 0 ? .386 : size, seed + i);
      if (i % 7 === 0) b.underplant(px, .543, pz, .104, .111, seed + i * 7, 0x7d8956, i % 2 === 0);
    }
  };
  wall(0, -radius, 2 * radius, 0, 892);
  for (const sign of [-1, 1]) {
    wall(sign * radius, 0, 2 * radius, Math.PI / 2, 900 + sign);
    wall(sign * (radius + gap * .5) / 2, radius, radius - gap * .5, 0, 927 + sign);
    b.rubble(sign * .96, -.039, radius, .366, .205, .355, 930 + sign);
    if (tier < 3) {
      b.box(.177, 2.094, .178, m.darkwood, sign * .96, .145, radius);
      b.brace(sign * .96, 1.653, sign * .58, 2.11, radius, .101, m.wood);
    } else {
      b.box(.313, 2.094, .354, m.stone, sign * .96, .145, radius);
      b.box(.421, .115, .411, art.limestone, sign * .96, 1.432, radius);
      b.box(.311, 1.402, .275, m.stone, sign * .746, .135, radius);
    }
  }
  if (tier === 3) {
    b.archSpandrel(0, 1.52, radius, .642, 1.87, .712, .246, m.stone);
    b.arcadeArch(0, 1.52, radius + .065, .572, .273, art.limestone);
  }
  b.box(2.28, .145, .192, m.darkwood, 0, 2.103, radius);
  b.pitchedCover(2.38, 1.35, .654, 0, 2.239, radius, .241,
    tier === 0 ? 'thatch' : tier >= 3 ? 'shingle' : 'tile');
  const horizontal = radius * .565, columns = [-horizontal - .36, -horizontal * .47, horizontal * .47, horizontal + .36];
  for (let r = 0; r < 3 + tier; r++) for (const [i, centre] of columns.entries()) {
    const x = centre + .118 * Math.sin((i + r * 9.79) * 11.46);
    const z = -radius + 1.33 + r * ((radius * 1.83 - 2.62) / Math.max(1, 2 + tier));
    const width = .369 + (i % 3) * .068, height = .52 + .072 * ((i + r) % 4);
    const tilt = .063 * Math.sin(i * 5.29 + r * 13.41);
    b.box(width + .137, .085, .339, m.darkstone, x, -.018, z, tilt);
    if ((r + i * 2) % 5 === 0) {
      b.box(.099, height + .206, .13, art.limestone, x, .054, z, tilt);
      b.box(width, .099, .134, art.limestone, x, height * .812, z, tilt);
    } else {
      b.box(width, height * .71, .128, art.limestone, x, .053, z, tilt);
      const stone = b.voussoir(x, .051 + height * .70, z, .001, width / 2, 0, Math.PI, .126, art.limestone);
      stone.rotation.y = tilt;
    }
    b.scarredRock(x + .012, -.041, z + .596, width + .075, .103, .99, 710 + i + r * 8, art.clayBank);
    for (let k = 0; k < 2; k++) b.underplant(x + (k - .5) * .324, .01, z + .26 + k * .77,
      .109, .156, 967 + r * 4 + i * 7 + k, 0xb5ab8e, (r + i) % 4 > 1);
  }
  for (const sign of [-1, 1]) {
    b.yew(sign * (radius - .729), -radius + .90, 459 + sign, .96 + .091 * tier);
    for (let i = 0; i < 13; i++) b.underplant(sign * (radius -.49 + .096 * Math.sin(i)), .008,
      -radius + .51 + i * (radius * 1.73 - .30) / 12, .17, .261 + .058 * (i % 3),
      513 + i * 11 + sign, i % 4 ? 0xb1a093 : 0x8e82aa, i % 4 === 1);
  }
  if (tier >= 2) {
    const z = -radius + .597;
    b.pavedDisc(.556, .114, art.limestone, 0, .011, z, 10, .032);
    b.box(.684, .204, .538, m.darkstone, 0, .102, z);
    b.box(.213, 1.273, .180, art.limestone, 0, .297, z);
    b.box(.691, .126, .177, art.limestone, 0, 1.284, z);
    b.underplant(.51, .013, z + .119, .151, .224, 893, 0xbba99f);
  }
  b.tileSurface(m.stone, 1.46, 1.81);
}

const graveyard: Model = b => {
  if (b.nativeParts) { nativeGraveyard(b); return; }
  const t = b.t, m = M(), R = 4.2 + t * 0.8;
  b.cyl(R + 0.4, R + 0.4, 0.05, groundMaterial(0x5f7f40), 0, 0, 0, 24);
  for (const [x, z, w, d] of [[0, -R, R * 2, 0.3], [0, R, R * 2, 0.3], [-R, 0, 0.3, R * 2], [R, 0, 0.3, R * 2]] as const) b.box(w, 0.7, d, t >= 1 ? m.stone : m.wood, x, 0, z);
  const rows = 3 + t;
  for (let r = 0; r < rows; r++) for (let c = 0; c < 4; c++) {
    const x = -R + 1.4 + c * ((R * 2 - 2.8) / 3), z = -R + 1.5 + r * ((R * 2 - 3) / Math.max(1, rows - 1));
    if (r % 2 === 0 && c % 2 === 0) { b.box(0.14, 1.0, 0.14, m.stone, x, 0, z); b.box(0.6, 0.14, 0.14, m.stone, x, 0.65, z); }
    else { b.box(0.55, 0.8, 0.14, m.stone, x, 0, z); b.cyl(0.275, 0.275, 0.14, m.stone, x, 0.8, z, 10).rotation.x = Math.PI / 2; }
    b.box(0.5, 0.1, 1.0, m.earth, x, 0, z + 0.7);
  }
  b.box(0.2, 2.2, 0.2, m.darkwood, -0.9, 0, R); b.box(0.2, 2.2, 0.2, m.darkwood, 0.9, 0, R); b.gable(2.4, 1.4, 0.7, t >= 1 ? m.tile : m.thatch, 0, 2.2, R, 0.25);
  for (const [x, z] of [[-R + 0.5, -R + 0.5], [R - 0.5, -R + 0.5]] as const) b.tree(0, 0.55, x, 0, z, x);
  if (t >= 2) { b.box(0.5, 1.6, 0.5, m.stone, 0, 0, 0); b.box(1.1, 0.25, 0.25, m.stone, 0, 1.2, 0); }
};
let _fishSilver: THREE.MeshStandardMaterial | null = null, _fishNet: THREE.MeshStandardMaterial | null = null, _fishSmoked: THREE.MeshStandardMaterial | null = null;
const fishMats = () => ({
  silver: (_fishSilver ??= new THREE.MeshStandardMaterial({ color: 0xaab8be, roughness: 0.45, metalness: 0.15 })),
  net: (_fishNet ??= new THREE.MeshStandardMaterial({ color: 0x8c7d58, roughness: 1 })),
  smoked: (_fishSmoked ??= new THREE.MeshStandardMaterial({ color: 0x9a6a2e, roughness: 0.7 })),
});
/** A fish: a flat body with a tail, lying along local X. */
function fish(b: B, mat: THREE.Material, x: number, y: number, z: number, len = 0.5, ry = 0) {
  b.box(len, 0.1, 0.16, mat, x, y, z, ry);
  b.box(len * 0.28, 0.12, 0.2, mat, x - Math.cos(ry) * len * 0.62, y, z + Math.sin(ry) * len * 0.62, ry + 0.5);
}
// Fishing hut: a little timber house on the bank with a long jetty out over the water (+x: the core turns the house so the jetty's end is over water), a moored rowboat, nets drying on a frame and fish on a rack.
function nativeFishingHut(b: B) {
  const m = M(), f = fishMats(), tier = b.t;
  const width = 3 + .3 * tier, depth = 2.6, front = depth / 2, home = -.6, base = .18;
  const height = 1.99 + tier * .24, windowX = home + width * .30;
  const wall = tier >= 2 ? m.mud : m.wood;
  // The door stays on the shore side of the jetty, whose footing stops at the original bank line.
  b.box(width + .30, .30, depth + .30, m.darkstone, home, -.12, 0).name = 'footing';
  b.box(width, .066, depth, m.wood, home, base - .053, 0);
  b.rearWall(width, height, .157, wall, home, base, -front + .053);
  for (const sign of [-1, 1]) b.box(.172, height, depth - .171, wall, home + sign * width * .50, base, 0);
  b.piercedWall(width, height, .178, wall, home, base, front - .053,
    [[0, 0, .836, 1.531], [windowX - home, .574, .62, .70 + .076 * tier]]);
  b.box(.826, 1.531, .119, m.door, home, base, front + .048);
  b.window(windowX, base + .922 + .038 * tier, front + .021, 0, .590, .68 + .076 * tier);
  for (const dx of [-width * .49, -.471, .471, width * .49]) {
    b.box(.123, height, .172, m.darkwood, home + dx, base, front + .028);
  }
  b.brace(home - width * .491, base + .431, home - .621, base + height - .239, front + .083, .091, m.darkwood);
  b.box(1.11, .143, .488, m.stone, home, -.019, front + .245);
  b.pitchedCover(width + .113, depth, 1.333 + .203 * tier, home, base + height, 0, .362,
    tier === 0 ? 'thatch' : tier >= 3 ? 'shingle' : 'tile', wall);
  if (tier >= 2) b.chimney(-1.5, height + .962, -.5, 1.07, m.stone);

  const start = width / 2 - .45, end = 5.6, span = 1.5;
  const count = Math.ceil((end - start) / .252);
  const step = (end - start) / count;
  for (let i = 0; i < count; i++) {
    const x = start + (i + .50) * step;
    b.box(step - .016, .096, span + .047 * Math.sin(i * 6.11),
      i % 5 === 1 ? m.darkwood : m.wood, x, -.003, .010 * Math.sin(i * 17.10));
    if (b.nativeParts?.level === 0) for (const z of [-.597, .587]) {
      b.box(.026, .009, .029, m.iron, x, .092, z);
    }
  }
  b.slot('jettyPosts', {}, () => {
    for (const x of [start + .50, start + 2.00, start + 3.50, end - .20]) for (const z of [-.80, .80]) {
      b.cyl(.111, .138, 2.00, m.bark, x, -2.0, z, 12);
      b.cyl(.124, .126, .104, m.darkwood, x, -.325, z, 12);
    }
  });
  for (const z of [-span * .5, span * .5]) {
    b.box(end - start + .049, .142, .154, m.darkwood, (start + end) / 2, -.157, z);
    b.cyl(.104, .135, .737, m.darkwood, end - .171, .038, z, 12);
    b.cyl(.109, .114, .064, m.iron, end - .171, .594, z, 12);
  }
  for (let i = 0; i < 6; i++) b.cyl(.139, .139, .016, m.straw, end - .171, .414 + .018 * i, .75, 12);
  b.slot('rowboat', {}, () => {
    const x = start + 3.0, z = span / 2 + 1.0;
    const boat = makeBoat();
    boat.position.set(x, -.55, z);
    boat.scale.set(.43, .55, .4);
    boat.traverse(o => { const mesh = o as THREE.Mesh; if (mesh.isMesh) mesh.geometry = mesh.geometry.clone(); });
    b.g.add(boat);
    b.logH(1.341, .029, m.darkwood, x, -.355, z + .099).rotation.y = .561;
    fish(b, f.silver, x + .094, -.455, z + .116, .401, .369);
  });

  const nx = home - width / 2 - .67, nz = -1.65;
  for (const dz of [-.69, .69]) {
    b.rubble(nx, -.038, nz + dz, .236, .152, .233, 816 + dz);
    b.cyl(.063, .083, 1.72, m.bark, nx, .07, nz + dz, 10);
  }
  b.logH(1.52, .058, m.darkwood, nx, 1.742, nz, 'z');
  for (let i = 0; i < 17; i++) {
    const z = nz - .63 + .078 * i, sag = .14 * Math.sin(i / 16 * Math.PI);
    b.box(.018, 1.032 - sag, .018, f.net, nx, .69, z).rotation.x = .127 * Math.sin(i * 8.79);
  }
  for (let i = 0; i < 13; i++) b.box(.018, .018, 1.31, f.net, nx - .010, .735 + .078 * i, nz);
  const rackZ = front + .84;
  for (const x of [-2.54, -1.256]) b.box(.093, 1.229, .111, m.darkwood, x, .015, rackZ);
  b.logH(1.435, .049, m.wood, -1.90, 1.183, rackZ);
  for (let i = 0; i < 7; i++) {
    // The rack runs across the facade, so the fish hang facing the approach.
    const length = .296 + .042 * (i % 3);
    b.hungFish(-2.482 + i * .193, 1.076 - .842 * length, rackZ, length,
      i % 3 ? f.silver : f.smoked, Math.PI / 2 + .081 * Math.sin(i));
  }
  b.cyl(.253, .224, .542, m.wood, -width * .41, .016, -1.832, 14);
  for (const y of [.073, .423]) b.cyl(.261, .258, .047, m.iron, -width * .41, y, -1.832, 14);
  if (tier >= 3) b.flag(home + width * .32, base + height + 1.867, -.082, 1.48, .96);
  b.underplant(home - width * .50 - .146, .017, .51, .248, .282, 996, 0xb5ab8e);
}

const fishingHut: Model = b => {
  if (b.nativeParts) { nativeFishingHut(b); return; }
  const t = b.t, m = M(), f = fishMats();
  const W = 3.0 + t * 0.3, D = 2.6, h = 1.9 + t * 0.2, wm = t >= 2 ? m.timber : m.wood;
  b.box(W + 0.3, 0.3, D + 0.3, m.stone, -0.6, -0.12, 0).name = 'footing'; b.box(W, h, D, wm, -0.6, 0.18, 0);   // the footing ends at -0.6 + W/2 + 0.15 <= 1.5, well short of the bank (the core's HUT_FOOT = 3.8 from the middle)
  b.gable(W + 0.2, D, 1.3 + t * 0.2, t >= 1 ? m.tile : m.thatch, -0.6, h + 0.18, 0, 0.4);
  b.box(0.8, 1.5, 0.12, m.door, -0.6, 0.18, D / 2 + 0.04); b.window(-0.6 + W * 0.3, 1.1, D / 2 + 0.02);
  if (t >= 2) b.chimney(-1.5, h + 0.9, -0.5, 1.1);
  // the jetty: planks on piles, from the house out over the water
  const J0 = W / 2 - 0.45, J1 = 5.6, JW = 1.5, n = Math.round((J1 - J0) / 0.5);
  for (let i = 0; i < n; i++) b.box(0.44, 0.1, JW, i % 2 ? m.wood : m.log, J0 + 0.25 + i * 0.5, 0.0, 0);
  b.slot('jettyPosts', {}, () => {
    for (const x of [J0 + 0.5, J0 + 2.0, J0 + 3.5, J1 - 0.2]) for (const z of [-JW / 2 - 0.05, JW / 2 + 0.05]) b.cyl(0.11, 0.13, 2.0, m.darkwood, x, -2.0, z, 6);
  });
  for (const z of [-JW / 2, JW / 2]) b.box(J1 - J0, 0.1, 0.14, m.darkwood, (J0 + J1) / 2, -0.12, z);
  for (const z of [-JW / 2 - 0.05, JW / 2 + 0.05]) b.cyl(0.13, 0.14, 0.9, m.darkwood, J1 - 0.1, 0.1, z, 6);   // the mooring bollards
  // a rowboat tied alongside: a hull, thwarts, an oar and the catch
  b.slot('rowboat', {}, () => {
    const bx = J0 + 3.0, bz = JW / 2 + 1.0;
    const boat = makeBoat(); boat.position.set(bx, -0.55, bz); boat.scale.set(0.43, 0.55, 0.4);
    boat.traverse(o => { const mesh = o as THREE.Mesh; if (mesh.isMesh) mesh.geometry = mesh.geometry.clone(); });
    b.g.add(boat);
    b.box(0.5, 0.08, 0.3, f.silver, bx + 0.5, -0.46, bz); fish(b, f.silver, bx + 0.1, -0.45, bz + 0.15, 0.4, 0.3);
  });
  // nets drying on a frame beside the house, and a rack of fish
  const nx = -0.6 - W / 2 - 0.9;
  for (const z of [-2.3, -0.9]) b.cyl(0.07, 0.09, 2.2, m.darkwood, nx, 0, z, 6);
  b.box(0.1, 0.1, 1.7, m.darkwood, nx, 2.0, -1.6);
  for (let i = 0; i < 6; i++) b.box(0.05, 1.3 - (i % 3) * 0.2, 0.2, f.net, nx, 0.7 + (i % 3) * 0.1, -2.2 + i * 0.28);
  for (const x of [-2.6, -0.6]) b.cyl(0.06, 0.07, 1.5, m.darkwood, x, 0, D / 2 + 0.9, 6);   // the drying rack stands back by the house, well clear of the jetty and the water
  b.box(2.4, 0.07, 0.07, m.darkwood, -1.6, 1.35, D / 2 + 0.9);
  for (let i = 0; i < 6; i++) b.box(0.1, 0.3, 0.12, i % 2 ? f.silver : f.smoked, -2.4 + i * 0.34, 1.0, D / 2 + 0.9);
  // creels and a barrel
  b.box(0.5, 0.45, 0.5, m.hay, 1.0, 0.1, -D / 2 - 0.5); b.box(0.45, 0.4, 0.45, m.hay, 1.5, 0.1, -D / 2 - 0.4, 0.5);
  b.cyl(0.35, 0.35, 0.7, m.log, -3.2, 0, 0.6, 9);
  if (t >= 1) for (const z of [-0.3, 0.3]) b.cyl(0.05, 0.05, 1.4, m.darkwood, J1 - 1.4, 0.1, z * 3, 5).rotation.x = 0.35;   // rods leaning on the rail
  if (t >= 3) b.flag(-0.6 + W / 2 - 0.2, h + 1.0, -D / 2 + 0.3, 2.0);
};
// Smokehouse: a tall, windowless timber smoking shed with a vented roof and a glowing firebox, racks of fish hung to dry and wood stacked for the fire.
function nativeSmokehouse(b: B) {
  const m = M(), art = landmarkMats(), f = fishMats(), tier = b.t;
  const width = 3.0 + tier * .30, depth = 3.0, base = .241, face = 1.50;
  const height = 2.73 + .33 * tier, doorX = [.60, .70, .85, 1.00][tier];
  const wall = tier >= 2 ? m.mud : m.darkwood;
  b.pavedDisc(3.47, .052, art.gravel, .35, -.049, .102, 43, .14);
  b.box(width + .286, .32, depth + .231, m.darkstone, 0, -.063, 0);
  b.box(width, .062, depth, m.cobble, 0, base - .033, 0);
  b.rearWall(width, height, .178, wall, 0, base, -face + .069, false);
  for (const sign of [-1, 1]) b.box(.183, height, depth - .222, wall, sign * width / 2, base, 0);
  b.piercedWall(width, height, .176, wall, 0, base, face - .063,
    [[doorX, 0, .882, 1.74 + .113 * tier]]);
  b.box(.874, 1.74 + .113 * tier, .108, m.door, doorX, base, face + .039);
  for (const angle of [-1, 1]) {
    b.box(.129, height + .052, .155, m.darkwood, angle * width * .495, base, face + .016);
    b.box(.097, 1.74 + .122 * tier, .181, m.wood, doorX + angle * .469, base, face + .059);
    b.box(.186, .168, depth + .023, m.darkwood, angle * width * .50, base + height - .144, 0);
  }
  const boards = 13 + tier;
  for (let i = 0; i < boards; i++) {
    const x = width * ((i + .5) / boards - .5);
    const short = Math.abs(x - doorX) <= .51;
    const lower = short ? base + 1.717 + .114 * tier : base;
    b.box(tier >= 2 ? .069 : .11, base + height - lower, .053,
      i % 4 ? m.wood : m.darkwood, x, lower, face + .048);
  }
  b.box(1.037, .103, .367, m.darkstone, doorX, .023, face + .151);
  b.box(.959, .103, .286, m.stone, doorX, .114, face + .041);
  const rise = 1.44 + .203 * tier;
  b.pitchedCover(width + .108, depth, rise, 0, base + height, 0, .354,
    tier === 0 ? 'thatch' : 'shingle', wall);
  const ventY = base + height + rise - .159;
  for (const x of [-.47, .47]) for (const z of [-.276, .276]) b.box(.112, .48, .113, m.darkwood, x, ventY, z);
  for (const side of [-1, 1]) {
    for (let i = 0; i < 4; i++) b.box(.988, .047, .084, m.wood, 0,
      ventY + .083 + i * .092, side * .279).rotation.x = side * -.32;
  }
  b.pitchedCover(1.157, .712, .308, 0, ventY + .459, 0, .110, tier === 0 ? 'thatch' : 'shingle');
  b.smoke.push(new THREE.Vector3(0, ventY + .739, .039));

  const fireX = -width * .465, fireZ = 1.913, spring = .596;
  b.box(1.43, .127, .93, m.darkstone, fireX, .016, fireZ);
  for (const dx of [-.535, .535]) b.box(.333, spring, .845, m.stone, fireX + dx, .124, fireZ);
  b.archSpandrel(fireX, spring, fireZ + .421, .347, 1.406, .526, .240, m.stone);
  b.arcadeArch(fireX, spring, fireZ + .502, .314, .254, art.sootBrick);
  b.box(.651, .090, .623, m.darkstone, fireX, .142, fireZ + .038);
  b.box(.710, .618, .137, m.darkstone, fireX, .159, fireZ - .407);
  for (let i = 0; i < 6; i++) b.scarredRock(fireX + .208 * Math.sin(i * 6.7), .225,
    fireZ -.23 + .064 * i, .085, .067, .095, 427 + i, i % 3 ? m.darkstone : art.kilnCoal);
  b.chimney(fireX, 1.111, fireZ - .209, 1.79 + .233 * tier, m.stone);
  b.box(.735, .119, .732, art.limestone, fireX, 2.796 + .233 * tier, fireZ - .209);

  const racks = [[width * .50 + .72, .687], [-width * .50 - .56, -.85]];
  if (tier >= 2) racks.push([width * .50 + .72, -1.60]);
  for (const [rackX, rackZ] of racks) {
    for (const dz of [-.651, .651]) {
      b.rubble(rackX, -.034, rackZ + dz, .236, .145, .249, 650 + dz);
      b.box(.119, 1.80, .115, m.darkwood, rackX, .103, rackZ + dz);
    }
    for (const y of [1.052, 1.63]) {
      b.logH(1.407, .042, m.wood, rackX, y, rackZ, 'z');
      for (let i = 0; i < 7; i++) {
        const length = .318 + .076 * (i % 3);
        b.hungFish(rackX + .03 * Math.sin(i * 6.17), y - .887 * length -.092, rackZ - .543 + i * .179,
          length, y > 1.6 && i % 3 === 0 ? f.silver : f.smoked, .195 * Math.sin(i * 7.30));
      }
    }
  }
  for (let row = 0; row < 3; row++) for (let col = 0; col < 4 - row; col++) {
    b.cutLog(.69 + .075 * (col % 3), .091, width * .391, .103 + .162 * row,
      2.133 + .18 * col + .09 * row, .865 + .123 * Math.sin(col + row), 497 + row * 4 + col);
  }
  if (tier === 3) {
    const coverX = width * .50 + .732, coverZ = -.468;
    for (const x of [coverX - .358, coverX + .386]) for (const z of [-2.313, 1.373]) {
      b.rubble(x, -.027, z, .227, .171, .231, 926 + x + z);
      b.box(.119, 2.098, .114, m.darkwood, x, .113, z);
    }
    b.pitchedCover(3.83, .91, .383, coverX, 2.197, coverZ, .153, 'shingle', undefined, true);
  }
  b.tileSurface(m.stone, 1.42, 1.54);
}

const smokehouse: Model = b => {
  if (b.nativeParts) { nativeSmokehouse(b); return; }
  const t = b.t, m = M(), f = fishMats();
  const W = 3.0 + t * 0.3, D = 3.0, h = 2.8 + t * 0.3;
  b.box(W + 0.4, 0.4, D + 0.4, m.stone, 0, -0.1, 0); b.box(W, h, D, t >= 2 ? m.timber : m.darkwood, 0, 0.3, 0);
  for (let i = 0; i < 5; i++) b.box(0.08, h, 0.06, m.wood, -W / 2 + 0.3 + i * (W - 0.6) / 4, 0.3, D / 2 + 0.03);   // board battens
  b.gable(W + 0.2, D, 1.6 + t * 0.2, t >= 1 ? m.slate : m.thatch, 0, h + 0.3, 0, 0.4);
  // the roof vent: a little louvred lantern on the ridge that lets the smoke out
  const top = h + 1.65 + t * 0.2;
  b.box(1.0, 0.5, 0.7, m.darkwood, 0, top, 0); b.gable(1.2, 0.8, 0.35, m.thatch, 0, top + 0.5, 0, 0.12);
  b.smoke.push(new THREE.Vector3(0, top + 1.2, 0));
  // the firebox: a low stone oven against the front with a glowing mouth and its own chimney
  b.box(1.6, 1.0, 0.9, m.stone, -W / 2 + 0.2, 0, D / 2 + 0.55); b.box(0.7, 0.45, 0.1, m.glow, -W / 2 + 0.2, 0.25, D / 2 + 1.03);
  b.chimney(-W / 2 + 0.2, 1.0, D / 2 + 0.55, 2.0, m.stone);
  b.box(0.9, 1.7, 0.12, m.door, W / 2 - 0.9, 0.3, D / 2 + 0.04);
  // hanging fish racks: frames with rows of fish on rails
  const racks: [number, number][] = [[W / 2 + 1.5, 0.6], [-W / 2 - 1.3, -1.0]]; if (t >= 1) racks.push([W / 2 + 1.5, -1.6]);
  for (const [x, z] of racks) {
    for (const dz of [-0.9, 0.9]) b.cyl(0.07, 0.09, 2.1, m.darkwood, x, 0, z + dz, 6);
    for (const y of [1.2, 1.7]) b.box(0.07, 0.07, 1.9, m.darkwood, x, y, z);
    for (let i = 0; i < 7; i++) { b.box(0.1, 0.42, 0.14, f.smoked, x + (i % 2) * 0.04, 0.95, z - 0.78 + i * 0.26); b.box(0.1, 0.42, 0.14, i % 2 ? f.silver : f.smoked, x + (i % 2) * 0.04, 1.45, z - 0.78 + i * 0.26); }
  }
  // firewood stacked under a lean-to, a chopping block with an axe, a basket of fish
  for (const z of [-D / 2 + 0.2, -D / 2 + 1.5]) b.cyl(0.07, 0.08, 1.3, m.darkwood, -W / 2 - 0.5, 0, z, 6);
  b.box(0.9, 0.08, 1.6, m.thatch, -W / 2 - 0.3, 1.25, -D / 2 + 0.85).rotation.z = -0.25;
  for (let r = 0; r < 3; r++) for (let c = 0; c < 3 - r; c++) b.logH(1.2, 0.14, m.log, -W / 2 - 0.45, 0.14 + r * 0.26, -D / 2 + 0.35 + c * 0.32 + r * 0.16, 'z');
  b.cyl(0.3, 0.36, 0.45, m.log, W / 2 + 0.9, 0, D / 2 + 1.1, 8); b.box(0.06, 0.55, 0.06, m.darkwood, W / 2 + 0.9, 0.45, D / 2 + 1.1).rotation.z = 0.5;
  b.box(0.5, 0.35, 0.5, m.hay, W / 2 + 0.2, 0, D / 2 + 1.6); fish(b, f.silver, W / 2 + 0.2, 0.38, D / 2 + 1.6, 0.35, 0.4);
  if (t >= 2) { b.box(0.9, 0.8, 0.9, m.stone, W / 2 + 0.2, 0, -D / 2 - 0.2); b.chimney(W / 2 + 0.2, 0.8, -D / 2 - 0.2, 1.6, m.stone); }
  if (t >= 3) b.flag(W / 2 - 0.2, h + 1.8, -D / 2 + 0.3, 2.0);
};
// Bakery: a plastered cottage with a big domed brick oven built against its side (glowing mouth, tall chimney), a table of loaves and sacks of flour at the door.
function nativeBakery(b: B) {
  const m = M(), art = landmarkMats(), tier = b.t;
  const width = 3.2 + tier * .3, depth = 2.8, front = depth * .50, floor = .224;
  const height = 2.32 + tier * .229, doorX = [-.8, -.9, -1.1, -1.2][tier];
  const counterX = width * .273, counterY = .927 + tier * .035;
  const cladding = tier === 0 ? m.wood : m.plaster;
  b.pavedDisc(3.07 + .118 * tier, .045, art.gravel, .35, -.043, .017, 40, .15);
  b.box(width + .229, .319, depth + .268, m.darkstone, 0, -.087, 0);
  b.box(width - .06, .063, depth - .062, m.cobble, 0, floor - .039, 0);
  b.rearWall(width, height, .201, cladding, 0, floor, -front + .081);
  for (const x of [-width * .50, width * .50]) b.box(.197, height, depth - .23, cladding, x, floor, 0);
  b.piercedWall(width, height, .209, cladding, 0, floor, front - .053, [
    [doorX, 0, .955, 1.654 + .097 * tier], [counterX, counterY - floor, 1.04, .711 + .122 * tier],
  ]);
  b.box(.945, 1.654 + .097 * tier, .134, m.door, doorX, floor, 1.485);
  b.box(1.192, .096, .331, m.stone, doorX, .023, 1.649);
  b.box(1.106, .089, .29, m.stone, doorX, .110, 1.568);
  for (const side of [-1, 1]) {
    b.box(.161, height + .075, .19, m.darkwood, side * width * .498, floor, front + .031);
    b.box(.117, height + .034, .16, m.darkwood, counterX + side * .563, floor, front + .031);
    if (tier >= 1) b.brace(side * width * .491, floor + height - .112,
      side * (width * .491 - .27), floor + height - .563, front + .061, .080, m.wood);
  }
  b.box(1.33, .100, .397, m.wood, counterX, counterY - .081, front + .098);
  b.box(1.34, .134, .198, m.darkwood, counterX, counterY + .692 + .117 * tier, front + .023);
  b.box(width + .128, .142, .168, m.darkwood, 0, floor + height - .095, front + .025);
  b.pitchedCover(width + .08, depth + .028, 1.36 + .202 * tier, 0, floor + height + .036, 0, .377,
    tier === 0 ? 'thatch' : tier === 1 ? 'tile' : 'shingle', cladding);
  if (tier >= 2) {
    const awning = b.box(1.59, .081, .761, m.slate, counterX, counterY + 1.073,
      front + .313);
    awning.rotation.x = .265;
    for (const dx of [-.571, .571]) b.box(.069, .478, .073, m.darkwood, counterX + dx,
      counterY + .647, front + .196).rotation.x = -.52;
  }

  const ovenX = width / 2 + .895, ovenZ = -.087, ovenW = 1.716, ovenFront = ovenZ + .76;
  const spring = 1.021 + .033 * tier, mouthRadius = .383 + .025 * tier;
  b.box(ovenW + .14, .596, 1.853, m.darkstone, ovenX, -.029, ovenZ);
  b.box(ovenW, .098, 1.856, m.stoneMat, ovenX, .558, ovenZ);
  b.archSpandrel(ovenX, spring, ovenFront, mouthRadius, ovenW, mouthRadius + .237, .306, m.brick);
  b.arcadeArch(ovenX, spring, ovenFront + .119, mouthRadius, .261, art.sootBrick);
  for (const sign of [-1, 1]) {
    const d = ovenW * .25 - mouthRadius / 2, pad = ovenX + sign * (mouthRadius + d);
    b.box(d * 2, spring - .651, 1.64, m.brick, pad, .651, ovenZ);
  }
  b.box(ovenW - .013, .985, .165, m.brick, ovenX, .635, ovenZ - .752);
  b.box(.83, .066, 1.03, m.darkstone, ovenX, .646, ovenZ + .153);
  b.dome(.866, m.brick, ovenX, spring + .14, ovenZ - .041, .729);
  b.box(.825, .073, .499, m.stone, ovenX, .628, ovenFront + .136);
  b.chimney(ovenX, 1.646, ovenZ - .421, 2.27 + .254 * tier, m.brick);
  b.box(.745, .101, .740, m.stoneMat, ovenX, 3.842 + .254 * tier, ovenZ - .421);
  for (let i = 0; i < 7; i++) b.scarredRock(ovenX + .071 * Math.sin(i * 6.7), .714,
    ovenFront - .313 - .046 * i, .086 + .016 * (i % 3), .046, .078, 882 + i, i % 2 ? m.darkstone : art.kilnCoal);
  const tableX = .393, tableZ = 2.193, tableY = .724;
  b.table(tableX, tableZ, 1.37, .672, tableY);
  for (let i = 0; i < 6; i++) {
    const x = tableX - .43 + .405 * (i % 3), z = tableZ - .112 + .234 * Math.floor(i / 3);
    b.sphere(.156, m.hay, x, tableY + .126, z).scale.set(1.04, .438, .671);
    for (let k = -1; k <= 1; k++) b.box(.028, .009, .112, m.wood, x + .055 * k,
      tableY + .194 - .003 * Math.abs(k), z, -.433);
  }
  for (let i = 0; i < 3; i++) {
    const x = -width * .50 - .339 + .148 * (i % 2), z = -.47 + .714 * i;
    b.sphere(.246, SACK, x, .231, z).scale.set(.91, 1.12, .857);
    b.cyl(.084, .074, .161, SACK, x + .019, .439, z, 10);
    b.cyl(.089, .087, .024, m.straw, x + .019, .477, z, 10);
  }
  for (let i = 0; i < 4 + tier; i++) b.cutLog(.53, .078, ovenX, .092 + .136 * Math.floor(i / 3),
    1.65 + (i % 3) * .17, Math.PI / 2 + .074 * Math.sin(i * 6.18), 241 + i);
  const peel = b.box(.066, 1.157, .044, m.darkwood, ovenX - .67, .117, ovenFront + .39);
  peel.rotation.z = -.217;
  b.box(.252, .296, .042, m.wood, ovenX - .749, .103, ovenFront + .39).rotation.z = -.217;
  if (tier === 3) b.flag(-width * .33, floor + height + 1.44, .011, 1.43, .95);
  b.tileSurface(m.brick, 1.51, 2.05);
  b.tileSurface(art.sootBrick, 1.51, 2.05);
}

const bakery: Model = b => {
  if (b.nativeParts) { nativeBakery(b); return; }
  const t = b.t, m = M();
  const W = 3.2 + t * 0.3, D = 2.8, h = 2.2 + t * 0.2;
  b.box(W + 0.4, 0.4, D + 0.4, m.stone, 0, -0.1, 0); b.box(W, h, D, t >= 1 ? m.timber : m.darkwood, 0, 0.3, 0);
  b.gable(W + 0.3, D + 0.2, 1.4 + t * 0.2, t >= 2 ? m.slate : m.thatch, 0, h + 0.3, 0, 0.35);
  b.box(0.9, 1.6, 0.12, m.door, -W / 2 + 0.8, 0.3, D / 2 + 0.04); b.box(0.7, 0.6, 0.1, m.glow, W / 2 - 0.9, h * 0.5, D / 2 + 0.05);
  // the oven: a brick dome on a stone base against the side wall, mouth glowing, with its own chimney
  const ox = W / 2 + 1.1;
  b.box(1.9, 0.7, 1.9, m.stone, ox, 0, 0); b.dome(1.0, m.brick, ox, 0.7, 0, 1.0); b.box(0.7, 0.5, 0.12, m.glow, ox, 0.8, 0.95);
  b.chimney(ox, 1.6, -0.2, 2.2, m.brick); b.smoke.push(new THREE.Vector3(ox, 4.0, -0.2));
  // a trestle table of loaves, sacks of flour and a peel leaning on the wall
  b.box(1.3, 0.1, 0.6, m.wood, -0.2, 0.75, D / 2 + 0.9); for (const x of [-0.7, 0.3]) b.box(0.08, 0.75, 0.5, m.darkwood, x, 0, D / 2 + 0.9);
  for (let i = 0; i < 4; i++) b.box(0.28, 0.16, 0.18, m.hay, -0.65 + i * 0.32, 0.85, D / 2 + 0.9);
  for (const [x, z] of [[-W / 2 - 0.5, 0.4], [-W / 2 - 0.5, -0.5]]) b.cyl(0.32, 0.38, 0.7, m.hay, x, 0, z, 8);
  b.box(0.06, 1.8, 0.06, m.darkwood, -W / 2 + 0.2, 0.1, D / 2 + 0.25).rotation.z = 0.12;
  if (t >= 2) b.box(W + 0.6, 0.2, 0.5, m.timber, 0, h + 0.1, D / 2 + 0.3);   // an awning over the counter
  if (t >= 3) b.flag(-W / 2 + 0.2, h + 1.8, -D / 2 + 0.3, 2.0);
};
const MODELS: Model[] = [house, farm, wall, tower, woodcutter, sawmill, quarry, claypit, brickworks, mine(false), mine(true), charcoal, smelter, blacksmith, mint, townhall, well, chapel, lodge, barracks, builders, fence, gate, drawbridge, moat, storehouse, keep, courthouse, market, waterwheel, garden, park, riverPiece, moundPiece, pitPiece, port, toll, roadPiece, bridgeGhost, hospital, graveyard, fishingHut, smokehouse, bakery, plaza, livestockPen(false), livestockPen(true), stable, forester, embassy, firestation, library];

/** Merge a finished building's static meshes into one mesh per material. A house is built from dozens of boxes, beams and
 *  roof pieces; drawn separately each one costs a draw call (and another in the shadow pass). Animated parts (flags, wheels,
 *  windmill sails) stay separate. */
function bake(g: THREE.Group, animated: Set<THREE.Object3D>) {
  g.updateMatrixWorld(true);
  type Batch = { structure: THREE.BufferGeometry[]; details: THREE.BufferGeometry[]; base: THREE.Material | undefined };
  const surfaces = new Map<THREE.Material, Batch>(), windows = new Map<THREE.Material, Batch>();
  const old: THREE.Mesh[] = [];
  const size = new THREE.Vector3();
  g.traverse(o => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || animated.has(m) || !m.visible || Array.isArray(m.material)) return;
    let geo = m.geometry.index ? m.geometry.toNonIndexed() : m.geometry.clone();
    for (const name of Object.keys(geo.attributes)) if (!['position', 'normal', 'uv', 'color'].includes(name)) geo.deleteAttribute(name);
    const n = geo.attributes.position.count;
    if (!geo.attributes.normal) geo.computeVertexNormals();
    if (!geo.attributes.uv) geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(n * 2), 2));
    if (!geo.attributes.color) geo.setAttribute('color', new THREE.BufferAttribute(new Float32Array(n * 3).fill(1), 3));
    geo.applyMatrix4(m.matrixWorld);
    geo.computeBoundingBox(); geo.boundingBox!.getSize(size);
    const batches = m.name === 'native-window' ? windows : surfaces;
    let e = batches.get(m.material); if (!e) { e = { structure: [], details: [], base: m.userData.base }; batches.set(m.material, e); }
    (size.lengthSq() <= 1.8 ? e.details : e.structure).push(geo);
    old.push(m);
  });
  old.forEach(m => { m.parent?.remove(m); m.geometry.dispose(); });
  for (const batch of [surfaces, windows]) for (const [mat, e] of batch) for (const [parts, detail] of [[e.structure, false], [e.details, true]] as const) {
    if (!parts.length) continue;
    const merged = mergeGeometries(parts); parts.forEach(x => x.dispose()); if (!merged) continue;
    const mesh = new THREE.Mesh(merged, mat); mesh.castShadow = !detail; mesh.receiveShadow = true;
    if (batch === windows) mesh.name = 'native-window';
    mesh.userData.baked = true; mesh.userData.base = e.base; mesh.userData.detail = detail;
    g.add(mesh);
  }
}

/** A spinning part (a water wheel, windmill sails) is kept out of the village's merged meshes because it turns, but its pieces (rim, spokes, paddles, sails) never
 *  move against each other: merge them into one mesh per material inside the rotor, which still turns as one. A wheel was some twenty meshes, so twenty draws. */
function mergeRotor(rotor: THREE.Object3D) {
  if ((rotor as THREE.Mesh).isMesh) return;
  rotor.updateMatrixWorld(true);
  const inv = rotor.matrixWorld.clone().invert(), local = new THREE.Matrix4();
  const per = new Map<THREE.Material, { geos: THREE.BufferGeometry[]; shadow: boolean; receive: boolean }>();
  const parts: THREE.Mesh[] = [];
  rotor.traverse(o => {
    const m = o as THREE.Mesh;
    if (!m.isMesh || Array.isArray(m.material) || !m.visible) return;
    parts.push(m);
  });
  if (parts.length < 3) return;
  for (const m of parts) {
    let e = per.get(m.material as THREE.Material);
    if (!e) per.set(m.material as THREE.Material, e = { geos: [], shadow: false, receive: false });
    const g = m.geometry.clone().applyMatrix4(local.multiplyMatrices(inv, m.matrixWorld));
    e.geos.push(g.index ? g.toNonIndexed() : g); e.shadow ||= m.castShadow; e.receive ||= m.receiveShadow;
  }
  const merged: THREE.Mesh[] = [];
  for (const [mat, e] of per) {
    const geo = mergeGeometries(e.geos); e.geos.forEach(g => g.dispose());
    if (!geo) return;   // pieces that cannot be merged: leave the rotor as it was
    const mesh = new THREE.Mesh(geo, mat); mesh.castShadow = e.shadow; mesh.receiveShadow = e.receive; merged.push(mesh);
  }
  for (const m of parts) { m.parent?.remove(m); m.geometry.dispose(); }
  rotor.add(...merged);
}

/** A building's model in parts: the bare building (`base`), and one group for each optional upgrade that is switched on. Switching an upgrade on builds only its group; switching it off
 *  removes only its group. An upgrade that changes the bare building (a spire takes the place of a tower's roof) swaps just the part it changes: the base keeps that part as a named slot
 *  and gets it back when the upgrade goes. The groups are merged per material (see `bake`) separately, so the base's meshes are the same objects before and after. */
export class BuildingModel {
  readonly group = new THREE.Group();
  readonly base: THREE.Group;
  /** The groups of the upgrades that are on, by option bit. */
  readonly parts = new Map<number, THREE.Group>();
  private slots = new Map<string, THREE.Group>();
  private detached = new Set<string>();
  private ctx: OptionCtx;
  private opts = 0;
  private variant: number;

  constructor(readonly kind: number, readonly tier: number, private banner = 0x2f5fa8, readonly seed = 0, private flag?: Flag, private baked = true, private foreign: Flag[] = [], private roof = 0, readonly inWall = false, nativeCropRows = false, private nativeParts?: BuildingParts) {
    const b = new B(tier, banner, flag, roof); b.foreign = foreign; b.inWall = inWall;
    b.nativeCropRows = nativeCropRows;
    b.nativeParts = nativeParts;
    MODELS[kind](b);
    b.g.updateMatrixWorld(true);
    const solid: THREE.Box3[] = [], all = new THREE.Box3();
    const bounds = new THREE.Box3();
    b.g.traverse(o => {
      if (!(o instanceof THREE.Mesh) || o.userData.kitDetail) return;
      if (!nativeParts) bounds.setFromObject(o);
      else {
        if (!o.geometry.boundingBox) o.geometry.computeBoundingBox();
        bounds.copy(o.geometry.boundingBox!).applyMatrix4(o.matrixWorld);
      }
      if (bounds.max.y - bounds.min.y > 0.3) solid.push(bounds.clone());
    });
    solid.forEach(x => all.union(x));
    if (all.isEmpty()) all.set(new THREE.Vector3(-1, 0, -1), new THREE.Vector3(1, 1, 1));
    this.variant = seed >= 0 ? ((seed % 4) + 4) % 4 : -1;
    this.slots = b.slots;
    this.ctx = { solid, all, cx: (all.min.x + all.max.x) / 2, cz: (all.min.z + all.max.z) / 2, hw: (all.max.x - all.min.x) / 2, hd: (all.max.z - all.min.z) / 2, reach: 0, top: all.max.y, seed, tier, opts: 0, slots: this.slots };
    this.ctx.reach = Math.hypot(this.ctx.hw, this.ctx.hd);
    for (const sl of this.slots.values()) b.g.remove(sl);   // each slot is merged on its own, so it can leave and come back
    this.seal(b.g, b); for (const sl of this.slots.values()) this.seal(sl, b);
    for (const sl of this.slots.values()) b.g.add(sl);
    this.base = b.g; this.base.userData.part = 'base'; this.group.add(this.base);
    this.group.userData.model = this;
    this.refresh();
  }

  /** Variation, vertex colours and merging for a freshly built group of parts. */
  private seal(g: THREE.Group, b: B) {
    // The native game has photographed planks: its doors show them instead of a plain colour.
    if (this.nativeParts) g.traverse(o => { if (o instanceof THREE.Mesh && o.material === M().door) o.material = M().darkwood; });
    if (this.nativeParts) dressStone(g, b);
    if (this.variant >= 0) applyVariant(g, this.variant);
    g.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh && m.geometry.attributes.position && !m.geometry.attributes.color) { const n = m.geometry.attributes.position.count; m.geometry.setAttribute('color', new THREE.BufferAttribute(new Float32Array(n * 3).fill(1), 3)); } });
    if (this.baked) {
      b.spin.forEach(mergeRotor);
      const separate = new Set<THREE.Object3D>();
      for (const object of [...b.spin, ...b.deck, ...b.nativeGroups]) object.traverse(child => separate.add(child));
      bake(g, separate);
    }
    g.userData.smoke = b.smoke; g.userData.spin = b.spin.concat(b.deck);
  }

  private refresh() {
    const smoke: THREE.Vector3[] = [], spin: THREE.Object3D[] = [];
    for (const g of [this.base, ...this.parts.values()]) { smoke.push(...(g.userData.smoke as THREE.Vector3[])); spin.push(...(g.userData.spin as THREE.Object3D[])); }
    this.group.userData.smoke = smoke; this.group.userData.spin = spin;
  }

  get options() { return this.opts; }

  /** Fit the equipment to the water while the house and its foundation stay at bank height. */
  fitShore(clearance: number) {
    const millrace = this.slots.get('millrace'), boat = this.slots.get('rowboat'), posts = this.slots.get('jettyPosts');
    if (millrace) millrace.position.y = 0.7 - clearance;
    if (boat) boat.position.y = 0.55 - clearance;
    if (posts) posts.scale.y = Math.max(1, (clearance + 1.5) / 2);
  }

  /** Keep every pile against the terrain beneath it, with its head fixed to the deck. */
  fitPortPier(x: number, z: number, turn: number, pad: number, groundAt: (x: number, z: number) => number) {
    const angle = turn * Math.PI / 4, c = Math.cos(angle), s = Math.sin(angle);
    let changed = false;
    for (const [name, slot] of this.slots) {
      if (!name.startsWith('port-pile-')) continue;
      const { x: a, z: b } = slot.userData.info as { x: number; z: number };
      const ground = groundAt(x + a * c + b * s, z - a * s + b * c);
      const scale = Math.max(0.15, pad + 0.68 - ground) / 2.6;
      if (Math.abs(slot.scale.y - scale) < 0.001) continue;
      slot.scale.y = scale; slot.position.y = 0.5 * (1 - scale);
      changed = true;
    }
    return changed;
  }

  /** Make the upgrades that are on be exactly `next` (a bit mask). Returns the groups that were added (to be built up with the scaffold) and the ones taken away. */
  setOptions(next: number): { added: THREE.Group[]; removed: THREE.Group[] } {
    const added: THREE.Group[] = [], removed: THREE.Group[] = [], changed = this.opts ^ next, deps = DEPENDS[this.kind] ?? {}, repl = REPLACES[this.kind] ?? {};
    if (!changed) return { added, removed };
    let redo = changed;   // an upgrade whose look depends on one that changed is drawn again
    for (let bit = 0; bit < OPT_BITS; bit++) if ((next >> bit) & 1 && (deps[bit] ?? []).some(d => (changed >> d) & 1)) redo |= 1 << bit;
    this.opts = next; this.ctx.opts = next;
    for (let bit = 0; bit < OPT_BITS; bit++) {
      const g = this.parts.get(bit); if (!g || !((redo >> bit) & 1)) continue;
      this.group.remove(g); g.traverse(o => { const m = o as THREE.Mesh; m.geometry?.dispose(); }); this.parts.delete(bit); removed.push(g);
    }
    for (const [bit, slot] of Object.entries(repl)) {   // the slot is back in the base unless an upgrade that is still on replaces it
      const on = Object.entries(repl).some(([k, sl]) => sl === slot && (next >> Number(k)) & 1), g = this.slots.get(slot)!;
      if (!on && this.detached.has(slot)) { this.base.add(g); this.detached.delete(slot); }
      void bit;
    }
    for (let bit = 0; bit < OPT_BITS; bit++) {
      if (!((next >> bit) & 1) || !((redo >> bit) & 1)) continue;
      const b = new B(this.tier, this.banner, this.flag, this.roof);
      b.nativeParts = this.nativeParts;
      addOption(b, this.kind, bit, { ...this.ctx, solid: this.roomFor(bit) });
      const g = b.g; g.userData.part = 'option'; g.userData.option = bit;
      this.seal(g, b);
      const slot = repl[bit]; if (slot && !this.detached.has(slot)) { this.base.remove(this.slots.get(slot)!); this.detached.add(slot); }
      if (this.group.userData.charred) setCharred(g, true, Math.max(0, this.variant));
      this.group.add(g); this.parts.set(bit, g); added.push(g);
    }
    this.refresh();
    return { added, removed };
  }

  /** Upgrade `bit` by itself, looking as it does beside the upgrades `beside` (a bit mask): the native game hangs it on the bare building. */
  extra(bit: number, beside = 0): THREE.Group {
    this.setOptions(beside | 1 << bit);
    const g = this.parts.get(bit)!;
    this.group.remove(g); this.parts.delete(bit);
    this.opts = beside; this.ctx.opts = beside;
    return g;
  }

  /** Put the upgrades where they are on `other`, the same building in another level of detail, so that they stay in place when the camera draws back. */
  standAs(other: BuildingModel) {
    this.ctx = { ...other.ctx, opts: this.opts, slots: this.slots };
    this.reserved = other.reserved;
  }

  /** What stands in the way of upgrade `bit`: the bare building, and the room that every lower-numbered upgrade takes up whether it is on or not, so that two upgrades never grow
   *  into each other and where an upgrade goes never depends on which others are on. */
  private reserved = new Map<number, THREE.Box3[]>();
  private roomFor(bit: number): THREE.Box3[] {
    const solid = this.ctx.solid.slice();
    for (let j = 0; j < bit; j++) {
      let boxes = this.reserved.get(j);
      if (!boxes) {
        const b = new B(this.tier, this.banner, this.flag, this.roof); b.foreign = this.foreign; addOption(b, this.kind, j, { ...this.ctx, solid: this.roomFor(j) }); b.g.updateMatrixWorld(true);
        boxes = []; b.g.traverse(o => { const me = o as THREE.Mesh; if (me.isMesh) { const bb = new THREE.Box3().setFromObject(me); if (bb.max.y - bb.min.y > 0.3) boxes!.push(bb); } });
        b.g.traverse(o => { (o as THREE.Mesh).geometry?.dispose(); });
        this.reserved.set(j, boxes);
      }
      solid.push(...boxes);
    }
    return solid;
  }

  /** Free what the model still holds that is not in the scene (the slots that upgrades have taken out). */
  dispose() { for (const slot of this.detached) this.slots.get(slot)?.traverse(o => { (o as THREE.Mesh).geometry?.dispose(); }); this.detached.clear(); }
}

let blockMaterial: THREE.MeshStandardMaterial | undefined;
/** Limestone as a whole wall shows it: the native game's photo for it has the joints between the blocks. */
function blocks() {
  if (!blockMaterial) {
    blockMaterial = landmarkMats().limestone.clone();
    blockMaterial.map = named('ashlar', blockMaterial.map!.clone());
  }
  return blockMaterial;
}
/** Cut stone in the native game: whole walls show courses of blocks, while sills, arches and blocks modelled one by one show the face of a single stone. */
function dressStone(g: THREE.Group, b: B) {
  const { limestone } = landmarkMats(), plain: THREE.Material[] = [M().stoneMat, b.stoneMat, limestone], size = new THREE.Vector3();
  g.traverse(o => {
    if (!(o instanceof THREE.Mesh) || !plain.includes(o.material)) return;
    if (!o.geometry.boundingBox) o.geometry.computeBoundingBox();
    const edges = o.geometry.boundingBox!.getSize(size).multiply(o.scale);
    const [longest, middle] = [edges.x, edges.y, edges.z].sort((x, y) => y - x);
    o.material = longest > 1.5 && middle > 0.8 ? blocks() : limestone;
  });
}
export function buildModel(kind: number, tier: number, banner = 0x2f5fa8, seed = 0, opts = 0, flag?: Flag, baked = true, foreign: Flag[] = [], roof = 0, inWall = false, nativeCropRows = false, nativeParts?: BuildingParts) {
  const m = new BuildingModel(kind, tier, banner, seed, flag, baked, foreign, roof, inWall, nativeCropRows, nativeParts);
  m.setOptions(opts);
  return m.group;
}

// ---------- optional design upgrades ----------
/** Option bits per building: 0-3 are open early, 4-7 are the second tier that needs a better building tier (see catalog.rs). */
const OPT_BITS = 8;
/** Each building can take up to four optional upgrades (see the catalog) that change its look a little: a chimney, a banner, a barn, hoardings, turrets. Every extra is placed
 *  on a spot that is checked against what the building already has, so an addition never grows through a wall, a roof or another addition. */
/** One optional upgrade of a building, drawn into its own group `b` (see BuildingModel). Where it goes is worked out from the bare building, never from the other upgrades, so each can be
 *  added or taken away on its own and the result is the same whatever the order. */
interface OptionCtx { solid: THREE.Box3[]; all: THREE.Box3; cx: number; cz: number; hw: number; hd: number; reach: number; top: number; seed: number; tier: number; opts: number; slots: Map<string, THREE.Group> }
/** Where the fishing hut's land ends in its model frame (+x is towards the water): the jetty starts here, so nothing but the jetty goes past it. */
const hutLandX = (tier: number) => (3.0 + tier * 0.3) / 2 - 0.45;
/** How far past its fields a farm's yard reaches: the footprint and the levelled ground (FARM_YARD in lib.rs) include it, so the extras stand on flat ground that is the farm's own. */
const FARM_YARD = 5.0;
/** The ground a farm's crop fields cover at a tier (a box round all of them, as in the `farm` model): the design extras stand outside it. */
const farmFields = (t: number) => new THREE.Box3(new THREE.Vector3(-5.2, 0, -2.8), new THREE.Vector3(t >= 1 ? 10.4 : 5.2, 1, t >= 2 ? 10.3 : 6.0));
/** Where the parts of a village house are at each tier (the numbers of the `house` model): what the design options attach to. The ridge runs along x for the two low tiers (the long eave side faces
 *  the front, +z) and along z for the two brick tiers (a gable end faces the front). `foot` is how far the stone footing sticks out past the wall; `eaveY` and `ridgeY` bound the roof and `e` is its half span
 *  (overhang included), so `roofY(u)` is the height of the roof surface at distance `u` from the ridge. */
function houseGeo(t: number) {
  const w = [4.0, 4.3, 4.7, 5.3][t], d = [3.2, 3.4, 3.6, 3.8][t], rx = t < 2;
  const eaveY = [1.7, 4.37, 4.55, 5.4][t], h = [2.1, 2.0, 2.2, 2.6][t], o = [0.6, 0.5, 0.45, 0.5][t];
  const len = rx ? (t === 1 ? w + 0.7 : w) : d, span = rx ? (t === 1 ? d + 0.7 : d) : w, e = span / 2 + o;
  return { w, d, rx, eaveY, h, o, len, e, ridgeY: eaveY + h, foot: [0.1, 0.15, 0.15, 0.2][t], roofY: (u: number) => eaveY + h * Math.max(0, 1 - Math.abs(u) / e) };
}

/** One design option of a village house. Every part is built against something real: a wall, the roof surface or the ground at the foot of the house, using the numbers of `houseGeo`, so nothing
 *  hangs in the air, and the options sit in places of their own (ridge: chimney and dovecote; front slope: loft; end of the roof: carved gable; side wall: woodshed and cellar; back: garden). */
function houseOption(b: B, bit: number, c: OptionCtx) {
  const m = M(), t = c.tier, g = houseGeo(t), { w, d, rx, eaveY, h, o, len, e, ridgeY, foot, roofY } = g;
  /** (along the ridge, across it) to (x, z), and a box laid out the same way. */
  const P = (s: number, u: number): [number, number] => rx ? [s, u] : [u, s];
  const bx = (ds: number, dh: number, du: number, mat: THREE.Material, s: number, y: number, u: number) => { const [x, z] = P(s, u); return rx ? b.box(ds, dh, du, mat, x, y, z) : b.box(du, dh, ds, mat, x, y, z); };
  /** A plant of loose leaves with a few flowers in it (`k` picks their colour). */
  const FLOWERS = [0xd9404f, 0xf2c14e, 0xf4f1e8, 0xc862b8];
  const plant = (x: number, y: number, z: number, spread: number, height: number, k: number, leaf = 0.3) => b.underplant(x, y, z, spread, height, 7 + k + x * 3.1 + y, FLOWERS[k % 4], false, leaf);
  /** A flower box hung under a front window: a trough with leaves and blooms. */
  const windowBox = (x: number, y: number, zFace: number, wid: number) => {
    const z = zFace + 0.16; b.box(wid, 0.2, 0.3, m.darkwood, x, y, z); b.box(wid - 0.08, 0.05, 0.22, m.soil, x, y + 0.2, z);
    const n = Math.round(wid / 0.28); for (let i = 0; i < n; i++) plant(x - wid / 2 + 0.14 + i * ((wid - 0.28) / Math.max(1, n - 1)), y + 0.18, z, 0.16, 0.24, i + (zFace > 2 ? 1 : 0));
  };
  const pot = (x: number, z: number, k: number) => { b.cyl(0.2, 0.15, 0.32, m.clay, x, 0, z, 10); plant(x, 0.28, z, 0.22, 0.36, k, 0.34); };
  const roofMat = t === 0 ? m.thatch : t === 1 ? m.tile : m.slate, dormerRoof = t === 1 ? m.slate : m.tile;   // (a dormer roof never matches the roof it grows out of)
  switch (bit) {
    case 0: {   // a second chimney on the ridge, its foot sunk in the roof
      const [x, z] = P(-0.32 * len, 0), y = ridgeY - 0.55;
      b.chimney(x, y, z, 1.75, m.brick); b.box(0.8, 0.12, 0.8, m.darkstone, x, y + 1.75, z); b.box(0.9, 0.14, 0.9, m.darkstone, x, ridgeY - 0.12, z);
      b.cyl(0.1, 0.12, 0.32, m.clay, x - 0.12, y + 1.87, z - 0.12, 8); b.cyl(0.1, 0.12, 0.26, m.clay, x + 0.14, y + 1.87, z + 0.12, 8);
      break;
    }
    case 1: {   // window boxes under the front windows and pots by the door
      const wins = ([
        [[-0.22 * w, 0.42, d / 2 + 0.03, 0.72]],
        [[0.2 * w, 0.7, d / 2 + 0.05, 0.62], [-0.25 * w, 2.72, d / 2 + 0.4, 0.82], [0.25 * w, 2.72, d / 2 + 0.4, 0.82]],
        [[-0.3 * w, 1.13, d / 2 + 0.1, 0.95], [0.3 * w, 1.13, d / 2 + 0.1, 0.95], [-0.3 * w, 2.9, d / 2 + 0.1, 0.95], [0.3 * w, 2.9, d / 2 + 0.1, 0.95]],
        [[-0.32 * w, 1.27, d / 2 + 0.1, 1.05], [0.32 * w, 1.27, d / 2 + 0.1, 1.05], [-0.32 * w, 3.03, d / 2 + 0.1, 1.05], [0.32 * w, 3.03, d / 2 + 0.1, 1.05]],
      ] as [number, number, number, number][][])[t];
      for (const [x, y, zf, wid] of wins) windowBox(x, y, zf, wid);
      const door = [0.2 * w, -0.22 * w, 0, 0][t], pz = d / 2 + 0.35;
      if (t < 2) pot(door + (t === 0 ? 0.75 : 0.8), pz - 0.05, 1); else { pot(-(t === 2 ? 0.85 : 1.0), pz, 0); pot(t === 2 ? 0.85 : 1.0, pz, 2); }
      break;
    }
    case 2: {   // a lean-to against the end wall with a stack of logs under it
      const xw = w / 2 + foot, D = 1.35, hs = [1.3, 2.0, 2.0, 2.2][t], drop = 0.42, z0 = 0, W = 2.4, mat = t === 0 ? m.thatch : roofMat;
      const ang = Math.atan(drop / (D + 0.15));
      b.box(Math.hypot(D + 0.15, drop), 0.1, W + 0.2, mat, xw + (D + 0.15) / 2 - 0.05, hs - drop / 2 - 0.05, z0).rotation.z = -ang;
      for (const sz of [-1, 1]) b.box(0.12, hs - drop, 0.12, m.darkwood, xw + D, 0, z0 + sz * (W / 2 - 0.05));
      b.box(0.1, 0.1, W, m.darkwood, xw + D, hs - drop - 0.1, z0); b.box(0.1, 0.1, W, m.darkwood, xw + 0.05, hs - 0.15, z0);
      for (let row = 0; row < 3; row++) for (let k = 0; k < 4 - row; k++) b.logH(W - 0.3, 0.13, m.bark, xw + 0.2 + k * 0.28 + row * 0.14, 0.14 + row * 0.25, z0, 'z');
      b.cyl(0.22, 0.24, 0.34, m.bark, xw + 0.95, 0, z0 + W / 2 - 0.1, 10); b.box(0.06, 0.55, 0.06, m.darkwood, xw + 0.95, 0.34, z0 + W / 2 - 0.1);
      break;
    }
    case 3: {   // a dovecote on the ridge: a plastered box on the ridge beam under a tiled cap, doves on the ridge
      const s = [1.2, 0.48, 0.3 * len, 0.3 * len][t], [x, z] = P(s, 0), y = ridgeY - 0.5, sz = 0.8;
      b.box(sz, 1.2, sz, m.plaster, x, y, z); b.box(sz + 0.14, 0.1, sz + 0.14, m.darkwood, x, y + 1.2, z); b.pyramid(sz + 0.4, sz + 0.4, 0.55, m.tile, x, y + 1.3, z); b.sphere(0.08, m.gold, x, y + 1.9, z);
      for (const q of [1, -1]) { const [fx, fz] = rx ? [0, q * (sz / 2 + 0.03)] : [q * (sz / 2 + 0.03), 0]; const hole = b.box(rx ? 0.22 : 0.06, 0.26, rx ? 0.06 : 0.22, m.door, x + fx, y + 0.65, z + fz); void hole; b.box(rx ? 0.4 : 0.14, 0.05, rx ? 0.14 : 0.4, m.darkwood, x + fx * 1.8, y + 0.52, z + fz * 1.8); }
      for (const ds of [0.75, 1.15]) { const [dx, dz] = P(s + ds * (s > 0 ? 1 : 1), 0), dy = ridgeY + 0.1; b.sphere(0.12, m.dove, dx, dy, dz); b.box(rx ? 0.22 : 0.08, 0.06, rx ? 0.08 : 0.22, m.dove, dx + (rx ? 0.12 : 0), dy, dz + (rx ? 0 : 0.12)); }
      break;
    }
    case 4: {   // a loft dormer on the front slope: its foot is in the roof, so it grows out of it
      const s = [0, -0.5, -0.28 * len, -0.28 * len][t], uf = 0.62 * e, y = roofY(uf) - 0.15, hh = 1.0, depth = 0.95, wid = 1.1, uc = uf - depth / 2;
      bx(wid, hh, depth, m.plaster, s, y, uc);
      const [rx0, rz0] = P(s, uf + 0.035); if (rx) b.window(rx0, y + 0.55, rz0, 0, 0.4, 0.45); else b.window(rx0, y + 0.55, rz0, Math.PI / 2, 0.4, 0.45);
      const [gx, gz] = P(s, uc - 0.1), gabl = rx ? b.gableZ(1.3, wid + 0.1, 0.55, dormerRoof, gx, y + hh, gz, 0.15) : b.gable(1.3, wid + 0.1, 0.55, dormerRoof, gx, y + hh, gz, 0.15);
      void gabl; bx(wid + 0.3, 0.1, 0.22, m.stoneMat, s, y - 0.02, uf + 0.08);
      break;
    }
    case 5: {   // a kitchen garden behind the house: three raised beds of cabbages, beans and herbs
      const zc = -(d / 2 + foot + 0.85), xs = [-0.8, 0.35, 1.5];
      for (const [i, x] of xs.entries()) {
        b.box(1.0, 0.24, 1.1, m.soil, x, 0, zc);
        for (const sx of [-1, 1]) b.box(0.06, 0.34, 1.16, m.wood, x + sx * 0.52, 0, zc); for (const sz of [-1, 1]) b.box(1.04, 0.34, 0.06, m.wood, x, 0, zc + sz * 0.56);
        if (i === 0) for (const px of [-0.25, 0.25]) for (const pz of [-0.28, 0.28]) b.underplant(x + px, 0.2, zc + pz, 0.2, 0.2, i + px * 5 + pz * 9, 0x9db56a, false, 0.62);
        if (i === 1) { for (const px of [-0.4, 0.4]) b.cyl(0.03, 0.03, 1.3, m.darkwood, x + px, 0.2, zc); b.box(0.9, 0.04, 0.04, m.darkwood, x, 1.42, zc); for (const px of [-0.28, 0.28]) b.underplant(x + px, 0.22, zc, 0.2, 1.25, 3 + px, 0xf4f1e8, false, 0.5); }
        if (i === 2) for (let k = 0; k < 5; k++) { const px = x + ((k % 3) - 1) * 0.3, pz = zc + (k < 3 ? -0.25 : 0.25); plant(px, 0.2, pz, 0.14, 0.24, k, 0.26); }
      }
      break;
    }
    case 6: {   // a carved and painted gable end on the front-facing end of the roof: scalloped bargeboards, a tie beam, half a sun rising from it
      const end = len / 2 + o + 0.05, ang = Math.atan(h / e), L = Math.hypot(e, h) * 0.98;
      const face = (lat: number, y: number, tw: number, th: number, mat: THREE.Material, rot = 0) => rx ? (() => { const q = b.box(0.12, th, tw, mat, end, y - th / 2, lat); q.rotation.x = rot; return q; })() : (() => { const q = b.box(tw, th, 0.12, mat, lat, y - th / 2, end); q.rotation.z = rot; return q; })();
      const paint = (color: number) => new THREE.MeshStandardMaterial({ color, roughness: 0.85 }), oxide = paint(0x74352a), ochre = paint(0xb58a45), turn = rx ? -1 : 1;
      for (const sd of [-1, 1]) {
        const slope = -sd * ang, down = [Math.sin(slope), -Math.cos(slope)] as const, n = Math.round(L / 0.34);
        face(sd * e / 2, eaveY + h / 2 - 0.1, L, 0.2, oxide, turn * slope);
        for (let i = 0; i < n; i++) {   // the carved lower edge
          const s = ((i + 0.5) / n - 0.5) * L * 0.94;
          face(sd * e / 2 + Math.cos(slope) * s + down[0] * 0.1, eaveY + h / 2 - 0.1 + Math.sin(slope) * s + down[1] * 0.1, 0.15, 0.15, oxide, turn * (slope + Math.PI / 4));
        }
      }
      const beam = eaveY + h * 0.3; face(0, beam, e * 1.36, 0.16, m.darkwood);
      for (let i = 0; i < 7; i++) {   // the rays, longer in turn
        const a = (i + 0.5) / 7 * Math.PI, ray = i % 2 ? 0.34 : 0.42;
        face(Math.cos(a) * (0.17 + ray / 2), beam + 0.08 + Math.sin(a) * (0.17 + ray / 2), ray, 0.07, ochre, turn * a);
      }
      const sun = rx ? b.cyl(0.17, 0.17, 0.15, ochre, end, beam + 0.02, 0, 14) : b.cyl(0.17, 0.17, 0.15, ochre, 0, beam + 0.02, end, 14); if (rx) sun.rotation.z = Math.PI / 2; else sun.rotation.x = Math.PI / 2;
      break;
    }
    case 7: {   // a cellar hatch against the back-left wall: stepped stone cheeks, sloping doors and a barrel
      const xw = -(w / 2 + foot), z0 = t === 3 ? 0.95 : -0.55, step = [0.85, 0.6, 0.35];
      for (const sz of [-1, 1]) for (const [i, hh] of step.entries()) b.box(0.43, hh, 0.16, m.stone, xw - 0.215 - i * 0.43, 0, z0 + sz * 0.7);
      const ang = Math.atan(0.5 / 1.3);
      for (const sz of [-1, 1]) { const door = b.box(Math.hypot(1.3, 0.5), 0.07, 0.62, m.darkwood, xw - 0.65, 0.86 - 0.25 + 0.01, z0 + sz * 0.32); door.rotation.z = ang; b.box(0.5, 0.03, 0.08, m.iron, xw - 0.4, 0.74, z0 + sz * 0.32).rotation.z = ang; }
      const bz = z0 + (t === 3 ? 1.05 : -1.05); b.cyl(0.3, 0.3, 0.6, m.wood, xw - 0.5, 0, bz, 12); for (const y of [0.12, 0.42]) b.cyl(0.315, 0.315, 0.04, m.iron, xw - 0.5, y, bz, 12);
      break;
    }
  }
}

function addOption(b: B, kind: number, bit: number, c: OptionCtx) {
  const m = M(), { all, cx, cz, hw, hd, reach, seed } = c, solid = c.solid;
  const top = c.top;
  /** A free spot (centre) for a w x d x h item standing on the ground at height y0: the first place on a widening spiral round the building that touches nothing. */
  const ff = kind === 1 ? farmFields(c.tier) : null, fc = ff ? ff.getCenter(new THREE.Vector3()) : null, fr = ff ? Math.hypot((ff.max.x - ff.min.x) / 2, (ff.max.z - ff.min.z) / 2) : 0;
  const spot = (w: number, d: number, h: number, y0 = 0): [number, number] | null => {
    for (let k = 0; k < (kind === 1 ? 520 : 90); k++) {
      const a = seed * 0.83 + bit * 1.7 + k * 0.62, rad = kind === 49 ? 20 + k * 0.45 : kind === 1 ? fr * 0.7 + k * 0.05 : Math.max(hw, hd) * 0.55 + k * 0.1;   // (the embassy's extras stand outside its wall, never in the courtyard)
      if (rad > (kind === 1 ? fr + FARM_YARD + 1 : reach * 1.25 + 2.2)) break;
      const x = (kind === 1 ? fc!.x : cx) + Math.cos(a) * rad, z = (kind === 1 ? fc!.z : cz) + Math.sin(a) * rad, bb = new THREE.Box3(new THREE.Vector3(x - w / 2 - 0.12, y0, z - d / 2 - 0.12), new THREE.Vector3(x + w / 2 + 0.12, y0 + h, z + d / 2 + 0.12));
      if (kind === 1 && (bb.min.x < ff!.min.x - FARM_YARD || bb.max.x > ff!.max.x + FARM_YARD || bb.min.z < ff!.min.z - FARM_YARD || bb.max.z > ff!.max.z + FARM_YARD || (bb.max.x > ff!.min.x - 0.3 && bb.min.x < ff!.max.x + 0.3 && bb.max.z > ff!.min.z - 0.3 && bb.min.z < ff!.max.z + 0.3) || (bb.max.x > -2.6 && bb.min.x < 0.2 && bb.min.z < -5.5))) continue;   // a farm's extras stand in the yard round its fields, never on the fields, and never on the strip where its road leaves the barn
      if (kind === 49 && Math.abs(x) < 16 + w / 2 + 1.2 && Math.abs(z) < 18 + d / 2 + 1.2) continue;
      if (kind === 29 && x + w / 2 + 0.4 > 3.0) continue;   // the watermill's extras stay on the land side, never by the wheel
      if (kind === 41 && x + w / 2 + 1.0 > hutLandX(c.tier)) continue;   // the fishing hut's extras stay on the land side, behind the jetty's start (never on the jetty or over the water)
      if (solid.some(s => s.intersectsBox(bb))) continue;
      solid.push(bb); return [x, z];
    }
    return null;
  };
  /** The height of the highest broad part of the building at (x, z): where something can really stand (not on a flagpole or a chimney). */
  const surf = (x: number, z: number) => { let y = 0; for (const s of solid) if (s.max.x - s.min.x > 0.8 && s.max.z - s.min.z > 0.8 && x >= s.min.x && x <= s.max.x && z >= s.min.z && z <= s.max.z) y = Math.max(y, s.max.y); return y; };
  const pole = (h: number) => { const p = spot(0.5, 0.5, h); if (p) b.flag(p[0], 0, p[1], h); };
  const lantern = () => { const p = spot(0.4, 0.4, 1.7); if (p) { b.cyl(0.05, 0.06, 1.5, m.darkwood, p[0], 0, p[1], 6); b.box(0.24, 0.3, 0.24, m.glow, p[0], 1.45, p[1]); b.pyramid(0.34, 0.34, 0.2, m.iron, p[0], 1.75, p[1]); } };
  const awning = () => { const p = spot(2.2, 1.5, 2.2); if (p) { b.cyl(0.05, 0.05, 2.0, m.darkwood, p[0] - 1.0, 0, p[1] - 0.6, 6); b.cyl(0.05, 0.05, 2.0, m.darkwood, p[0] + 1.0, 0, p[1] - 0.6, 6); b.cyl(0.04, 0.04, 1.4, m.darkwood, p[0] - 1.0, 0, p[1] + 0.6, 6); b.cyl(0.04, 0.04, 1.4, m.darkwood, p[0] + 1.0, 0, p[1] + 0.6, 6); const c = b.box(2.3, 0.07, 1.5, m.canvas[0], p[0], 1.95, p[1]); c.rotation.x = 0.12; } };
  const footing = () => { if (kind === 29) { const W = 4.2 + c.tier * 0.5; b.box(W + 0.5, 0.3, 3.6 + 0.5, m.stone, 0, 0, 0).name = 'optfooting'; return; }   // the watermill's stone footing lies under the house only, never on towards the wheel
    if (kind === 41) { const W = 3.0 + c.tier * 0.3, back = -0.6 - (W + 0.7) / 2; b.box(hutLandX(c.tier) - back, 0.3, 2.6 + 0.7, m.stone, (hutLandX(c.tier) + back) / 2, 0, 0); return; } b.box(hw * 2 + 0.5, 0.3, hd * 2 + 0.5, m.stone, cx, 0, cz); };
  const ring = (rad: number, y: number, h: number, mat: THREE.Material, n = 16) => { for (let i = 0; i < n; i++) { const a = (i / n) * Math.PI * 2; const p = b.box(2 * Math.PI * rad / n + 0.1, h, 0.35, mat, cx + Math.cos(a) * rad, y, cz + Math.sin(a) * rad); p.rotation.y = -a + Math.PI / 2; } };
  const generic = (bit: number) => { if (bit === 0) pole(2.8); else if (bit === 1) { lantern(); lantern(); } else if (bit === 2) awning(); else if (bit === 3) footing(); };
  const has = (n: number) => n === bit;
  switch (kind) {
    case 47:
      if (bit === 0) {
        for (const x of [-2.32, 2.32]) {
          b.box(0.6, 0.46, 0.22, m.darkwood, x, 1.44, -2.45);
          b.box(0.76, 0.12, 0.31, m.wood, x, 1.84, -2.43);
          b.box(0.07, 0.8, 0.08, m.iron, x + 0.22, 0.96, -2.28);
        }
      }
      if (bit === 1) {   // swift horses: a gilded horse weathervane on the ridge and a golden horseshoe over the stalls
        b.cyl(0.04, 0.05, 1.3, m.iron, 0, 4.5, 0, 6); b.box(0.9, 0.22, 0.05, m.gold, 0.15, 5.45, 0); b.box(0.22, 0.4, 0.05, m.gold, 0.5, 5.35, 0); b.box(0.5, 0.1, 0.05, m.iron, -0.55, 5.5, 0);
        for (const s of [-1, 1]) b.box(0.12, 0.5, 0.06, m.gold, s * 0.28, 2.0, 2.72);
        b.box(0.68, 0.12, 0.06, m.gold, 0, 2.0, 2.72);
      }
      if (bit === 2) {   // courier horses: a hitching rail with saddles and a water bucket
        const p = spot(3.2, 0.7, 1.5);
        if (p) {
          for (const dx of [-1.4, 1.4]) b.box(0.14, 1.2, 0.14, m.darkwood, p[0] + dx, 0, p[1]);
          b.box(3.1, 0.12, 0.12, m.darkwood, p[0], 1.0, p[1]);
          const leather = new THREE.MeshStandardMaterial({ color: 0x7a4a26, roughness: 0.9 });
          for (const dx of [-0.7, 0.7]) { b.box(0.6, 0.12, 0.34, leather, p[0] + dx, 1.12, p[1]); b.box(0.5, 0.3, 0.3, leather, p[0] + dx, 0.7, p[1] + 0.25); }
          b.cyl(0.22, 0.17, 0.4, m.wood, p[0] + 1.0, 0, p[1] + 0.5, 10);
        }
      }
      if (bit === 3) {   // warhorses: a training ring with a post and a straw knight to charge at
        const p = spot(3.6, 3.6, 1.7);
        if (p) {
          const n = 12;
          for (let i = 0; i < n; i++) { const a = i / n * Math.PI * 2, x = p[0] + Math.cos(a) * 1.7, z = p[1] + Math.sin(a) * 1.7; b.box(0.14, 1.1, 0.14, m.darkwood, x, 0, z); const r = b.box(2 * Math.PI * 1.7 / n + 0.05, 0.1, 0.1, m.wood, x, 0.8, z); r.rotation.y = -a - Math.PI / 2; }
          b.cyl(0.07, 0.09, 1.7, m.darkwood, p[0], 0, p[1], 6); b.box(0.8, 0.12, 0.12, m.darkwood, p[0], 1.2, p[1]); b.sphere(0.2, m.hay, p[0], 1.65, p[1]); b.box(0.35, 0.5, 0.2, m.hay, p[0], 0.8, p[1]);
        }
      }
      break;
    case 49:
      if (bit === 0) {   // merchants' hall: a timber hall with a thatched roof, crates and sacks at the door
        const p = spot(3.6, 2.6, 2.9);
        if (p) {
          b.box(3.4, 2.0, 2.4, m.wood, p[0], 0, p[1]); b.gable(3.6, 2.6, 1.1, m.thatch, p[0], 2.0, p[1], 0.3); b.box(1.0, 1.5, 0.1, m.door, p[0], 0, p[1] + 1.22);
          for (let i = 0; i < 3; i++) b.box(0.5, 0.45, 0.5, m.darkwood, p[0] - 1.2 + i * 0.6, 0, p[1] + 1.55);
          b.sphere(0.32, m.hay, p[0] + 1.2, 0.3, p[1] + 1.5);
        }
      }
      if (bit === 1) {   // herald's tower: a tall round tower with a balcony for the trumpeters, a pointed roof and a flag
        const p = spot(2.6, 2.6, 7.4);
        if (p) {
          b.cyl(1.0, 1.25, 6.0, m.stone, p[0], 0, p[1], 14); b.cyl(1.45, 1.45, 0.3, m.darkstone, p[0], 5.0, p[1], 14);
          b.cone(1.2, 2.2, m.slate, p[0], 6.0, p[1], 14); b.box(0.4, 0.8, 0.06, m.glass, p[0], 3.0, p[1] + 1.05);
          for (let i = 0; i < 8; i++) { const a = i / 8 * Math.PI * 2; b.box(0.12, 0.5, 0.12, m.stone, p[0] + Math.cos(a) * 1.4, 5.3, p[1] + Math.sin(a) * 1.4); }
          b.flag(p[0], 8.0, p[1], 1.8, 1.1);
        }
      }
      if (bit === 2) {   // chancery: a plaster office with a tiled roof, lit windows and a lectern
        const p = spot(3.4, 2.6, 3.0);
        if (p) {
          b.box(3.2, 2.2, 2.4, m.plaster, p[0], 0, p[1]); b.gable(3.2, 2.4, 1.2, m.tile, p[0], 2.2, p[1], 0.3); b.box(0.9, 1.5, 0.1, m.door, p[0], 0, p[1] + 1.22);
          for (const dx of [-1.1, 1.1]) b.box(0.55, 0.6, 0.06, m.glow, p[0] + dx, 1.0, p[1] + 1.23);
          b.box(0.6, 0.1, 0.4, m.darkwood, p[0] - 1.9, 0.9, p[1] + 1.0); b.box(0.1, 0.9, 0.1, m.darkwood, p[0] - 1.9, 0, p[1] + 1.0);
        }
      }
      if (bit === 3) {   // carriage house: an open shed with a garlanded wedding carriage under it
        const p = spot(3.6, 3.0, 2.8);
        if (p) {
          for (const [dx, dz] of [[-1.6, -1.2], [1.6, -1.2], [-1.6, 1.2], [1.6, 1.2]]) b.box(0.16, 2.3, 0.16, m.darkwood, p[0] + dx, 0, p[1] + dz);
          b.gable(3.6, 3.0, 0.9, m.tile, p[0], 2.3, p[1], 0.2);
          const body = new THREE.MeshStandardMaterial({ color: 0xe9e0c8, roughness: 0.7 }), rose = new THREE.MeshStandardMaterial({ color: 0xd9788a, roughness: 0.8 });
          b.box(1.5, 0.5, 0.7, m.darkwood, p[0], 0, p[1]); b.box(1.7, 0.7, 0.9, body, p[0], 0.5, p[1]); b.box(1.8, 0.1, 1.0, m.gold, p[0], 1.15, p[1]); b.box(1.7, 0.18, 0.12, rose, p[0], 0.95, p[1] + 0.48);
          for (const [dx, dz] of [[-0.65, 0.55], [0.65, 0.55], [-0.65, -0.55], [0.65, -0.55]]) { const w = b.cyl(0.3, 0.3, 0.1, m.darkwood, p[0] + dx, 0.3, p[1] + dz, 12); w.rotation.x = Math.PI / 2; }
        }
      }
      break;
    case 0: houseOption(b, bit, c); break;   // house: see houseOption
    case 1: // farm
      if (has(0)) { const p = spot(1.2, 1.2, 2.1, 0); if (p) { b.cyl(0.05, 0.05, 1.9, m.darkwood, p[0], 0, p[1], 6); const arm = b.box(1.2, 0.07, 0.07, m.darkwood, p[0], 1.45, p[1]); arm.rotation.y = 0.4; b.sphere(0.2, m.hay, p[0], 1.95, p[1]); b.pyramid(0.6, 0.6, 0.3, m.darkwood, p[0], 2.1, p[1]); } }
      if (has(1)) for (let i = 0; i < 2; i++) { const p = spot(1.5, 1.5, 1.4); if (p) b.haystack(p[0], p[1], seed + i * 2.7); }
      if (has(2)) { const f = farmFields(c.tier), fw = f.max.x - f.min.x, fx = (f.min.x + f.max.x) / 2, fz = f.max.z + 0.5, n = Math.ceil(fw / 0.9); for (let i = 0; i <= n; i++) b.box(0.1, 0.9, 0.1, m.darkwood, f.min.x + i * fw / n, 0, fz); b.box(fw, 0.08, 0.06, m.wood, fx, 0.55, fz); b.box(fw, 0.08, 0.06, m.wood, fx, 0.8, fz); }   // (along the front edge of the fields)
      if (has(3)) { const p = spot(3.4, 2.6, 3.4); if (p) { b.box(3.2, 2.0, 2.4, m.wood, p[0], 0, p[1]); b.gable(3.4, 2.6, 1.4, m.thatch, p[0], 2.0, p[1], 0.3); b.box(1.2, 1.6, 0.1, m.door, p[0], 0, p[1] + 1.22); } }
      // second tier: windmill, granary, orchard, bee skeps
      if (has(4)) { const p = spot(2.6, 2.6, 5.4); if (p) { b.cyl(0.9, 1.3, 3.0, m.plaster, p[0], 0, p[1], 10); b.cone(1.1, 1.0, m.thatch, p[0], 3.0, p[1], 10); b.sails(p[0], 2.6, p[1] + 1.2, 1.8); b.cyl(0.1, 0.1, 0.4, m.darkwood, p[0], 2.5, p[1] + 1.0, 6).rotation.x = Math.PI / 2; b.box(0.7, 1.1, 0.1, m.door, p[0], 0, p[1] + 1.25); } }
      if (has(5)) { const p = spot(2.2, 1.8, 2.6); if (p) { for (const dx of [-0.8, 0.8]) for (const dz of [-0.55, 0.55]) b.cyl(0.18, 0.22, 0.45, m.stone, p[0] + dx, 0, p[1] + dz, 8); b.box(2.0, 1.2, 1.6, m.wood, p[0], 0.45, p[1]); b.gable(2.2, 1.8, 0.8, m.thatch, p[0], 1.65, p[1], 0.3); b.box(0.6, 0.8, 0.1, m.door, p[0], 0.45, p[1] + 0.82); } }
      if (has(6)) for (let i = 0; i < 3; i++) { const p = spot(1.5, 1.5, 2.6); if (p) { b.tree(1, 0.3, p[0], 0, p[1], i * 2.3); for (let k = 0; k < 4; k++) b.sphere(0.1, new THREE.MeshStandardMaterial({ color: 0xd8402f }), p[0] + Math.cos(k * 1.6) * 0.7, 1.4 + (k % 2) * 0.35, p[1] + Math.sin(k * 1.6) * 0.7); } }
      if (has(7)) { const p = spot(1.9, 0.9, 1.3); if (p) { b.box(1.8, 0.1, 0.6, m.wood, p[0], 0.55, p[1]); for (const dx of [-0.8, 0.8]) b.box(0.1, 0.55, 0.5, m.darkwood, p[0] + dx, 0, p[1]); for (let k = 0; k < 3; k++) { b.dome(0.28, m.hay, p[0] - 0.55 + k * 0.55, 0.65, p[1], 1.1); b.cyl(0.1, 0.1, 0.1, m.hay, p[0] - 0.55 + k * 0.55, 0.9, p[1], 6); } } }
      break;
    case 3: case 26: { // tower, keep
      const R = Math.max(hw, hd);
      const bit = (n: number) => has(n);
      if (bit(1)) {   // wooden hoardings hang from the parapet, never above the roofs
        const wt = (kind === 26 ? [6.4, 8.9, 11.5, 14.1] : [5.2, 4.6, 7.3, 9.1])[b.t];
        if (kind === 3) { const rr = [1.9, 2.3, 2.3, 2.7][b.t]; ring(rr, wt - 1.7, 1.1, m.wood, 20); ring(rr, wt - 0.6, 0.12, m.darkwood, 20); }
        else { const half = b.t === 0 ? 2.5 : ([5.2, 7.2, 8.4, 9.4][b.t] + 0.8) / 2 + 0.3, len = half * 2 - 0.4; for (const [x, z, rot] of [[0, half, 0], [0, -half, 0], [half, 0, 1], [-half, 0, 1]] as const) { const p1 = b.box(len, 1.1, 0.35, m.wood, x, wt - 1.7, z), p2 = b.box(len, 0.12, 0.45, m.darkwood, x, wt - 0.6, z); if (rot) { p1.rotation.y = p2.rotation.y = Math.PI / 2; } } }
      }
      if (kind === 3 && bit(2)) {   // a spire takes the place of the roof: the same footing, but steep and tall, ending in a gilded tip
        const info = c.slots.get('roof')?.userData.info as { shape: string; w?: number; r?: number; y: number; h: number; flag?: number } | undefined;
        if (info) {
          const h2 = info.h * 2.4 + 1.2, apex = info.y + h2;
          if (info.shape === 'pyramid') b.pyramid(info.w!, info.w!, h2, m.slate, 0, info.y, 0); else b.cone(info.r!, h2, m.slate, 0, info.y, 0, 12);
          b.cone(0.1, 0.7, m.gold, 0, apex - 0.2, 0, 6); b.sphere(0.2, m.gold, 0, apex - 0.28, 0);
          if (info.flag) b.flag(0, apex + 0.3, 0, 2.2);   // (a great tower flies its flag from the spire)
        }
      }
      if (kind === 26 && bit(2)) {
        if (b.t < 2) for (const sx of [-1, 1]) for (const sz of [-1, 1]) { const tx = cx + sx * (hw - 0.2), tz = cz + sz * (hd - 0.2); b.cyl(1.0, 1.1, top + 0.8, m.stone, tx, 0, tz, 12); b.cone(1.3, 1.9, m.slate, tx, top + 0.8, tz, 12); }
        else { const w = [5.2, 7.2, 8.4, 9.4][b.t], wt = [6.4, 8.9, 11.5, 14.1][b.t]; for (const [tx, tz] of [[w / 2 + 0.45, 0], [-w / 2 - 0.45, 0], [0, w / 2 + 0.45], [0, -w / 2 - 0.45]] as const) { b.cyl(0.75, 0.85, wt - 0.6, m.stone, tx, -0.3, tz, 10); b.cone(1.0, 1.5, m.slate, tx, wt - 0.9, tz, 10); } }   // the corners already have towers: these stand halfway along each wall
      }
      if (bit(0)) {
        if (kind === 3) {   // the standard flies from the highest point: the roof's apex, or the tip of the spire when there is one
          const info = c.slots.get('roof')?.userData.info as { y: number; h: number } | undefined, spire = (c.opts & 4) !== 0;
          if (info) b.flag(0, info.y + (spire ? info.h * 2.4 + 1.2 : info.h) - 0.1, 0, 2.6);
        } else b.flag(cx, top, cz, 2.6);
      }
      if (kind === 3 && bit(6) && b.t >= 1) {   // ivy up the round stone shaft, all round but over the door
        const [rt, rb, H, y0] = b.t === 1 ? [1.7, 1.9, 4.6, -0.2] : b.t === 2 ? [1.8, 2.15, 7.2, -0.3] : [2.2, 2.55, 9, -0.3];
        const rAt = (h: number) => rb + (rt - rb) * (h - y0) / H, gap = 0.5, a0 = Math.PI / 2 + gap, span = Math.PI * 2 - 2 * gap, rm = (rt + rb) / 2;
        b.ivy({
          width: span * rm, height: (b.t === 1 ? 4.2 : H - 0.9),
          at: (s, h) => { const a = a0 + s / rm, r = rAt(h); return [Math.cos(a) * r, h, Math.sin(a) * r]; },
          out: s => { const a = a0 + s / rm; return [Math.cos(a), Math.sin(a)]; },
        }, 3.1 + b.t);
      }
      if (bit(3)) {
        if (kind === 3) {   // fire baskets on the walkway, under the eaves
          const wt = [5.2, 4.6, 7.3, 9.1][b.t], rho = [1.0, 1.5, 1.5, 1.85][b.t];
          for (const a of [0.9, 0.9 + Math.PI]) { const x = Math.cos(a) * rho, z = Math.sin(a) * rho; b.cyl(0.3, 0.2, 0.4, m.iron, x, wt, z, 8); b.cone(0.26, 0.55, m.glow, x, wt + 0.4, z, 8); }
        } else { b.cyl(0.35, 0.22, 0.4, m.iron, cx + 1.0, top, cz, 8); b.cone(0.28, 0.6, m.glow, cx + 1.0, top + 0.4, cz, 8); }
      }
      if (kind === 3 && (bit(4) || bit(5))) {
        // a battery: a platform built out from the top of the tower, its floor level with the walkway and its inner edge set into the wall, carried on
        // stepped stone corbels (the stone tiers) or on diagonal timber struts (the wooden ones), with a breastwork round it; the heavy crossbow or the
        // cannon on it points out over the breastwork
        const wt = [5.2, 4.6, 7.3, 9.1][b.t], wall = [1.45, 2.1, 2.25, 2.65][b.t], stone = b.t >= 2;
        const depth = 2.3, wide = 2.6, x0 = wall - 0.25, x1 = wall + depth, px = (x0 + x1) / 2, fy = wt - 0.3;
        b.box(x1 - x0, 0.3, wide, stone ? m.darkstone : m.wood, px, fy, 0);
        if (stone) {
          for (const dz of [-0.95, 0, 0.95]) for (let k = 0; k < 3; k++) { const len = (depth - 0.2) * (1 - k / 3) + 0.25; b.box(len, 0.4, 0.42, m.stone, x0 + len / 2, fy - 0.4 * (k + 1), dz); }
          b.box(0.4, 0.55, wide, m.stone, x1 - 0.2, wt, 0);                                              // the breastwork
          for (const dz of [-1, 1]) { b.box(depth, 0.55, 0.35, m.stone, wall + depth / 2, wt, dz * (wide / 2 - 0.175)); b.box(0.45, 0.45, 0.55, m.stone, x1 - 0.2, wt + 0.55, dz * 0.95); }   // and its merlons
        } else {
          for (const dz of [-1.0, 1.0]) {
            const ax = b.t === 0 ? 1.15 : 1.8, ay = fy - 1.9, bx = x1 - 0.35, by = fy, len = Math.hypot(bx - ax, by - ay);
            const strut = b.box(len, 0.2, 0.2, m.darkwood, (ax + bx) / 2, (ay + by) / 2 - 0.1, dz); strut.rotation.z = Math.atan2(by - ay, bx - ax);
            b.box(0.22, 0.22, 0.3, m.darkwood, ax + 0.05, ay - 0.15, dz);                                 // the strut's foot, pinned to a corner post (the lookout) or to the stone body (the timber fort)
            b.box(depth, 0.5, 0.12, m.darkwood, wall + depth / 2, wt, dz * (wide / 2 - 0.06));          // side rails
          }
          b.box(0.14, 0.7, wide, m.wood, x1 - 0.07, wt, 0);                                              // a plank breastwork at the front
        }
        // the weapon on the platform (the same models as on a rampart's walk, battery.ts): the cannon on its carriage with its barrel run out over the
        // breastwork, or the great crossbow on its trestle
        if (bit(5)) b.weapon(true, m.wood, m.castmetal, wall + 1.0, wt, 0, 1.1);
        else b.weapon(false, m.wood, m.castmetal, wall + 0.9, wt, 0, 1.0);
      }
      break;
    }
    case 19: // barracks
      if (has(0)) pole(4.2);
      if (has(1)) for (let i = 0; i < 2; i++) { const p = spot(1.2, 1.2, 2.0); if (p) { b.cyl(0.07, 0.07, 1.7, m.darkwood, p[0], 0, p[1], 6); b.box(1.0, 0.1, 0.1, m.darkwood, p[0], 1.35, p[1]); b.sphere(0.22, m.hay, p[0], 1.85, p[1]); } }
      if (has(2)) { const p = spot(2.4, 0.7, 2.0); if (p) { b.box(2.4, 0.08, 0.3, m.darkwood, p[0], 0.35, p[1]); b.box(2.4, 0.08, 0.3, m.darkwood, p[0], 1.2, p[1]); for (let i = 0; i < 6; i++) { b.cyl(0.03, 0.03, 2.0, m.darkwood, p[0] - 1.0 + i * 0.4, 0, p[1], 5); b.cone(0.07, 0.22, m.iron, p[0] - 1.0 + i * 0.4, 2.0, p[1], 5); } } }
      if (has(3)) { const p = spot(3.4, 2.2, 2.4); if (p) { b.box(3.2, 1.5, 2.0, m.wood, p[0], 0, p[1]); b.gable(3.4, 2.2, 1.0, m.thatch, p[0], 1.5, p[1], 0.3); b.box(0.9, 1.1, 0.1, m.darkwood, p[0], 0, p[1] + 1.02); } }
      // second tier: archery butts, forge shed, watch post, parade ground
      if (has(4)) { const p = spot(3.2, 1.0, 1.9); if (p) for (const dx of [-1.0, 1.0]) { b.box(0.1, 1.3, 0.1, m.darkwood, p[0] + dx - 0.35, 0, p[1]); b.box(0.1, 1.3, 0.1, m.darkwood, p[0] + dx + 0.35, 0, p[1]); b.cyl(0.62, 0.62, 0.14, m.hay, p[0] + dx, 1.0, p[1], 16).rotation.x = Math.PI / 2; b.cyl(0.3, 0.3, 0.16, new THREE.MeshStandardMaterial({ color: 0xc8302a }), p[0] + dx, 1.0, p[1], 16).rotation.x = Math.PI / 2; } }
      if (has(5)) { const p = spot(2.8, 2.2, 2.6); if (p) { for (const dx of [-1.2, 1.2]) for (const dz of [-0.9, 0.9]) b.cyl(0.07, 0.07, 2.0, m.darkwood, p[0] + dx, 0, p[1] + dz, 6); b.gable(2.8, 2.2, 0.7, m.tile, p[0], 2.0, p[1], 0.2); b.box(0.7, 0.5, 0.5, m.iron, p[0] - 0.4, 0, p[1]); b.box(0.5, 0.5, 0.5, m.stone, p[0] + 0.7, 0, p[1] - 0.3); b.chimney(p[0] + 1.0, 1.0, p[1] - 0.6, 1.9, m.stone); } }
      if (has(6)) { const p = spot(1.6, 1.6, 4.4); if (p) { for (const dx of [-0.6, 0.6]) for (const dz of [-0.6, 0.6]) b.cyl(0.07, 0.09, 3.0, m.darkwood, p[0] + dx, 0, p[1] + dz, 6); b.box(1.6, 0.14, 1.6, m.wood, p[0], 3.0, p[1]); b.box(1.6, 0.5, 0.06, m.darkwood, p[0], 3.14, p[1] + 0.77); b.box(1.6, 0.5, 0.06, m.darkwood, p[0], 3.14, p[1] - 0.77); b.pyramid(2.0, 2.0, 0.8, m.tile, p[0], 3.9, p[1]); b.box(0.12, 3.0, 0.4, m.wood, p[0] + 0.5, 0, p[1] + 0.95); } }
      if (has(7)) { const p = spot(3.6, 2.2, 2.4); if (p) { b.box(3.4, 0.5, 1.8, m.wood, p[0], 0, p[1]); for (const dx of [-1.5, 0, 1.5]) b.flag(p[0] + dx, 0.5, p[1] - 0.7, 2.2, 0.9); b.box(0.9, 0.7, 0.5, m.darkwood, p[0], 0.5, p[1] + 0.3); } }
      break;
    case 15: // town hall
      if (has(0)) b.flag(cx, top, cz, 3.2);
      if (has(1)) { const castle = c.tier >= 3, x = castle ? 0 : cx + hw * 0.5, z = castle ? -9.0 : cz, y = castle ? 11.4 : surf(x, cz) - 0.1; b.box(1.0, 1.0, 1.0, m.stone, x, y, z); b.pyramid(1.3, 1.3, 1.0, m.slate, x, y + 1.0, z); b.cyl(0.18, 0.2, 0.4, m.gold, x, y + 0.3, z, 8); }
      if (has(2)) { const d = new THREE.Mesh(new THREE.CylinderGeometry(0.55, 0.55, 0.1, 20), m.gold); d.rotation.x = Math.PI / 2; (b as unknown as { g: THREE.Group }).g.add(d); if (c.tier >= 3) d.position.set(0, 5.0, 24.95); else d.position.set(cx, Math.min(top - 0.8, 5.5), all.max.z + 0.04); d.castShadow = true; }
      if (has(3)) for (let i = 0; i < 4; i++) { const p = spot(2.6, 0.7, 0.7); if (p) { b.box(2.6, 0.7, 0.7, new THREE.MeshStandardMaterial({ color: 0x3f7a35, roughness: 1 }), p[0], 0, p[1]); b.sphere(0.12, new THREE.MeshStandardMaterial({ color: 0xe04a5a }), p[0], 0.8, p[1]); } }
      break;
    case 17: // chapel
      if (has(0)) { const bz = c.tier < 3 ? cz + 3.2 / 2 + 0.45 * c.tier - 0.3 : cz; b.box(1.3, 3.0, 1.3, m.stone, all.max.x - 0.2, 0, bz); b.pyramid(1.8, 1.8, 1.5, m.slate, all.max.x - 0.2, 3.0, bz); }   // (a corner bell tower, so the round window has the end wall to itself)
      // (the chapel's own numbers: its nave, walls and gable, as in the `chapel` model - the whole-model box also holds the towers and would put these in the air)
      if (has(1)) { const t = c.tier, nave = 5 + t * 1.6, nw = 3.2 + t * 0.9, nh = 2.8 + t * 0.9, xm = -nave / 2 + 1.6 + 0.5 * (nave - 2.4) / (1 + t); for (const z of [-1, 1]) { b.box(0.5, 1.1, 0.1, m.stained, xm, nh * 0.55 - 0.55, z * (nw / 2 + 0.02)); b.box(0.74, 0.08, 0.2, m.stoneMat, xm, nh * 0.55 - 0.63, z * (nw / 2 + 0.06)); } }
      if (has(2)) for (let i = 0; i < 5; i++) { const p = spot(0.5, 0.2, 0.8); if (p) b.box(0.45, 0.8, 0.14, m.stone, p[0], 0, p[1]); }
      if (has(3)) { const p = spot(2.2, 1.2, 2.3); if (p) { b.box(0.22, 2.0, 0.22, m.darkwood, p[0] - 1, 0, p[1]); b.box(0.22, 2.0, 0.22, m.darkwood, p[0] + 1, 0, p[1]); b.gable(2.4, 1.4, 0.8, m.tile, p[0], 2.0, p[1], 0.2); } }
      // second tier: rose window, cloister, almshouse, relic shrine
      if (has(4)) {   // a great round window: on the roof's east end above the door, or on the front tower of the grandest chapel
        const t = c.tier, nave = 5 + t * 1.6, nh = 2.8 + t * 0.9, gh = 1.6 + t * 0.6, tw = 2 + t * 0.4, th = 5 + t * 1.4;
        const r = t === 3 ? 0.7 : Math.min(0.74, 0.3 * gh), x = t === 3 ? nave / 2 - 0.1 + tw + 0.04 : nave / 2 + 0.4 + 0.5 + 0.04, y = t === 3 ? th * 0.62 : nh + 0.4 * gh;
        b.cyl(r + 0.14, r + 0.14, 0.08, m.stone, x, y, 0, 20).rotation.z = Math.PI / 2; b.cyl(r, r, 0.12, m.stained, x + 0.02, y, 0, 20).rotation.z = Math.PI / 2;
        for (let i = 0; i < 8; i++) { const a = i * Math.PI / 4, sp = b.box(0.05, 0.05, r * 1.9, m.stone, x + 0.1, y, 0); sp.rotation.x = a; }
      }
      if (has(5)) { const p = spot(3.6, 1.6, 2.4); if (p) { for (const dx of [-1.6, -0.55, 0.55, 1.6]) b.cyl(0.1, 0.12, 1.9, m.stone, p[0] + dx, 0, p[1] + 0.6, 8); b.box(3.6, 0.2, 0.2, m.stone, p[0], 1.9, p[1] + 0.6); b.box(3.6, 0.5, 0.3, m.stone, p[0], 0, p[1] - 0.65); b.gable(3.6, 1.7, 0.6, m.tile, p[0], 2.1, p[1], 0.1); } }
      if (has(6)) { const p = spot(3.4, 2.2, 2.6); if (p) { b.box(3.2, 1.5, 2.0, m.plaster, p[0], 0, p[1]); b.gable(3.4, 2.2, 1.0, m.tile, p[0], 1.5, p[1], 0.3); b.box(0.7, 1.1, 0.1, m.door, p[0] - 0.8, 0, p[1] + 1.02); b.window(p[0] + 0.7, 0.85, p[1] + 1.03, 0, 0.5, 0.5); } }
      if (has(7)) { const p = spot(1.3, 1.3, 1.9); if (p) { b.box(1.2, 0.5, 1.2, m.stone, p[0], 0, p[1]); b.box(0.8, 0.45, 0.5, m.gold, p[0], 0.5, p[1]); b.pyramid(0.95, 0.65, 0.4, m.gold, p[0], 0.95, p[1]); b.box(0.12, 0.2, 0.12, m.glow, p[0] + 0.5, 0.5, p[1] + 0.4); } }
      break;
    case 16: // well
      if (has(0)) b.gable(2.6, 2.4, 0.9, b.t >= 1 ? m.tile : m.thatch, cx, 2.4, cz, 0.25);   // the roof over the well (the posts are already there)
      if (has(1)) { const p = spot(1.4, 0.6, 0.5); if (p) b.box(1.4, 0.45, 0.6, m.stone, p[0], 0, p[1]); }
      break;
    case 23: // drawbridge
      if (has(0)) for (const s of [-1, 1]) b.flag(cx + s * (hw - 0.4), 0, cz + hd + 0.5, 2.6);
      if (has(1)) for (const s of [-1, 1]) { b.cyl(0.05, 0.06, 1.5, m.darkwood, cx + s * (hw - 0.4), 0, cz - hd - 0.5, 6); b.box(0.24, 0.3, 0.24, m.glow, cx + s * (hw - 0.4), 1.45, cz - hd - 0.5); }
      break;
    case 35: // port
      if (has(3)) portFooting(b, m.stoneMat, 0.65);
      else generic(bit);
      break;
    case 39: { // hospital: herb garden, quarantine ward, chapel ward, banner
      if (has(0)) { const p = spot(4.2, 3.0, 1.0); if (p) { b.box(4.2, 0.45, 0.12, m.stone, p[0], 0, p[1] - 1.5); b.box(4.2, 0.45, 0.12, m.stone, p[0], 0, p[1] + 1.5); for (const x of [-2.1, 2.1]) b.box(0.12, 0.45, 3.1, m.stone, p[0] + x, 0, p[1]); const g2 = new THREE.MeshStandardMaterial({ color: 0x5a9a3a, roughness: 0.9 }); for (let i = 0; i < 3; i++) { b.box(1.0, 0.22, 2.4, m.earth, p[0] - 1.3 + i * 1.3, 0, p[1]); for (let k = 0; k < 4; k++) b.sphere(0.2, g2, p[0] - 1.3 + i * 1.3, 0.4, p[1] - 0.9 + k * 0.6); } } }
      if (has(1)) { const p = spot(3.4, 2.6, 2.4); if (p) { b.box(3.2, 1.9, 2.4, m.plaster, p[0], 0, p[1]); b.gable(3.4, 2.6, 1.1, m.tile, p[0], 1.9, p[1], 0.3); b.box(0.9, 1.4, 0.1, m.door, p[0], 0, p[1] + 1.22); for (let i = -1; i <= 1; i += 2) b.box(0.08, 1.0, 0.08, m.darkwood, p[0] + i * 1.9, 0, p[1] + 1.7); b.flag(p[0] - 1.5, 1.9, p[1] - 1.0, 1.4); } }
      if (has(2)) { const p = spot(2.4, 2.4, 3.0); if (p) { b.box(2.2, 2.0, 2.2, m.stone, p[0], 0, p[1]); b.pyramid(2.6, 2.6, 1.3, m.slate, p[0], 2.0, p[1]); b.box(0.12, 1.0, 0.12, m.gold, p[0], 3.3, p[1]); b.box(0.6, 0.12, 0.12, m.gold, p[0], 3.9, p[1]); } }
      if (has(3)) { const p = spot(0.5, 0.5, 3.4); if (p) b.flag(p[0], 0, p[1], 3.4); }
      break;
    }
    case 40: { // graveyard: chapel of rest, memorial cross, yews, charnel house
      if (has(0)) { const p = spot(3.0, 2.4, 2.8); if (p) { b.box(2.8, 1.8, 2.2, m.stone, p[0], 0, p[1]); b.gable(2.8, 2.2, 1.0, m.slate, p[0], 1.8, p[1], 0.25); b.box(0.8, 1.3, 0.1, m.door, p[0], 0, p[1] + 1.12); b.box(0.1, 0.9, 0.1, m.gold, p[0], 2.6, p[1]); b.box(0.5, 0.1, 0.1, m.gold, p[0], 3.05, p[1]); } }
      if (has(1)) { const p = spot(1.2, 1.2, 4.2); if (p) { b.box(1.2, 0.5, 1.2, m.stone, p[0], 0, p[1]); b.box(0.7, 0.5, 0.7, m.stone, p[0], 0.5, p[1]); b.box(0.28, 3.0, 0.28, m.stone, p[0], 1.0, p[1]); b.box(1.3, 0.28, 0.28, m.stone, p[0], 2.3, p[1]); } }
      if (has(2)) { for (let i = 0; i < 2; i++) { const p = spot(2.0, 2.0, 3.4); if (p) b.tree(0, 0.62, p[0], 0, p[1], i * 2.1); } }
      if (has(3)) { const p = spot(2.4, 1.8, 1.8); if (p) { b.box(2.2, 1.2, 1.6, m.darkstone, p[0], 0, p[1]); b.gable(2.4, 1.8, 0.7, m.slate, p[0], 1.2, p[1], 0.2); b.box(0.7, 0.9, 0.1, m.door, p[0], 0, p[1] + 0.84); }
      }
      break;
    }
    case 44: { // plaza: benches, trees, a fountain, lanterns (at fixed places, clear of the roads that come in at the middle of each side)
      if (has(0)) for (const [x, z, r] of [[0, 4.3, 0], [0, -4.3, Math.PI], [4.3, 0, Math.PI / 2], [-4.3, 0, -Math.PI / 2]] as const) for (const o of [-2.6, 2.6]) { const px = x ? x : o, pz = z ? z : o; const bn = b.box(1.4, 0.12, 0.45, m.wood, px, 0.4, pz); bn.rotation.y = r; const bk = b.box(1.4, 0.4, 0.08, m.wood, px + (x ? Math.sign(x) * 0.2 : 0), 0.5, pz + (z ? Math.sign(z) * 0.2 : 0)); bk.rotation.y = r; b.box(0.12, 0.4, 0.12, m.stone, px, 0, pz); }
      if (has(1)) for (const sx of [-1, 1]) for (const sz of [-1, 1]) b.tree(1, 0.55, sx * 3.9, 0, sz * 3.9, sx + 2 * sz);
      if (has(2)) { b.cyl(1.7, 1.8, 0.45, m.stone, 0, 0.3, 0, 20); b.cyl(1.45, 1.45, 0.12, new THREE.MeshStandardMaterial({ color: 0x4a8ab0, roughness: 0.15 }), 0, 0.7, 0, 20); b.cyl(0.18, 0.24, 1.4, m.stone, 0, 0.7, 0, 8); b.sphere(0.34, m.stone, 0, 2.2, 0); }   // (it stands on the medallion, not through it)
      if (has(3)) for (const [x, z] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) for (const s of [-1, 1]) { const px = x ? x * 5.3 : s * 1.5, pz = z ? z * 5.3 : s * 1.5; b.cyl(0.05, 0.06, 1.5, m.darkwood, px, 0.8, pz, 6); b.box(0.24, 0.3, 0.24, m.glow, px, 2.3, pz); b.pyramid(0.34, 0.34, 0.2, m.iron, px, 2.6, pz); }
      break;
    }
    case 28: { // market: the four common options, then (second tier) a weigh house, striped canopies, a market cross and a guild sign
      /** A balance: a beam on a post with a pan hung from each end, and sacks waiting to be weighed. */
      const balance = (x: number, y: number, z: number, frame: THREE.Material) => {
        b.cyl(0.06, 0.07, 1.6, frame, x, y, z, 6); b.box(1.25, 0.07, 0.07, m.iron, x, y + 1.6, z); b.box(0.12, 0.16, 0.12, m.iron, x, y + 1.55, z);
        for (const dx of [-0.58, 0.58]) { b.box(0.02, 0.45, 0.02, m.iron, x + dx, y + 1.15, z); b.cyl(0.23, 0.18, 0.06, m.iron, x + dx, y + 1.1, z, 10); }
        b.sphere(0.16, SACK, x - 0.58, y + 1.26, z);   // a sack in one pan
      };
      const sacks = (x: number, z: number) => { for (const [dx, dz, s] of [[0, 0, 1], [0.46, 0.1, 0.9], [0.2, 0.44, 0.85], [0.22, 0.18, 0.8]]) b.sphere(0.27 * s, SACK, x + dx, dz === 0.18 ? 0.5 : 0.22 * s, z + dz).scale.set(1, 0.85, 1); };   // plump burlap sacks, one on top
      // the weigh house grows with the market: a wooden frame in the open, then a covered stone yard on pillars, then a stone merchant's house under copper
      const weighHouse = () => {
        if (c.tier >= 3) {
          const p = spot(3.4, 3.4, 4.8); if (!p) return; const [x, z] = p;
          b.box(3.2, 0.25, 2.4, m.stone, x, 0, z - 0.4);
          b.box(3.0, 2.7, 2.2, m.stone, x, 0.25, z - 0.4);
          b.gable(3.0, 2.2, 1.25, m.copper, x, 2.95, z - 0.4, 0.3);   // copper sheet roof, gone green (painted.ts)
          for (const dx of [-0.85, 0.85]) { b.box(0.62, 0.9, 0.08, m.darkwood, x + dx, 1.4, z + 0.72); b.box(0.5, 0.75, 0.04, m.glass, x + dx, 1.48, z + 0.75); }
          b.box(0.8, 1.3, 0.08, m.door, x, 0.25, z + 0.72); b.box(1.0, 0.16, 0.14, m.stone, x, 1.55, z + 0.74);
          // a little clock turret on the ridge, capped in copper
          b.box(0.55, 0.6, 0.55, m.stone, x, 3.75, z - 0.4); b.pyramid(0.8, 0.8, 0.7, m.copper, x, 4.35, z - 0.4); b.sphere(0.08, m.gold, x, 5.1, z - 0.4);
          // the public scale in front under a copper pent roof on two posts
          for (const dx of [-1.2, 1.2]) b.cyl(0.07, 0.08, 2.3, m.darkwood, x + dx, 0, z + 1.55, 6);
          b.box(2.7, 0.08, 1.0, m.copper, x, 2.35, z + 1.15).rotation.x = 0.28;
          balance(x - 0.3, 0, z + 1.2, m.darkwood); sacks(x + 0.75, z + 1.0);
        } else if (c.tier === 2) {
          const p = spot(3.0, 2.6, 3.6); if (!p) return; const [x, z] = p;
          b.box(2.8, 0.25, 2.2, m.stone, x, 0, z);   // a stone floor, open on every side
          for (const dx of [-1.15, 1.15]) for (const dz of [-0.85, 0.85]) { b.box(0.32, 2.2, 0.32, m.stone, x + dx, 0.25, z + dz); b.box(0.42, 0.16, 0.42, m.stone, x + dx, 2.4, z + dz); }
          b.box(2.75, 0.18, 2.1, m.darkwood, x, 2.56, z);
          b.gable(2.8, 2.2, 1.0, m.tile, x, 2.74, z, 0.3);
          balance(x - 0.35, 0.25, z, m.darkwood); sacks(x + 0.6, z - 0.4);
        } else {
          const p = spot(2.2, 1.6, 2.4); if (!p) return; const [x, z] = p;   // a wooden frame in the open: two posts, a beam, the scale hung from it
          for (const dx of [-0.9, 0.9]) b.box(0.16, 2.1, 0.16, m.wood, x + dx, 0, z);
          b.box(2.1, 0.16, 0.18, m.wood, x, 2.1, z);
          for (const dx of [-0.58, 0.58]) { b.box(0.02, 0.75, 0.02, m.iron, x + dx, 1.42, z); b.cyl(0.23, 0.18, 0.06, m.iron, x + dx, 1.4, z, 10); }
          b.box(1.25, 0.07, 0.07, m.iron, x, 1.95, z); b.box(0.02, 0.14, 0.02, m.iron, x, 2.0, z);
          sacks(x + 0.3, z + 0.7);
        }
      };
      if (bit < 4) generic(bit);
      if (has(4)) weighHouse();
      if (has(5)) for (let i = 0; i < 2; i++) { const p = spot(2.2, 1.6, 2.2); if (p) { for (const dx of [-1.0, 1.0]) for (const dz of [-0.7, 0.7]) b.cyl(0.05, 0.05, 2.0, m.darkwood, p[0] + dx, 0, p[1] + dz, 6); b.box(2.16, 0.08, 1.6, m.canvas[i ? 1 : 0], p[0], 2.0, p[1]); /* one sheet of striped canvas (painted.ts) */ b.box(1.8, 0.6, 0.5, m.wood, p[0], 0, p[1] + 0.3); } }
      if (has(6)) { const p = spot(1.5, 1.5, 2.8); if (p) { b.box(1.5, 0.25, 1.5, m.stone, p[0], 0, p[1]); b.box(1.1, 0.25, 1.1, m.stone, p[0], 0.25, p[1]); b.box(0.4, 1.8, 0.4, m.stone, p[0], 0.5, p[1]); b.box(1.2, 0.35, 0.35, m.stone, p[0], 1.7, p[1]); b.box(0.35, 0.9, 0.35, m.stone, p[0], 1.9, p[1]); } }
      if (has(7)) { const p = spot(1.4, 0.6, 3.0); if (p) { b.cyl(0.07, 0.09, 3.0, m.darkwood, p[0] - 0.6, 0, p[1], 6); b.box(1.3, 0.1, 0.1, m.darkwood, p[0], 2.8, p[1]); b.box(0.9, 0.6, 0.06, m.gold, p[0] + 0.1, 2.15, p[1]); b.box(0.1, 0.1, 0.1, m.iron, p[0] - 0.25, 2.75, p[1]); b.box(0.1, 0.1, 0.1, m.iron, p[0] + 0.45, 2.75, p[1]); } }
      break;
    }
    default: for (let bit = 0; bit < OPT_BITS; bit++) if (has(bit)) generic(bit);
  }
}

// ---------- scene sync ----------
interface Item { sig: string; opt: number; tier: number; rotation: number; model?: BuildingModel; group: THREE.Group; status: number; pop?: number; cell: string; build?: Construction; shoreClearance?: number }
interface BuildingBatch {
  original: { mesh: THREE.Mesh; parent: THREE.Object3D; group: THREE.Group }[];
  merged: THREE.Mesh[];
  bounds: THREE.Box3;
  detail: boolean;
  /** Seen from far away: the houses of the square are drawn as the simple proxies of `farHouses` instead of their models. */
  far: boolean;
}

/** A building going up: it is cut into storeys that rise out of the ground one after another as the builders get to them, inside a scaffold that climbs with them. Purely visual: the
 *  building exists in the game at once. */
interface Construction {
  t: number; dur: number; top: number; scaffold: THREE.Group; w: number; d: number; level: number;
  bands: { holder: THREE.Group; y0: number; shown: boolean; grow: number }[];
  whole: { m: THREE.Object3D; y0: number }[];   // parts that are not cut (they move, or are single things), shown once the builders reach their foot
  original: THREE.Mesh[];                       // the real meshes, hidden while the storeys stand in for them
}
/** Cut a geometry into horizontal slices by the height of each triangle's middle: [slice index] -> geometry (in the same coordinates). */
function sliceByHeight(geo: THREE.BufferGeometry, bandOf: (y: number) => number, bands: number): (THREE.BufferGeometry | null)[] {
  const pos = geo.attributes.position, idx = geo.index, names = Object.keys(geo.attributes), tris = (idx ? idx.count : pos.count) / 3;
  const out: number[][][] = Array.from({ length: bands }, () => names.map(() => []));
  const get = (k: number) => (idx ? idx.getX(k) : k);
  for (let t = 0; t < tris; t++) {
    const i0 = get(t * 3), i1 = get(t * 3 + 1), i2 = get(t * 3 + 2), y = (pos.getY(i0) + pos.getY(i1) + pos.getY(i2)) / 3, b = bandOf(y), arrs = out[b];
    names.forEach((n, k) => { const at = geo.attributes[n]; for (const i of [i0, i1, i2]) for (let c = 0; c < at.itemSize; c++) arrs[k].push(at.array[i * at.itemSize + c]); });
  }
  return out.map(arrs => {
    if (!arrs[0].length) return null;
    const g = new THREE.BufferGeometry();
    names.forEach((n, k) => { const at = geo.attributes[n]; g.setAttribute(n, new THREE.BufferAttribute(new (at.array.constructor as new (a: number[]) => ArrayLike<number> & ArrayBufferView)(arrs[k]) as never, at.itemSize, at.normalized)); });
    return g;
  });
}
const SCAFFOLD_WOOD = new THREE.MeshStandardMaterial({ color: 0x8a6a3e, roughness: 0.95 });
const SCAFFOLD_POLE = new THREE.BoxGeometry(0.14, 1, 0.14), SCAFFOLD_PLANK = new THREE.BoxGeometry(1, 0.1, 0.5), SCAFFOLD_BEAM = new THREE.BoxGeometry(1, 0.1, 0.1);
/** Kinds that are put up piece by piece or are only ground work: no scaffold for these. */
const NO_SCAFFOLD = new Set([2, 21, 22, 24, 32, 33, 34, 37, 38, 23]);
/** Static parts are merged per square of this many units, so a change re-merges one square (not the whole village) and the GPU can skip squares that are off screen.
 *  72 rather than 36: a third fewer draws in a grown village, for a re-merge of about 10-25 ms after an edit in the busiest square (measured in a slow container). */
const CELL = 72;
const cellOf = (x: number, z: number) => `${Math.floor(x / CELL)}:${Math.floor(z / CELL)}`;

/** Beyond this many times the detail range a square draws its houses as simple proxies (`farHouses`). */
const FAR_RANGE = 1.8;
/** What a house looks like from far away, as colours: the walls and the roof of each tier (the average of their textures). */
const FAR_HOUSE_COLOURS: [number, number][] = [[0xa58a62, 0xb89952], [0xcdbf9f, 0xaa5536], [0xa8553a, 0x515c6b], [0xa8553a, 0x515c6b]];
let farHouseMat: THREE.MeshStandardMaterial | undefined;
const farHouseGeos: (THREE.BufferGeometry | undefined)[] = [];
/** One house as walls (a box) and a gable roof (a prism): 18 triangles, in the model's own frame, with its colours in the vertices. */
function farHouseGeometry(t: number): THREE.BufferGeometry {
  let geo = farHouseGeos[t]; if (geo) return geo;
  const { w, d, rx, eaveY, h, e, len, ridgeY } = houseGeo(t), pos: number[] = [], col: number[] = [];
  const [wallHex, roofHex] = FAR_HOUSE_COLOURS[t] ?? FAR_HOUSE_COLOURS[0], wall = new THREE.Color(wallHex), roof = new THREE.Color(roofHex);
  const box = new THREE.BoxGeometry(w, eaveY, d).translate(0, eaveY / 2, 0).toNonIndexed(), bp = box.attributes.position;
  for (let i = 0; i < bp.count; i++) { pos.push(bp.getX(i), bp.getY(i), bp.getZ(i)); col.push(wall.r, wall.g, wall.b); }
  box.dispose();
  // the roof: the ridge runs along x (rx) or z, the eaves hang `e` to each side of it and the ends stand at the walls
  const L = len / 2, P = (a: number, y: number, c: number): [number, number, number] => rx ? [a, y, c] : [c, y, a];
  const [a0, a1, b0, b1, r0, r1] = [P(-L, eaveY, -e), P(L, eaveY, -e), P(-L, eaveY, e), P(L, eaveY, e), P(-L, ridgeY, 0), P(L, ridgeY, 0)];
  const mid: [number, number, number] = [0, eaveY + h / 3, 0];
  const tri = (a: number[], b: number[], c: number[]) => {   // wound so that it faces away from the middle of the roof
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    const out = (a[0] - mid[0]) * n[0] + (a[1] - mid[1]) * n[1] + (a[2] - mid[2]) * n[2] >= 0;
    for (const q of out ? [a, b, c] : [a, c, b]) { pos.push(q[0], q[1], q[2]); col.push(roof.r, roof.g, roof.b); }
  };
  tri(a0, a1, r1); tri(a0, r1, r0);   // one slope
  tri(b0, b1, r1); tri(b0, r1, r0);   // the other
  tri(a0, b0, r0); tri(a1, b1, r1);   // the two gable ends
  geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  geo.setAttribute('color', new THREE.Float32BufferAttribute(col, 3));
  geo.computeVertexNormals();
  return farHouseGeos[t] = geo;
}
/** The houses of one square as a single cheap mesh, for when the square is far away. Null when there are none. */
function farHouses(houses: { g: THREE.Group; tier: number }[]): THREE.Mesh | null {
  if (!houses.length) return null;
  const parts = houses.map(h => { const g = farHouseGeometry(Math.min(3, Math.max(0, h.tier))).clone(); g.applyMatrix4(h.g.matrixWorld); return g; });
  const geo = mergeGeometries(parts); parts.forEach(g => g.dispose()); if (!geo) return null;
  geo.computeBoundingSphere(); geo.computeBoundingBox();
  farHouseMat ??= new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.92, metalness: 0 });
  const mesh = new THREE.Mesh(geo, farHouseMat); mesh.receiveShadow = true;
  return mesh;
}

export class VillageView {
  root = new THREE.Group();
  /** Once nothing has changed for a moment, all static building parts of the village are merged into a few big meshes. */
  batchRoot = new THREE.Group();
  /** Drawbridges are drawn up while a battle is on. */
  raised = false;
  private cells = new Map<string, BuildingBatch>();
  private dirtyCells = new Map<string, { clock: number; real: number }>();
  private clock = 0;
  private animating = new Set<Item>();
  readonly effects = new Set<THREE.Group>();
  /** New buildings pop into place with a little overshoot once the village has finished loading. */
  animateNew = false;
  private items = new Map<number, Item>();
  /** The towers standing in a wall (by building index): drawn as their top alone, on the wall base render/walls.ts builds under them. */
  private inWall = new Set<number>();
  get isBatched() { return this.dirtyCells.size === 0; }
  constructor(private banner: number, private shoreWater?: (x: number, z: number, rot: number) => number,
    private groundAt?: (x: number, z: number) => number) {}
  private flag: Flag | undefined; private roof = 0;
  private foreign: Flag[] = []; private foreignKey = '';
  private quiet = false;
  /** The flags of the other cities, which the embassy flies on its forecourt. When the set changes, the embassies are drawn again (without their building animation). */
  /** Returns true when an embassy was taken down: the caller must then run `sync` again (the next building change may be a long way off, and until then the embassy would be missing). */
  setForeignFlags(list: Flag[]): boolean {
    const key = list.map(packFlag).join(',');
    if (key === this.foreignKey) return false;
    this.foreignKey = key; this.foreign = list.slice();
    let removed = false;
    for (const [i, it] of [...this.items]) {
      if (it.group.userData.kind !== 49) continue;
      this.unbatch(it.cell); this.endBuild(it); this.dispose(it.group); this.animating.delete(it); this.items.delete(i); this.quiet = true; removed = true;
    }
    return removed;
  }
  /** Change the flag every banner flies (or go back to the plain colour with null): the buildings are rebuilt with it. */
  setFlag(f: Flag | null, color: number) {
    const key = f ? packFlag(f) : 0, old = this.flag ? packFlag(this.flag) : 0;
    if (key === old && color === this.banner) return;
    this.flag = f ?? undefined; this.banner = color; this.roof = f?.roof ?? 0;
    for (const c of this.cells.keys()) this.unbatch(c);
    for (const it of this.items.values()) { this.endBuild(it); this.dispose(it.group); }
    this.items.clear(); this.animating.clear(); this.dirtyCells.clear();
  }
  get bannerColor() { return this.banner; }

  /** flat = World.buildings_flat() (stride 8). Returns discs [x, z, r] that should be cleared of trees. */
  sync(flat: Float32Array, radii: number[], health?: Float32Array, options?: ArrayLike<number>) {
    // a tower in a wall is its top alone (no legs, ladder or lower body) on a block of that wall up to its platform (render/walls.ts); it is told apart in its signature, so it is
    // built again when the walls beside it come or go
    this.inWall = new Set(wallTowers(flat).keys());
    const n = flat.length / 10, clear: { x: number; z: number; r: number }[] = [];
    // A building is told from the others by what it is (kind, tier, place, turn), not by its index: the core's list shifts when one is pulled down, burnt or lost in a raid, and every later
    // building would otherwise look new and play its build animation again. Each existing item is claimed by a building with the same signature (the one at its old index first).
    const sigAt = (i: number) => `${flat[i * 10]}:${flat[i * 10 + 1]}:${flat[i * 10 + 2]}:${flat[i * 10 + 3]}:${flat[i * 10 + 4]}${this.inWall.has(i) ? ':w' : ''}`;
    const pool = new Map<string, number[]>(), claimed = new Map<number, Item>();
    for (const [j, it] of this.items) { const l = pool.get(it.sig); if (l) l.push(j); else pool.set(it.sig, [j]); }
    const taken = new Set<number>();
    for (let i = 0; i < n; i++) {
      const l = pool.get(sigAt(i)); if (!l?.length) continue;
      const k = l.includes(i) ? i : l[0]; l.splice(l.indexOf(k), 1); taken.add(k); claimed.set(i, this.items.get(k)!);
    }
    // what is left over at an index that still has a building (a changed tier: an upgrade) is rebuilt in place; the rest is gone
    for (const [j, it] of [...this.items]) if (!taken.has(j)) { if (j < n && !claimed.has(j)) claimed.set(j, it); else { this.touch(it.cell); this.endBuild(it); this.dispose(it.group); this.animating.delete(it); } }
    this.items = claimed;
    for (let i = 0; i < n; i++) {
      const [kind, tier, x, z, rot, pad, status] = [flat[i * 10], flat[i * 10 + 1], flat[i * 10 + 2], flat[i * 10 + 3], flat[i * 10 + 4], flat[i * 10 + 5], flat[i * 10 + 6]];
      const opt = options?.[i] ?? 0, sig = sigAt(i);
      const shoreClearance = this.shoreWater && (kind === 29 || kind === 41) ? pad - this.shoreWater(x, z, rot) : undefined;
      let it = this.items.get(i);
      if (it) it.group.userData.idx = i;
      const prevTier = it && it.sig.split(':')[0] === String(kind) && it.sig.split(':')[2] === String(x) ? 1 : 0;   // (same building, new tier: an upgrade, built a little quicker)
      if (it && it.sig === sig && it.opt !== opt && it.model) {
        // only the optional upgrades changed: the bare building stays as it is, and only the new item is built (and drawn up with its own scaffold)
        this.touch(it.cell); this.endBuild(it);
        const { added } = it.model.setOptions(opt); it.opt = opt;
        for (const g of added) if (this.animateNew && !NO_SCAFFOLD.has(kind)) { it.build = this.startBuild(it.group, radii[kind] ?? 3, tier, true, g); break; }
        this.updateEffects(it.group);
      } else if (!it || it.sig !== sig) {
        if (it) { this.touch(it.cell); this.endBuild(it); this.dispose(it.group); this.animating.delete(it); }
        // walls are drawn by the Walls renderer as one connected structure; keep an empty placeholder so indices line up
        const model = PLAIN.has(kind) ? undefined : new BuildingModel(kind, tier, this.banner, Math.floor(Math.abs(x * 7.3 + z * 13.1)), this.flag, true, kind === 49 ? this.foreign : [], this.roof, this.inWall.has(i));
        model?.setOptions(opt);
        if (kind === 35 && this.groundAt) model?.fitPortPier(x, z, rot, pad, this.groundAt);
        if (shoreClearance !== undefined) model?.fitShore(shoreClearance);
        const g = model ? model.group : Object.assign(new THREE.Group(), { userData: { smoke: [], spin: [] } });
        g.userData.variant = Math.floor(Math.abs(x * 7.3 + z * 13.1)) % 4;
        g.position.set(x, pad, z); g.rotation.y = rot * Math.PI / 4;
        g.userData.idx = i; g.userData.kind = kind;
        this.root.add(g); it = { sig, opt, tier, rotation: rot, model, group: g, status, cell: cellOf(x, z), shoreClearance };
        this.items.set(i, it); this.touch(it.cell);
        if (this.animateNew && !this.quiet) { if (NO_SCAFFOLD.has(kind) || PLAIN.has(kind)) { g.scale.setScalar(0.02); it.pop = 0; } else it.build = this.startBuild(g, radii[kind] ?? 3, tier, !!prevTier); }
        this.updateEffects(g);
      }
      if (shoreClearance !== undefined && it.shoreClearance !== shoreClearance) {
        this.touch(it.cell);
        this.endBuild(it);
        it.model?.fitShore(shoreClearance);
        it.shoreClearance = shoreClearance;
      }
      if (kind === 35 && this.groundAt && it.model?.fitPortPier(x, z, rot, pad, this.groundAt)) {
        this.touch(it.cell); this.endBuild(it);
      }
      if (it.build || it.pop !== undefined) this.animating.add(it);
      this.status(it, status, pad, health, i);
      clear.push({ x, z, r: kind === 15 ? (tier >= 3 ? 33 : radii[kind] * (1 + 0.2 * tier) * 1.15 + 3.5) : radii[kind] * 1.15 + 3.5 });
    }
    this.quiet = false;
    return clear;
  }

  private updateEffects(g: THREE.Group) {
    if (g.userData.spin.length || g.userData.smoke.length) this.effects.add(g); else this.effects.delete(g);
  }

  /** Most ticks change staffing and damage only, so avoid matching and rebuilding the building roster. */
  syncState(flat: Float32Array, radii: number[], health: Float32Array, options: ArrayLike<number>) {
    for (const [i, it] of this.items) {
      const o = i * 10, g = it.group;
      if (flat[o] !== g.userData.kind || flat[o + 1] !== it.tier || flat[o + 2] !== g.position.x || flat[o + 3] !== g.position.z || flat[o + 4] !== it.rotation || options[i] !== it.opt) {
        this.sync(flat, radii, health, options);
        return;
      }
      this.status(it, flat[o + 6], flat[o + 5], health, i);
    }
  }

  private status(it: Item, status: number, pad: number, health: Float32Array | undefined, i: number) {
    const g = it.group;
    it.status = status; g.userData.status = status;
    if (g.position.y !== pad) { this.touch(it.cell); g.position.y = pad; g.updateMatrix(); }
    if (health) {
      const charred = health[i * 3 + 2] > 0 || (health[i * 3 + 1] > 0 && health[i * 3] / health[i * 3 + 1] < 0.4);
      if (!!g.userData.charred !== charred) { this.touch(it.cell); g.userData.charred = charred; setCharred(g, charred, g.userData.variant ?? 0); }
    }
  }

  /** Cut a new model into storeys and put a scaffold round it: see `Construction`. */
  private startBuild(g: THREE.Group, r: number, tier: number, upgrade: boolean, scope: THREE.Object3D = g): Construction {
    g.updateMatrixWorld(true);
    const inv = new THREE.Matrix4().copy(g.matrixWorld).invert(), box = new THREE.Box3(), all = new THREE.Box3(), meshes: THREE.Mesh[] = [];
    scope.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh && m.visible) { box.setFromObject(m); if (!box.isEmpty()) { all.union(box); meshes.push(m); } } });
    const top = Math.max(1.5, all.max.y - g.position.y), w = Math.max(2.2, all.max.x - all.min.x), d = Math.max(2.2, all.max.z - all.min.z);
    const n = Math.max(3, Math.min(14, Math.ceil(top / 1.4))), bandH = top / n, bandOf = (y: number) => Math.max(0, Math.min(n - 1, Math.floor(y / bandH)));
    const bands = Array.from({ length: n }, (_, k) => ({ holder: new THREE.Group(), y0: k * bandH, shown: false, grow: 0 }));
    const whole: { m: THREE.Object3D; y0: number }[] = [], original: THREE.Mesh[] = [];
    for (const m of meshes) {
      box.setFromObject(m);
      if (!m.userData.baked || Array.isArray(m.material)) { m.visible = false; whole.push({ m, y0: box.min.y - g.position.y }); continue; }
      const geo = m.geometry.clone().applyMatrix4(new THREE.Matrix4().multiplyMatrices(inv, m.matrixWorld));   // into the building's own coordinates
      const slices = sliceByHeight(geo, bandOf, n); geo.dispose();
      slices.forEach((sg, k) => {
        if (!sg) return;
        sg.translate(0, -bands[k].y0, 0);   // each storey grows from its own floor
        const part = new THREE.Mesh(sg, m.material); part.castShadow = m.castShadow; part.receiveShadow = m.receiveShadow; bands[k].holder.add(part);
      });
      m.visible = false; original.push(m);
    }
    for (const b of bands) { b.holder.position.y = b.y0; b.holder.visible = false; b.holder.scale.y = 0.05; g.add(b.holder); }
    const dur = Math.min(9, 2.6 + r * 0.7 + tier * 0.6) * (upgrade ? 0.65 : 1);
    const scaffold = new THREE.Group(); scaffold.position.set((all.max.x + all.min.x) / 2, g.position.y, (all.max.z + all.min.z) / 2);
    this.batchRoot.add(scaffold);   // (not in `root`, whose children are buildings)
    return { t: 0, dur, top, scaffold, w: w + 0.8, d: d + 0.8, level: -1, bands, whole, original };
  }

  private stepBuild(it: Item, dt: number) {
    const b = it.build!; b.t += Math.min(dt, 0.1);
    const p = Math.min(1, b.t / b.dur), ease = p < 0.5 ? 2 * p * p : 1 - Math.pow(-2 * p + 2, 2) / 2;   // builders get going, then settle into a pace, then finish off
    const level = ease * (b.top + 0.4);
    for (const q of b.whole) if (!q.m.visible && q.y0 <= level) q.m.visible = true;
    for (const k of b.bands) {
      if (!k.shown && k.y0 <= level) { k.shown = true; k.holder.visible = true; }
      if (k.shown && k.grow < 1) { k.grow = Math.min(1, k.grow + dt / 0.7); const t = k.grow, c1 = 1.2, c3 = c1 + 1; k.holder.scale.y = Math.max(0.05, 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2)); }   // each storey rises into place
    }
    // the scaffold: four poles, and a plank walkway all round at every storey that has been reached
    const s = b.scaffold, want = Math.ceil((level + 1.2) / 1.7);
    if (b.level !== want) {
      b.level = want;
      while (s.children.length) { const c = s.children.pop()!; s.remove(c); }
      const h = want * 1.7 + 0.6;
      for (const [sx, sz] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) { const pole = new THREE.Mesh(SCAFFOLD_POLE, SCAFFOLD_WOOD); pole.scale.y = h; pole.position.set(sx * b.w / 2, h / 2, sz * b.d / 2); pole.castShadow = true; s.add(pole); }
      for (let k = 1; k <= want; k++) {
        const y = k * 1.7 - 0.3;
        for (const sz of [-1, 1]) { const beam = new THREE.Mesh(SCAFFOLD_BEAM, SCAFFOLD_WOOD); beam.scale.x = b.w; beam.position.set(0, y + 0.55, sz * b.d / 2); s.add(beam); const pl = new THREE.Mesh(SCAFFOLD_PLANK, SCAFFOLD_WOOD); pl.scale.x = b.w; pl.position.set(0, y, sz * b.d / 2); pl.castShadow = true; s.add(pl); }
        for (const sx of [-1, 1]) { const beam = new THREE.Mesh(SCAFFOLD_BEAM, SCAFFOLD_WOOD); beam.scale.x = b.d; beam.rotation.y = Math.PI / 2; beam.position.set(sx * b.w / 2, y + 0.55, 0); s.add(beam); const pl = new THREE.Mesh(SCAFFOLD_PLANK, SCAFFOLD_WOOD); pl.scale.x = b.d; pl.rotation.y = Math.PI / 2; pl.position.set(sx * b.w / 2, y, 0); pl.castShadow = true; s.add(pl); }
      }
    }
    if (p >= 1 && b.bands.every(k => k.grow >= 1)) { this.endBuild(it); this.touch(it.cell); }
  }

  /** Finish (or abandon) a construction: every part shows, the scaffold comes down. */
  private endBuild(it: Item) {
    const b = it.build; if (!b) return;
    for (const q of b.whole) q.m.visible = true;
    for (const m of b.original) m.visible = true;
    for (const k of b.bands) { k.holder.traverse(o => { const m = o as THREE.Mesh; if (m.isMesh) m.geometry.dispose(); }); k.holder.parent?.remove(k.holder); }
    this.batchRoot.remove(b.scaffold); it.build = undefined;
  }

  /** Something changed in this square: its merged meshes give way to the individual parts again, and it is merged afresh once things have been quiet for a moment. */
  // a cell is merged a moment after it changed: 0.15 s on the village's clock, or 150 ms of real time, whichever comes first (on the village's clock alone, a paused
  // village, or one shown while away, was never merged and drew every building part on its own)
  private touch(cell: string) { this.unbatch(cell); this.dirtyCells.set(cell, { clock: this.clock + 0.15, real: performance.now() + 150 }); }

  /** Call every frame. */
  update(dt: number, camera?: THREE.Vector3, detailRange = Infinity) {
    this.clock += dt;
    for (const it of this.animating) {
      if (it.pop !== undefined) {
        it.pop += dt / 0.6;
        const t = Math.min(1, it.pop), k = 1 + 2.70158 * (t - 1) ** 3 + 1.70158 * (t - 1) ** 2;
        it.group.scale.set(k, Math.max(0.02, k * (1 + 0.1 * Math.sin(t * Math.PI))), k);
        if (t >= 1) { it.group.scale.setScalar(1); it.pop = undefined; this.touch(it.cell); }
      }
      if (it.build) this.stepBuild(it, dt);
      if (!it.build && it.pop === undefined) this.animating.delete(it);
    }
    const now = performance.now();
    for (const [cell, ready] of this.dirtyCells) {
      if (this.clock < ready.clock && now < ready.real) continue;
      this.dirtyCells.delete(cell);
      this.batchCell(cell);
      break;
    }
    if (!camera) return;
    for (const batch of this.cells.values()) {
      const dist = batch.bounds.distanceToPoint(camera);
      const detail = dist <= detailRange * (batch.detail ? 1.1 : 1);
      const far = dist > detailRange * (batch.far ? FAR_RANGE * 0.9 : FAR_RANGE);
      if (detail === batch.detail && far === batch.far) continue;
      batch.detail = detail; batch.far = far;
      for (const mesh of batch.merged) {
        if (mesh.userData.far) { mesh.visible = far; continue; }
        if (mesh.userData.house) mesh.visible = !far;
        mesh.geometry.setDrawRange(0, detail ? Infinity : mesh.userData.structure);
      }
    }
  }

  private batchCell(cell: string) {
    // parts are merged per surface (see foldKey), not per material object: the per-building colour variants differ only in their base colour, which is baked into the
    // vertex colours, so a cell is drawn with a handful of meshes instead of one per variant (469 draws became about 120 in a 287-building village)
    const per = new Map<string, { mat: THREE.Material; folded: boolean; house: boolean; structure: THREE.BufferGeometry[]; details: THREE.BufferGeometry[]; meshes: BuildingBatch['original'] }>();
    const original: BuildingBatch['original'] = [];
    const houses: { g: THREE.Group; tier: number }[] = [];
    for (const it of this.items.values()) {
      if (it.cell !== cell) continue;
      const g = it.group; if (PLAIN.has(g.userData.kind) || g.userData.charred || it.pop !== undefined || it.build) continue;
      g.updateMatrix(); g.matrixAutoUpdate = false; g.updateMatrixWorld(true);
      const isHouse = g.userData.kind === 0; if (isHouse) houses.push({ g, tier: it.tier });
      g.traverse(o => {
        const m = o as THREE.Mesh;
        if (!m.isMesh || !m.userData.baked || !m.visible || Array.isArray(m.material)) return;   // (a part with several materials keeps its own mesh)
        const geo = m.geometry.clone(); geo.applyMatrix4(m.matrixWorld);
        const mat = m.material as THREE.Material;
        const fold = foldKey(mat);
        const folded = fold && bakeColour(geo, mat as THREE.MeshStandardMaterial) ? fold : null;
        const key = (folded ?? mat.uuid) + (isHouse ? '|house' : '');   // (the parts of houses are merged apart from the rest: from afar they give way to `farHouses`)
        let parts = per.get(key);
        if (!parts) per.set(key, parts = { mat: folded ? foldedMaterial(folded, mat as THREE.MeshStandardMaterial) : mat, folded: !!folded, house: isHouse, structure: [], details: [], meshes: [] });
        (m.userData.detail ? parts.details : parts.structure).push(geo);
        const entry = { mesh: m, parent: m.parent!, group: g };
        parts.meshes.push(entry); original.push(entry);   // (`original` keeps the scene order: unbatching puts the parts back in it)
      });
    }
    if (!original.length) return;
    const unmerged = new Set<THREE.Mesh>(), merged: THREE.Mesh[] = [], bounds = new THREE.Box3();
    for (const parts of per.values()) {
      const mat = parts.mat;
      const geos = sameLayout([...parts.structure, ...parts.details], parts.folded);
      // the draw range that leaves the details out from afar: indices when the merged geometry is indexed, vertices when not
      const structure = geos.slice(0, parts.structure.length).reduce((count, g) => count + (g.index ? g.index.count : g.attributes.position.count), 0);
      // a batch that cannot be merged leaves its parts where they are (they used to be taken out with the rest and vanished)
      const geo = mergeGeometries(geos); geos.forEach(x => x.dispose());
      if (!geo) { for (const p of parts.meshes) unmerged.add(p.mesh); continue; }
      geo.computeBoundingSphere(); geo.computeBoundingBox(); bounds.union(geo.boundingBox!);
      const mesh = new THREE.Mesh(geo, mat); mesh.receiveShadow = true; mesh.castShadow = structure > 0;
      mesh.userData.structure = structure; mesh.matrixAutoUpdate = false; if (parts.house) mesh.userData.house = true;
      this.batchRoot.add(mesh); merged.push(mesh);
    }
    if (!merged.length) return;
    const proxy = farHouses(houses.filter(h => h.g.userData.kind === 0 && !unmerged.size));
    if (!proxy) for (const m of merged) delete m.userData.house;   // (no proxy to stand in for them: the houses stay drawn)
    if (proxy) { proxy.visible = false; proxy.matrixAutoUpdate = false; proxy.userData.far = true; this.batchRoot.add(proxy); merged.push(proxy); }
    const taken = unmerged.size ? original.filter(o => !unmerged.has(o.mesh)) : original;
    for (const { mesh, parent } of taken) parent.remove(mesh);
    this.cells.set(cell, { original: taken, merged, bounds, detail: true, far: false });
  }

  private unbatch(cell: string) {
    const c = this.cells.get(cell); if (!c) return;
    for (const { mesh, parent } of c.original) parent.add(mesh);
    for (const m of c.merged) { this.batchRoot.remove(m); m.geometry.dispose(); }
    this.cells.delete(cell);
  }
  private dispose(g: THREE.Group) { this.effects.delete(g); (g.userData.model as BuildingModel | undefined)?.dispose(); this.root.remove(g); g.traverse(o => { const m = o as THREE.Mesh; if (m.geometry) m.geometry.dispose(); }); }
  groupOf(i: number) { return this.items.get(i)?.group; }
  pick(ray: THREE.Raycaster): number | null { return this.pickHit(ray)?.idx ?? null; }
  pickHit(ray: THREE.Raycaster): { idx: number; d: number } | null {
    let result: { idx: number; d: number } | null = null;
    for (const hit of ray.intersectObjects(this.root.children, true)) {
      let o: THREE.Object3D | null = hit.object;
      while (o && o.userData.idx === undefined) o = o.parent;
      if (o) { result = { idx: o.userData.idx, d: hit.distance }; break; }
    }
    const hits: THREE.Intersection[] = [];
    for (const { original, bounds } of this.cells.values()) {
      if (!ray.ray.intersectsBox(bounds)) continue;
      for (const { mesh, group } of original) {
        hits.length = 0;
        mesh.raycast(ray, hits);
        for (const hit of hits) if (!result || hit.distance < result.d) result = { idx: group.userData.idx, d: hit.distance };
      }
    }
    return result;
  }
}

export class Effects {
  group = new THREE.Group();
  private smoke = new Particles(700, false, 0, 0, 220);
  private acc = 0;
  private v = new THREE.Vector3();

  constructor() {
    this.smoke.points.renderOrder = 0;
    this.group.add(this.smoke.points);
  }

  warm(on: boolean) { this.smoke.warm(on); }

  update(dt: number, t: number, views: VillageView[], x: number, z: number, range: number, visible?: EffectView) {
    this.acc += dt;
    const emit = this.group.visible && this.acc >= 0.28;
    if (this.acc >= 0.28) this.acc %= 0.28;
    const range2 = range * range;
    for (const view of views) for (const g of view.effects) {
      if ((g.position.x - x) ** 2 + (g.position.z - z) ** 2 > range2) continue;
      const sp: THREE.Object3D[] = g.userData.spin;
      for (const o of sp) {
        if (o.parent === g || o.parent?.parent === g || o.parent?.parent?.parent === g) {
          if (o.userData.gate) { o.rotation.y += ((view.raised ? 0 : o.userData.open) - o.rotation.y) * (1 - Math.exp(-dt * 2)); continue; }   // the castle's gate doors: shut in a battle
          if (o.userData.deck) { o.rotation.x += ((drawnUp(g.userData.status, view.raised) ? -1.3 : 0) - o.rotation.x) * (1 - Math.exp(-dt * 2)); continue; }
          if ((o as THREE.Mesh).geometry && (o as THREE.Mesh).geometry.type === 'PlaneGeometry') o.rotation.y = Math.sin(t * 3 + g.position.x) * 0.25;
          else o.rotation.z += dt * 0.5 * (g.userData.status === 0 || g.userData.kind === 1 ? 1 : 0.15);
        }
      }
      if (emit && g.userData.status === 0) {
        for (const s of g.userData.smoke as THREE.Vector3[]) {
          this.v.copy(s).applyEuler(g.rotation).add(g.position);
          const { x, y, z } = this.v;
          if (visible && !visible.includes(x, y + 4, z, 10)) continue;
          const lean = 0.3 + Math.random() * 0.3;   // (leaning with the wind the clouds drift on: clouds.ts)
          this.smoke.emit(x + (Math.random() - 0.5) * 0.2, y, z + (Math.random() - 0.5) * 0.2,
            WIND.x * lean + (Math.random() - 0.5) * 0.15, 0.9 + Math.random() * 0.5, WIND.z * lean + (Math.random() - 0.5) * 0.15, 5, 0.8, 5.3, 0.62, 0.6, 0.58, 0.5);
        }
      }
    }
    this.smoke.update(dt);
  }
}

/** Look for parts that do not belong: a part hanging in the air (nothing under it) or one buried inside another of the same material (a roof drawn twice). Used by the test hall. */
export function auditModel(kind: number, tier: number, opts: number) {
  const g = buildModel(kind, tier, 0x2f5fa8, 1, opts, undefined, false); g.updateMatrixWorld(true);
  const parts: { box: THREE.Box3; mat: THREE.Material; type: string }[] = [];
  g.traverse(o => { const m = o as THREE.Mesh; if (!m.isMesh || Array.isArray(m.material)) return; const box = new THREE.Box3().setFromObject(m); if (!box.isEmpty()) parts.push({ box, mat: m.material, type: m.geometry.type.replace('Geometry', '') }); });
  const vol = (b: THREE.Box3) => Math.max(0, b.max.x - b.min.x) * Math.max(0, b.max.y - b.min.y) * Math.max(0, b.max.z - b.min.z);
  const out: string[] = [], f = (b: THREE.Box3) => `[${b.min.x.toFixed(1)},${b.min.y.toFixed(1)},${b.min.z.toFixed(1)}..${b.max.x.toFixed(1)},${b.max.y.toFixed(1)},${b.max.z.toFixed(1)}]`;
  parts.forEach((p, i) => {
    const sz = p.box.getSize(new THREE.Vector3()); if (p.type === 'Plane' || sz.x * sz.y * sz.z < 0.9) return;   // flags, bars, shutters and the like hang from things on purpose
    if (p.box.min.y > 0.5) {   // is anything touching its underside?
      const under = parts.some((q, j) => j !== i && q.box.max.y >= p.box.min.y - 0.3 && q.box.min.y < p.box.min.y + 0.1 && q.box.max.x > p.box.min.x + 0.05 && q.box.min.x < p.box.max.x - 0.05 && q.box.max.z > p.box.min.z + 0.05 && q.box.min.z < p.box.max.z - 0.05);
      const leaning = parts.some((q, j) => j !== i && q.box.clone().expandByScalar(0.06).intersectsBox(p.box) && Math.min(q.box.max.y, p.box.max.y) - Math.max(q.box.min.y, p.box.min.y) > 0.4);   // hung on a wall
      if (!under && !leaning) out.push(`floats: ${p.type} ${f(p.box)}`);
    }
    if (p.type === 'Cone' || p.type === 'Extrude') parts.forEach((q, j) => {   // two roofs stacked on one spot
      if (j <= i || (q.type !== 'Cone' && q.type !== 'Extrude')) return;
      const pc = p.box.getCenter(new THREE.Vector3()), qc = q.box.getCenter(new THREE.Vector3()), oy = Math.min(p.box.max.y, q.box.max.y) - Math.max(p.box.min.y, q.box.min.y), hp = p.box.max.y - p.box.min.y, hq = q.box.max.y - q.box.min.y;
      if (Math.hypot(pc.x - qc.x, pc.z - qc.z) < 0.7 && oy > 0.35 * Math.min(hp, hq)) out.push(`stacked roofs: ${p.type} ${f(p.box)} and ${q.type} ${f(q.box)}`);
    });
    parts.forEach((q, j) => { if (j <= i || q.mat !== p.mat || vol(p.box) < 0.5 || vol(q.box) < 0.5) return; const x = p.box.clone().intersect(q.box); if (!x.isEmpty() && vol(x) > 0.7 * Math.min(vol(p.box), vol(q.box)) && p.type === q.type && p.type !== 'Box' && p.type !== 'ChamferBox') out.push(`doubled: ${p.type} ${f(p.box)} with ${f(q.box)}`); });
  });
  return out;
}
