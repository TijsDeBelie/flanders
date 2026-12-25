import * as THREE from 'three';
import { mergeGeometries } from 'three/examples/jsm/utils/BufferGeometryUtils.js';

// The forest's tree models (full detail), apart from the forest itself so that buildings (gardens, saplings, yards) can plant the same trees.
// See trees.ts for how they are built: lumpy leaf clumps with bent normals and colour baked into the vertices.

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Plain coloured geometry (non-indexed) with a face-axis-projected UV. */
export function prep(geo: THREE.BufferGeometry, hex: number) {
  const g = geo.index ? geo.toNonIndexed() : geo;
  if (!g.attributes.normal) g.computeVertexNormals();
  const c = new THREE.Color(hex), n = g.attributes.position.count, a = new Float32Array(n * 3), uv = new Float32Array(n * 2);
  const p = g.attributes.position, nm = g.attributes.normal, k = 0.8;
  for (let i = 0; i < n; i++) {
    a.set([c.r, c.g, c.b], i * 3);
    const x = p.getX(i), y = p.getY(i), z = p.getZ(i), ax = Math.abs(nm.getX(i)), ay = Math.abs(nm.getY(i)), az = Math.abs(nm.getZ(i));
    if (ay >= ax && ay >= az) { uv[i * 2] = x * k; uv[i * 2 + 1] = z * k; } else if (ax >= az) { uv[i * 2] = z * k + 3.1; uv[i * 2 + 1] = y * k; } else { uv[i * 2] = x * k + 7.7; uv[i * 2 + 1] = y * k; }
  }
  g.setAttribute('color', new THREE.BufferAttribute(a, 3)); g.setAttribute('uv', new THREE.BufferAttribute(uv, 2));
  return g;
}

/** Same point, same wobble: neighbouring faces never tear apart. */
export const wobble = (x: number, y: number, z: number, seed: number, amt = 0.17) => 1 + amt * Math.sin(Math.round(x * 40) * 12.9898 + Math.round(y * 40) * 78.233 + Math.round(z * 40) * 37.719 + seed);

/** A lumpy sphere of leaves. */
export function clump(r: number, x: number, y: number, z: number, detail: number, sy = 0.88, seed = 0) {
  const g = new THREE.IcosahedronGeometry(r, detail), p = g.attributes.position;
  for (let i = 0; i < p.count; i++) { const k = wobble(p.getX(i), p.getY(i), p.getZ(i), seed + x * 3.1 + z * 2.7, detail ? 0.2 : 0.16); p.setXYZ(i, p.getX(i) * k, p.getY(i) * k * sy, p.getZ(i) * k); }
  g.translate(x, y, z); g.computeVertexNormals();
  return g;
}

/** Bend normals towards the crown and bake light into the colours: dark inside and below, bright on top. */
export function finishFoliage(parts: { geo: THREE.BufferGeometry; color: number }[], centre: THREE.Vector3, R: number, yMin: number, yMax: number, soft = 0.72) {
  const out: THREE.BufferGeometry[] = [];
  for (const { geo, color } of parts) {
    const g = prep(geo, color), p = g.attributes.position, nm = g.attributes.normal as THREE.BufferAttribute, col = g.attributes.color as THREE.BufferAttribute;
    const base = new THREE.Color(color), v = new THREE.Vector3(), n = new THREE.Vector3(), f = new THREE.Vector3();
    for (let i = 0; i < p.count; i++) {
      v.set(p.getX(i), p.getY(i), p.getZ(i)); f.set(nm.getX(i), nm.getY(i), nm.getZ(i));
      n.copy(v).sub(centre); const dist = n.length(); n.normalize().multiplyScalar(soft).addScaledVector(f, 1 - soft).normalize();
      nm.setXYZ(i, n.x, n.y, n.z);
      const t = clamp((v.y - yMin) / Math.max(0.01, yMax - yMin), 0, 1), inner = clamp(dist / R, 0, 1.15);
      const shade = (0.5 + 0.62 * t) * (0.62 + 0.5 * inner) * (0.9 + 0.1 * n.y);
      col.setXYZ(i, clamp(base.r * shade, 0, 1.4), clamp(base.g * shade, 0, 1.4), clamp(base.b * shade * 0.96, 0, 1.4));
    }
    out.push(g);
  }
  return out;
}

/** Trunk with a flared base, a little taper and vertical bark streaks. */
export function trunk(h: number, r0: number, r1: number, hex: number, lean = 0) {
  const g = new THREE.CylinderGeometry(r1, r0, h, 8, 3, true), p = g.attributes.position;
  for (let i = 0; i < p.count; i++) {
    const y = p.getY(i) + h / 2, t = y / h, flare = 1 + 0.55 * Math.pow(1 - t, 5), bark = 1 + 0.07 * Math.sin(Math.atan2(p.getZ(i), p.getX(i)) * 7);
    p.setXYZ(i, (p.getX(i) * flare * bark) + lean * t * t, y, p.getZ(i) * flare * bark);
  }
  g.computeVertexNormals();
  const out = prep(g, hex), col = out.attributes.color as THREE.BufferAttribute, pos = out.attributes.position;
  for (let i = 0; i < col.count; i++) { const s = 0.72 + 0.35 * (pos.getY(i) / h) + 0.12 * Math.sin(Math.atan2(pos.getZ(i), pos.getX(i)) * 7); col.setXYZ(i, col.getX(i) * s, col.getY(i) * s, col.getZ(i) * s); }
  return out;
}
export const branch = (len: number, r: number, x: number, y: number, rz: number, hex: number) => { const g = new THREE.CylinderGeometry(r * 0.6, r, len, 5, 1, true); g.translate(0, len / 2, 0); g.rotateZ(rz); g.translate(x, y, 0); g.computeVertexNormals(); return prep(g, hex); };

