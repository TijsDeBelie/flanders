import * as THREE from 'three';

/** The guns that stand on a rampart's walk: a cannon on its garrison carriage, or a great crossbow (a springald) on its trestle. Each is a list of parts in a
 *  local frame (+x the way it fires, +y up, +z to one side, the origin on the walk under its middle), at life size: the walls scale them up and place them.
 *  `metal` parts take the cast-metal material, the rest the timber one; `col` tints either. Smooth shapes (the barrel is turned on a lathe, the wheels and
 *  shafts are round) so they read as made things, not boxes. */
export interface BatteryPart { geo: THREE.BufferGeometry; col: [number, number, number]; metal: boolean }

const TILE = 2;
const OAK: [number, number, number] = [1.0, 0.9, 0.82], DARK_OAK: [number, number, number] = [0.72, 0.6, 0.52];
const BRONZE: [number, number, number] = [0.7, 0.47, 0.22], IRON: [number, number, number] = [0.36, 0.36, 0.38], BLACK: [number, number, number] = [0.05, 0.05, 0.05];
const ROPE: [number, number, number] = [0.92, 0.86, 0.72];

/** Scale a geometry's texture coordinates so a texture repeat covers TILE units (a box's faces by their own sizes). */
function uvScale(g: THREE.BufferGeometry, su: number, sv: number) {
  const uv = g.attributes.uv as THREE.BufferAttribute;
  for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * su / TILE, uv.getY(i) * sv / TILE);
  return g;
}

/** A box from its size (x along the piece, y up, z across) and centre; `rot` turns it about its centre (Euler, radians). */
function box(sx: number, sy: number, sz: number, cx: number, cy: number, cz: number, rot?: [number, number, number]) {
  const g = new THREE.BoxGeometry(sx, sy, sz);
  // the grain runs along each face's longer side (the plank texture's boards run along v)
  const uv = g.attributes.uv as THREE.BufferAttribute, ext: [number, number][] = [[sz, sy], [sz, sy], [sx, sz], [sx, sz], [sx, sy], [sx, sy]];
  for (let f = 0; f < 6; f++) {
    const [w, h] = ext[f], swap = w > h;
    for (let v = 0; v < 4; v++) { const i = f * 4 + v, u0 = uv.getX(i), v0 = uv.getY(i); uv.setXY(i, (swap ? v0 * h : u0 * w) / TILE, (swap ? u0 * w : v0 * h) / TILE); }
  }
  if (rot) g.rotateX(rot[0]).rotateY(rot[1]).rotateZ(rot[2]);
  return g.translate(cx, cy, cz);
}

/** A beam of section w x d from point a to point b (its long axis along a..b). */
function beam(a: THREE.Vector3, b: THREE.Vector3, w: number, d: number) {
  const len = a.distanceTo(b), g = box(w, len, d, 0, 0, 0);
  g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), b.clone().sub(a).normalize()));
  return g.translate((a.x + b.x) / 2, (a.y + b.y) / 2, (a.z + b.z) / 2);
}

/** A round rod or disc from a to b, radius r (r1 at b if given). */
function rod(a: THREE.Vector3, b: THREE.Vector3, r: number, r1 = r, seg = 12) {
  const len = a.distanceTo(b), g = uvScale(new THREE.CylinderGeometry(r1, r, len, seg), Math.PI * 2 * r, len);
  g.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), b.clone().sub(a).normalize()));
  return g.translate((a.x + b.x) / 2, (a.y + b.y) / 2, (a.z + b.z) / 2);
}

const V = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);

/** A wheel standing in the x-y plane at (x, y, z): a timber disc with an iron tyre and a hub on its axle. */
function wheel(parts: BatteryPart[], x: number, y: number, z: number, r: number, t: number) {
  parts.push({ geo: rod(V(x, y, z - t / 2), V(x, y, z + t / 2), r, r, 16), col: DARK_OAK, metal: false });
  parts.push({ geo: rod(V(x, y, z - t * 0.32), V(x, y, z + t * 0.32), r + 0.014, r + 0.014, 16), col: IRON, metal: true });
  parts.push({ geo: rod(V(x, y, z - t * 0.9), V(x, y, z + t * 0.9), r * 0.3, r * 0.3, 10), col: IRON, metal: true });
}

/** A bronze cannon on a garrison carriage: two stepped cheeks on four small wheels, the barrel turned with its rings and a swell at the muzzle, resting on
 *  its trunnions under iron cap-squares; a pile of shot and a rammer beside it. About 2.2 long, the barrel's axis 0.6 above the walk. */
