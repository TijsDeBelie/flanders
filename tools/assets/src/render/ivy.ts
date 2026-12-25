/** Ivy (the wall and tower design option): small leaves laid on a face of stone, climbing from the ground in ragged tongues, some reaching near the top
 *  and some no higher than a man, with bare stone between them. Pure geometry (positions, normals, colours), so a wall run (walls.ts) and a round tower
 *  (buildings.ts) can both grow it: the caller says where a point of its face is and which way the face looks. The leaves carry their colour in the
 *  vertices and are drawn with the foliage material, so they turn red and gold in autumn with the trees (snow.ts's `autumnTint`). */

/** A face to grow on: `width` along it and `height` up it; `at(s, h)` is the point `s` along it and `h` up it (h = 0 at the foot), `out(s)` the way the
 *  face looks there (a unit vector, level). */
export interface IvyFace { width: number; height: number; at(s: number, h: number): [number, number, number]; out(s: number): [number, number] }
/** Where the leaves go: three numbers per vertex in each list. */
export interface IvyOut { pos: number[]; nrm: number[]; col: number[] }

const SPACING = 0.2;   // one leaf about every this far, on a jittered grid
const hash = (a: number, b: number) => { const x = Math.sin(a * 127.1 + b * 311.7) * 43758.5453; return x - Math.floor(x); };
/** Smooth 1-D value noise, 0..1. */
const noise = (x: number, seed: number) => { const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f); return hash(i, seed) * (1 - u) + hash(i + 1, seed) * u; };

/** How high the ivy reaches (0..1 of the face) at `s` along it: broad tongues and narrow shoots, and gaps of bare stone. */
export function ivyReach(s: number, seed: number): number {
  const broad = noise(s * 0.32, seed), fine = noise(s * 1.3, seed + 7.7);
  const r = 0.2 + 0.95 * broad + 0.25 * (fine - 0.5);
  return r < 0.3 ? 0 : Math.min(0.97, r);
}

/** Grow ivy on `face`, `seed` making each piece's pattern its own. Returns the number of leaves. */
export function growIvy(out: IvyOut, face: IvyFace, seed: number): number {
  let n = 0;
  const cols = Math.ceil(face.width / SPACING), rows = Math.ceil(face.height / SPACING);
  for (let i = 0; i < cols; i++) {
    for (let j = 0; j < rows; j++) {
      const r1 = hash(i + seed * 13.1, j), r2 = hash(j + seed * 7.3, i + 0.5), r3 = hash(i * 1.7 + j, seed);
      const s = (i + r1) * SPACING; if (s > face.width) continue;
      const h = (j + r2) * SPACING; if (h > face.height) continue;
      const reach = ivyReach(s, seed) * face.height;
      if (h > reach) continue;
      // thinner towards the top of each tongue and here and there inside it (bare patches of stone show through)
      const edge = h / Math.max(reach, 0.01), thin = Math.max(0, (edge - 0.6) / 0.4);
      if (r3 < thin * thin * 0.85 || noise(s * 2.3 + h * 1.7, seed + 3.1) < 0.1) continue;
      leaf(out, face, s, h, r1, r2, r3, edge);
      n++;
    }
  }
  return n;
}

/** One leaf: a pointed diamond lying close on the face, turned at random and tipped a little away from it. */
function leaf(out: IvyOut, face: IvyFace, s: number, h: number, r1: number, r2: number, r3: number, edge: number) {
  const [px, py, pz] = face.at(s, h), [ox, oz] = face.out(s);
  const tx = -oz, tz = ox;   // (along the face, level)
  const lift = 0.03 + 0.08 * r3, size = 0.26 + 0.16 * r2;
  const cx = px + ox * lift, cy = py, cz = pz + oz * lift;
  // the leaf's plane: the face's own, turned by `a` about the face's normal and tipped out by `tip`
  const a = (r1 - 0.5) * 2.6 + Math.PI / 2, tip = 0.25 + 0.5 * r2;
  const ca = Math.cos(a), sa = Math.sin(a);
  // long axis in the face's plane (along T and up), then leaned out of it
  let ux = tx * ca, uy = sa, uz = tz * ca;
  ux += ox * tip * 0.6; uz += oz * tip * 0.6;
  const ul = Math.hypot(ux, uy, uz); ux /= ul; uy /= ul; uz /= ul;
  // short axis: across, in the face's plane
  let vx = -tx * sa, vy = ca, vz = -tz * sa;
  const vl = Math.hypot(vx, vy, vz); vx /= vl; vy /= vl; vz /= vl;
  // the leaf's normal: out of the face mostly (soft light, like a mass of leaves), a little of its own
  let nx = vy * uz - vz * uy, ny = vz * ux - vx * uz, nz = vx * uy - vy * ux;
  if (nx * ox + nz * oz < 0) { nx = -nx; ny = -ny; nz = -nz; }
  nx = nx * 0.5 + ox * 0.6; ny = ny * 0.5 + 0.25; nz = nz * 0.5 + oz * 0.6;
  const nl = Math.hypot(nx, ny, nz); nx /= nl; ny /= nl; nz /= nl;
  const L = size, W = size * 0.62;
  const tipP = [cx + ux * L * 0.62, cy + uy * L * 0.62, cz + uz * L * 0.62], back = [cx - ux * L * 0.38, cy - uy * L * 0.38, cz - uz * L * 0.38];
  let left = [cx + vx * W / 2, cy + vy * W / 2, cz + vz * W / 2], right = [cx - vx * W / 2, cy - vy * W / 2, cz - vz * W / 2];
  // wound so its front looks away from the face (a one-sided material shows it)
  const e1 = [left[0] - tipP[0], left[1] - tipP[1], left[2] - tipP[2]], e2 = [back[0] - tipP[0], back[1] - tipP[1], back[2] - tipP[2]];
  if ((e1[1] * e2[2] - e1[2] * e2[1]) * ox + (e1[0] * e2[1] - e1[1] * e2[0]) * oz < 0) [left, right] = [right, left];
  // deep green, darker and bluer near the ground and in the thick of it, fresher and lighter at the reaching tips
  const k = 0.75 + 0.35 * r1, fresh = edge * edge;
  const c = [(0.13 + 0.12 * fresh) * k, (0.27 + 0.16 * fresh) * k, (0.09 + 0.04 * fresh) * k];
  for (const p of [tipP, left, back, tipP, back, right]) { out.pos.push(p[0], p[1], p[2]); out.nrm.push(nx, ny, nz); out.col.push(c[0], c[1], c[2]); }
}