export const merge = (parts: THREE.BufferGeometry[]) => mergeGeometries(parts)!;

export function oak() {
  const d = 1, centre = new THREE.Vector3(0, 4.0, 0), R = 2.7;
  const clumps = [
    { geo: clump(1.6, 0, 3.8, 0, d, 0.9, 1), color: 0x2f6a2a }, // dark core
    { geo: clump(2.0, 0, 3.95, 0, d, 0.88, 2), color: 0x4f8f3a }, { geo: clump(1.55, 1.3, 3.3, 0.7, d, 0.88, 3), color: 0x5a9a42 }, { geo: clump(1.45, -1.25, 3.4, -0.8, d, 0.88, 4), color: 0x468436 },
    { geo: clump(1.35, 0.2, 5.0, -0.4, d, 0.9, 5), color: 0x66a84c },
    { geo: clump(1.25, -0.5, 3.5, 1.4, d, 0.9, 6), color: 0x52923c }, { geo: clump(1.15, 1.0, 4.4, -1.2, d, 0.9, 7), color: 0x5c9c44 }, { geo: clump(1.0, -1.4, 4.5, 0.4, d, 0.9, 8), color: 0x57973f },
  ];
  return merge([trunk(3.0, 0.5, 0.26, 0x5e4128), branch(1.5, 0.12, 0.2, 2.6, -0.8, 0x5e4128), branch(1.3, 0.1, -0.2, 2.9, 0.9, 0x5e4128), ...finishFoliage(clumps, centre, R, 2.2, 6.0)]);
}

export function birch() {
  const d = 1, centre = new THREE.Vector3(0, 4.2, 0), R = 1.9;
  const clumps = [
    { geo: clump(1.0, 0, 4.1, 0, d, 1.15, 1), color: 0x6aa03a },
    { geo: clump(1.3, 0, 4.2, 0, d, 1.1, 2), color: 0x8cbf4e }, { geo: clump(0.95, 0.7, 3.3, 0.3, d, 1.1, 3), color: 0x9acb58 }, { geo: clump(0.95, -0.6, 4.9, -0.2, d, 1.1, 4), color: 0x7fb246 },
    { geo: clump(0.85, -0.5, 3.4, 0.7, d, 1.1, 5), color: 0x93c455 },
  ];
  const stem = trunk(3.7, 0.24, 0.12, 0xe9e5da, 0.1);
  const bandsCol = stem.attributes.color as THREE.BufferAttribute, sp = stem.attributes.position;   // dark papery bark bands
  for (let i = 0; i < bandsCol.count; i++) { const band = Math.sin(sp.getY(i) * 9 + sp.getX(i) * 20) > 0.7 ? 0.35 : 1; bandsCol.setXYZ(i, bandsCol.getX(i) * band, bandsCol.getY(i) * band, bandsCol.getZ(i) * band); }
  return merge([stem, ...finishFoliage(clumps, centre, R, 3.0, 5.6)]);
}

/** Layered skirts with ragged, drooping hems. */
export function conifer() {
  const centre = new THREE.Vector3(0, 3.3, 0), R = 2.4, seg = 11;
  const tiers = [[2.3, 2.6, 0.9, 0x2d5a34], [1.9, 2.4, 1.9, 0x346339], [1.5, 2.3, 3.0, 0x3b6c3e], [1.1, 2.1, 4.1, 0x42774a], [0.65, 1.8, 5.1, 0x4a8252]] as const;
  const parts: { geo: THREE.BufferGeometry; color: number }[] = [{ geo: new THREE.ConeGeometry(1.0, 5.0, 8).translate(0, 3.1, 0), color: 0x234a2c }];
  tiers.forEach(([r, h, y, c], ti) => {
    const g = new THREE.ConeGeometry(r, h, seg, 1, true), p = g.attributes.position;
    for (let k = 0; k < p.count; k++) {
      if (p.getY(k) < 0) { const a = Math.atan2(p.getZ(k), p.getX(k)), wave = Math.sin(a * 5.5 + ti), spike = 1 + 0.2 * wave, droop = -0.28 * (0.5 + 0.5 * wave); p.setXYZ(k, p.getX(k) * spike, p.getY(k) + droop, p.getZ(k) * spike); }
    }
    g.translate(0, y + h / 2 - 0.4, 0); g.computeVertexNormals(); parts.push({ geo: g, color: c });
  });
  return merge([trunk(2.2, 0.36, 0.16, 0x4a3524), ...finishFoliage(parts, centre, R, 0.6, 6.0, 0.55)]);
}


const models = new Map<number, THREE.BufferGeometry>();
/** A forest tree for a building's yard: 0 conifer, 1 oak, 2 birch, with vertex colours (draw it with a white vertex-coloured material). Shared: clone before changing it. */
export function treeModel(type: number) {
  let g = models.get(type);
  if (!g) { g = [conifer, oak, birch][type](); models.set(type, g); }
  return g;
}