function cannon(): BatteryPart[] {
  const p: BatteryPart[] = [];
  for (const s of [-1, 1]) {
    // the cheeks: tall at the front where the trunnions sit, stepped down behind
    p.push({ geo: box(0.62, 0.46, 0.09, 0.2, 0.37, s * 0.2), col: OAK, metal: false });
    p.push({ geo: box(0.7, 0.3, 0.09, -0.45, 0.29, s * 0.2), col: OAK, metal: false });
    // iron bolts through the cheeks
    for (const x of [0.02, 0.36, -0.3, -0.65]) p.push({ geo: rod(V(x, x > 0 ? 0.42 : 0.33, s * 0.25), V(x, x > 0 ? 0.42 : 0.33, s * 0.255), 0.025, 0.025, 8), col: IRON, metal: true });
    // the trucks
    wheel(p, 0.3, 0.15, s * 0.3, 0.15, 0.08);
    wheel(p, -0.55, 0.13, s * 0.3, 0.13, 0.08);
    // a cap-square over each trunnion
    p.push({ geo: box(0.16, 0.04, 0.11, -0.08, 0.62, s * 0.2), col: IRON, metal: true });
  }
  // transoms between the cheeks, and the axles
  p.push({ geo: box(0.12, 0.18, 0.32, 0.42, 0.3, 0), col: OAK, metal: false });
  p.push({ geo: box(0.12, 0.14, 0.32, -0.72, 0.25, 0), col: OAK, metal: false });
  p.push({ geo: box(1.2, 0.06, 0.32, -0.15, 0.19, 0), col: DARK_OAK, metal: false });   // the bed
  p.push({ geo: box(0.22, 0.1, 0.24, -0.62, 0.36, 0), col: DARK_OAK, metal: false });   // the quoin that sets the elevation
  for (const x of [0.3, -0.55]) p.push({ geo: rod(V(x, 0.15, -0.36), V(x, 0.15, 0.36), 0.035, 0.035, 8), col: IRON, metal: true });
  // the barrel, turned: cascabel knob, base ring, breech, reinforce ring, chase, chase ring, neck and muzzle swell, the bore
  const prof: [number, number][] = [[0.001, -1.0], [0.045, -0.99], [0.055, -0.95], [0.03, -0.91], [0.03, -0.87], [0.15, -0.86], [0.205, -0.83], [0.21, -0.78],
    [0.192, -0.76], [0.188, -0.32], [0.205, -0.3], [0.205, -0.25], [0.182, -0.23], [0.165, 0.15], [0.178, 0.17], [0.178, 0.21], [0.158, 0.23], [0.135, 0.82],
    [0.148, 0.9], [0.172, 0.97], [0.172, 1.0], [0.085, 1.0], [0.085, 0.86], [0.001, 0.86]];
  const barrel = new THREE.LatheGeometry(prof.map(([r, y]) => new THREE.Vector2(r, y)), 18);
  uvScale(barrel, 1.2, 2).rotateZ(-Math.PI / 2).rotateZ(0.05).translate(0.12, 0.62, 0);   // (+y of the lathe to +x; raised a little)
  p.push({ geo: barrel, col: BRONZE, metal: true });
  // the dark bore, at the bottom of the muzzle's hollow (the lathe's 0.87, carried along the raised axis)
  const ax = new THREE.Vector3(Math.cos(0.05), Math.sin(0.05), 0), bore = V(0.12, 0.62, 0).addScaledVector(ax, 0.87);
  p.push({ geo: rod(bore, bore.clone().addScaledVector(ax, 0.01), 0.084, 0.084, 14), col: BLACK, metal: true });
  // the trunnions, cast on the barrel, resting in the cheeks
  p.push({ geo: rod(V(-0.08, 0.6, -0.25), V(-0.08, 0.6, 0.25), 0.055, 0.055, 12), col: BRONZE, metal: true });
  // shot, piled by the trail, and the rammer lying beside the carriage
  for (const [x, y, z] of [[-0.62, 0.09, 0.52], [-0.44, 0.09, 0.52], [-0.53, 0.09, 0.68], [-0.53, 0.23, 0.57]] as const) {
    const g = uvScale(new THREE.SphereGeometry(0.09, 12, 8), 0.6, 0.3).translate(x, y, z); p.push({ geo: g, col: IRON, metal: true });
  }
  p.push({ geo: rod(V(-0.9, 0.03, -0.5), V(0.6, 0.03, -0.5), 0.022), col: OAK, metal: false });
  p.push({ geo: rod(V(0.6, 0.05, -0.5), V(0.78, 0.05, -0.5), 0.065, 0.065, 12), col: [0.42, 0.36, 0.3], metal: false });
  return p;
}

/** A great crossbow on a trestle: splayed legs and an iron pivot, a long stock with a groove, a bow of two tapering limbs swept back from an iron-bound
 *  head, the string drawn back to the nut, a windlass at the tail and a bolt with an iron head and vanes in the groove. About 2.2 long and 2.5 across. */
function crossbow(): BatteryPart[] {
  const p: BatteryPart[] = [], top = 0.66;
  // the trestle
  p.push({ geo: box(0.13, top, 0.13, 0, top / 2, 0), col: OAK, metal: false });
  for (const [x, z] of [[0.42, 0.36], [0.42, -0.36], [-0.42, 0.36], [-0.42, -0.36]]) p.push({ geo: beam(V(0, top - 0.12, 0), V(x, 0, z), 0.08, 0.08), col: OAK, metal: false });
  p.push({ geo: rod(V(0, top - 0.02, 0), V(0, top + 0.08, 0), 0.075, 0.075, 12), col: IRON, metal: true });
  // the stock, tilted up a little, with its groove
  const tail = V(-0.95, top + 0.1, 0), head = V(0.95, top + 0.2, 0);
  p.push({ geo: beam(tail, head, 0.12, 0.17), col: OAK, metal: false });
  p.push({ geo: beam(V(-0.6, top + 0.175, 0), V(0.9, top + 0.255, 0), 0.02, 0.05), col: [0.25, 0.18, 0.12], metal: false });
  // the bow head: a block bound with iron
  p.push({ geo: box(0.26, 0.26, 0.36, 0.9, top + 0.2, 0), col: DARK_OAK, metal: false });
  for (const x of [0.81, 0.99]) p.push({ geo: box(0.035, 0.285, 0.385, x, top + 0.2, 0), col: IRON, metal: true });
  // the limbs: four tapering pieces a side, swept back towards their tips, an iron cap and a nock at each tip
  const n = 5, tips: THREE.Vector3[] = [];
  for (const s of [-1, 1]) {
    let prev = V(0.9, top + 0.2, s * 0.17);
    for (let k = 1; k <= n; k++) {
      const t = k / n, cur = V(0.9 - 0.34 * t * t, top + 0.2, s * (0.17 + 1.1 * t)), w = 0.11 - 0.06 * t;
      p.push({ geo: beam(prev, cur, w, w * 0.8), col: DARK_OAK, metal: false });
      prev = cur;
    }
    tips.push(prev);
    p.push({ geo: rod(prev.clone().add(V(0, 0, -s * 0.05)), prev.clone().add(V(0, 0, s * 0.04)), 0.04, 0.03, 10), col: IRON, metal: true });
  }
  // the string, drawn back to the nut
  const nut = V(-0.1, top + 0.2, 0);
  for (const tip of tips) p.push({ geo: rod(tip, nut, 0.012, 0.012, 6), col: ROPE, metal: false });
  p.push({ geo: box(0.1, 0.07, 0.1, nut.x, top + 0.19, 0), col: IRON, metal: true });
  // the windlass at the tail: an iron axle across with a cross of handles at each end
  p.push({ geo: rod(V(-0.82, top + 0.14, -0.3), V(-0.82, top + 0.14, 0.3), 0.04, 0.04, 10), col: IRON, metal: true });
  for (const s of [-1, 1]) for (const a of [0, Math.PI / 2]) {
    const c = V(-0.82, top + 0.14, s * 0.27), d = V(Math.cos(a) * 0.17, Math.sin(a) * 0.17, 0);
    p.push({ geo: beam(c.clone().sub(d), c.clone().add(d), 0.035, 0.035), col: OAK, metal: false });
  }
  p.push({ geo: rod(V(-0.6, top + 0.18, 0), nut, 0.01, 0.01, 6), col: ROPE, metal: false });   // the pull rope to the nut
  // the bolt in the groove: a shaft, an iron head, three vanes
  const by = top + 0.29;
  p.push({ geo: rod(V(-0.05, by, 0), V(1.3, by + 0.07, 0), 0.022, 0.022, 8), col: [0.85, 0.72, 0.55], metal: false });
  p.push({ geo: rod(V(1.3, by + 0.07, 0), V(1.48, by + 0.08, 0), 0.05, 0.002, 8), col: IRON, metal: true });
  for (const a of [0, (2 * Math.PI) / 3, (4 * Math.PI) / 3]) p.push({ geo: box(0.22, 0.004, 0.075, 0.06, by + Math.sin(a) * 0.04, Math.cos(a) * 0.04, [a, 0, 0]), col: [0.9, 0.88, 0.82], metal: false });
  return p;
}

const cache: { gun?: BatteryPart[]; bow?: BatteryPart[] } = {};
/** The parts of a cannon (`gun`) or a crossbow, made once and shared: copy a part's geometry before changing it. */
export function batteryParts(gun: boolean): BatteryPart[] {
  return gun ? (cache.gun ??= cannon()) : (cache.bow ??= crossbow());
}
