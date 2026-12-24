import * as THREE from 'three';
import type { Terrain } from './terrain';
import { wallMats, metalMat, ivyMat, stairMat } from './buildings';
import { growIvy } from './ivy';
import { batteryParts } from './battery';
import { addSnow } from './snow';
import { galleryLengths, linkWalls, towerPosts, insideSide, GATE_HALF, towerBaseHalf, TOWER_FLOOR } from './wallgraph';
import { WALL_TOP } from './wallposts';
import type { OBox } from './pen';

const S = 10;
const TILE = 2;
const HEIGHT = WALL_TOP;                 // wall height by tier
/** Height of a gate's pillars by tier. The opening under the lintel is about 1.1 less: at least 4.3, so a mounted knight with a plume or a spearman with his spear up passes without his head going through the beam. */
const gateTopOf = (t: number) => Math.max(HEIGHT[t] + 1.5 + t * 0.25, 5.4);
/** How thick a wall of each tier is drawn. Stone is broad enough for a real walk (the core's wall is a 2.4-wide obstacle, `wallnet.rs`): defenders stand two abreast behind the parapet. */
export const WALL_THICK = [0.8, 1.2, 2.2, 2.6];
const THICK = WALL_THICK;
/** A rampart (wall option bit 4) is this many times as thick: a broad walk with room for a gun behind the parapet. */
const RAMPART_WIDE = 1.6;
const RAMPART = 16, CROSSBOW = 32, GUN = 64, IVY = 128;   // the wall option bits: rampart, crossbow emplacement, gun emplacement, ivy (catalog.rs)
const DEPTH = 2.4;                        // foundation below ground, hides slopes
/** Distance from a point to the line segment (ax, az)-(bx, bz). */
const distToSegment = (px: number, pz: number, ax: number, az: number, bx: number, bz: number) => { const dx = bx - ax, dz = bz - az, l2 = dx * dx + dz * dz || 1, t = Math.max(0, Math.min(1, ((px - ax) * dx + (pz - az) * dz) / l2)); return Math.hypot(px - (ax + dx * t), pz - (az + dz * t)); };
const GATE_TRIM = GATE_HALF + 0.7;        // wall runs stop at the outer face of a pillar

const WALL = 2, FENCE = 21, GATE = 22, TOWER = 3;
/** A run that joins a tower (wallgraph.ts TOWER_REACH) stops this far inside the face of the wall base the tower stands on, so the joint never shows. */
export const towerTrim = (tier: number) => towerBaseHalf(tier) - 0.25;
const PARAPET = [0, 0.5, 0.7, 0.9];       // height of the parapet on each side of the wall walk
const PARA_W = 0.24;                     // thickness of a parapet
const FLOOR = [0.74, 0.68, 0.6];          // colour of the flagstones of the wall walk, darker than the stone round them
const STEP_RUN = 0.34;                    // one stair step
const STAIR_GAP = 1.4;                   // the inner parapet is open this far along a run from a post with stairs: the stair's landing fills it

interface Range { start: number; end: number; idx: number }
interface Builder { pos: number[]; uv: number[]; col: number[]; nrm: number[]; ranges: Range[]; cur: number[] }
interface Node { x: number; z: number; tier: number; rot: number; idx: number; kind: number; opts: number; shut?: boolean }
/** A walk along the top of a connected stretch of wall, reached by a stair: guards use it. Points are [x, z, y]; `stair` is the foot of the stair, its top step, then the wall walk itself. */
export interface WallWalk { stair: [number, number, number][]; walk: [number, number, number][] }

/**
 * Walls, spiked-log fences and gates are drawn as one continuous mesh: neighbouring pieces link up automatically, the wall
 * follows the ground, and the texture is laid out in world space so it flows along the wall with no overlapping faces.
 * Gates are an archway of two pillars and a lintel in the line of the wall; the wall runs stop at the pillars.
 */
export class Walls {
  group = new THREE.Group();
  private meshes: THREE.Mesh[] = [];
  private ranges: Range[][] = [[], [], [], [], [], [], []];   // (per material: the four tiers, then plain metal for the batteries' guns and irons, the ivy's leaves, the stairs' dressed stone)
  private sig = '';
  /** Walks along wall tops that guards can climb to (by the stairs) and patrol. */
  walks: WallWalk[] = [];
  private hall: [number, number] = [0, 0];
  private pending: { idx: number; foot: [number, number, number]; topStep: [number, number, number] }[] = [];
  private mats = [...wallMats(), metalMat(), ivyMat(), stairMat()].map(m => { const c = m.clone(); c.side = THREE.DoubleSide; c.onBeforeCompile = m.onBeforeCompile; c.customProgramCacheKey = m.customProgramCacheKey; c.userData = { ...m.userData }; addSnow(c); return c; });   // (a clone drops the shader patches: copy them, and snow on the wall tops and walks)

  constructor(private terrain: Terrain) {
    for (let t = 0; t < this.mats.length; t++) {
      const m = new THREE.Mesh(new THREE.BufferGeometry(), this.mats[t]);
      m.castShadow = m.receiveShadow = true; m.frustumCulled = false; this.meshes.push(m); this.group.add(m);
    }
  }

  /** Rebuild from the building list. `version` should change whenever the ground changed. */
  update(flat: Float32Array, version: number, options: ArrayLike<number> = [], shutGates: ArrayLike<number> = []) {
    const shut = new Set<number>(Array.from(shutGates));
    const nodes: Node[] = [];
    this.hall = [flat[2] ?? 0, flat[3] ?? 0];
    for (let i = 0; i < flat.length; i += S) { const k = flat[i]; if (k === WALL || k === FENCE || k === GATE || k === TOWER) nodes.push({ x: flat[i + 2], z: flat[i + 3], tier: flat[i + 1], rot: flat[i + 4], idx: i / S, kind: k, opts: options[i / S] ?? 0, shut: shut.has(i / S) }); }
    const sig = nodes.map(n => `${n.idx}:${n.kind}:${n.x}:${n.z}:${n.tier}:${n.rot}:${n.opts}:${n.shut ? 1 : 0}`).join('|') + '#' + version;
    if (sig === this.sig) return; this.sig = sig;
    this.frames.clear();

    const { edges, adj, degree } = linkWalls(nodes);
    this.segs = edges.filter(([i]) => nodes[i].kind !== FENCE).map(([i, j]) => [nodes[i].x, nodes[i].z, nodes[j].x, nodes[j].z]);

    // a gate stands square across the line of its wall: its axis runs between its two neighbours (or towards the one it has), and each wall run ends on the outer face of a pillar on that axis
    const axis: ([number, number] | null)[] = nodes.map((n, i) => {
      if (n.kind !== GATE) return null;
      const nb = [...adj[i]].map(j => nodes[j]);
      if (nb.length >= 2) { const dx = nb[1].x - nb[0].x, dz = nb[1].z - nb[0].z, d = Math.hypot(dx, dz) || 1; return [dx / d, dz / d] as [number, number]; }
      if (nb.length === 1) { const dx = nb[0].x - n.x, dz = nb[0].z - n.z, d = Math.hypot(dx, dz) || 1; return [dx / d, dz / d] as [number, number]; }
      const a = n.rot * Math.PI / 4; return [Math.cos(a), -Math.sin(a)] as [number, number];
    });
    const trim = (g: number, other: Node): [number, number] => { const u = axis[g]!, n = nodes[g], sgn = (other.x - n.x) * u[0] + (other.z - n.z) * u[1] >= 0 ? 1 : -1; return [n.x + u[0] * sgn * GATE_TRIM, n.z + u[1] * sgn * GATE_TRIM]; };

    // towers only at ends, corners, junctions and where the wall steps down to a lower tier or off a rampart (on the higher side), and every few pieces along a straight run (a palisade keeps a post at each)
    const fixed = nodes.map((n, i) => n.kind === WALL && (n.tier === 0 || [...adj[i]].some(j => nodes[j].kind === WALL && (nodes[j].tier < n.tier || ((n.opts & ~nodes[j].opts) & RAMPART) !== 0))));
    const tower = towerPosts(nodes, adj, fixed, nodes.map(n => n.kind !== WALL));
    // where a plain piece (no tower to hide the joint) bends, the runs either side are carried on past it until their outer faces meet, so the wall turns
    // the corner as one piece instead of two straight lengths butted together
    const bendTan = nodes.map((n, i) => {
      if (n.kind !== WALL || tower[i] || adj[i].size !== 2) return 0;
      const [p, q] = [...adj[i]].map(j => nodes[j]), ax = p.x - n.x, az = p.z - n.z, bx = q.x - n.x, bz = q.z - n.z;
      const c = Math.max(-1, Math.min(1, (ax * bx + az * bz) / ((Math.hypot(ax, az) * Math.hypot(bx, bz)) || 1))), bend = Math.PI - Math.acos(c);
      return Math.tan(Math.min(bend, 1.4) / 2);
    });
    // where a piece's battery stands: on whichever of its runs has the most clear walk between the posts at its two ends (a tower post is as wide as the
    // rampart and more; the gun's carriage is about 1.7 across), in the middle of that clear stretch
    const battery = (n: Node) => n.kind === WALL && n.tier >= 1 && (n.opts & (CROSSBOW | GUN)) !== 0 && (n.opts & RAMPART) !== 0;
    const batSpot = nodes.map((n, i) => {
      if (!battery(n)) return null;
      const clear = (k: number) => tower[k] || nodes[k].kind !== WALL ? THICK[n.tier] * RAMPART_WIDE / 2 + 0.28 + 1.0 : 1.0;
      let best: { j: number; at: number; room: number } | null = null;
      for (const j of adj[i]) {
        const L = Math.hypot(nodes[j].x - n.x, nodes[j].z - n.z), a = clear(i), e = L - (nodes[j].kind === GATE ? GATE_HALF + 1.9 : clear(j));
        if (!best || e - a > best.room) best = { j, at: e >= a ? (a + e) / 2 : L / 2, room: e - a };
      }
      return best;
    });
    this.pending = [];
    const b: Builder[] = this.mats.map(() => ({ pos: [], uv: [], col: [], nrm: [], ranges: [], cur: [1, 1, 1] }));
    for (const [i, j] of edges) {
      const A = nodes[i], B = nodes[j], idx = Math.min(A.idx, B.idx);
      // a tower in the line of the wall: the run comes up to it from the piece beside it (and takes that piece's style)
      const end = (n: Node) => n.kind === GATE || n.kind === TOWER;
      if (A.kind === FENCE) { this.fenceRun(b[0], A.x, A.z, B.x, B.z, idx); continue; }
      // a run that would cross a gate's doorway (on a tight curve two pieces either side of a gate can link directly) is not drawn: the doorway must stay open
      if (A.kind !== GATE && B.kind !== GATE && nodes.some(n => n.kind === GATE && distToSegment(n.x, n.z, A.x, A.z, B.x, B.z) < GATE_HALF + 0.4)) continue;
      let ax = A.x, az = A.z, bx = B.x, bz = B.z;
      const L = Math.hypot(bx - ax, bz - az), ux = (bx - ax) / (L || 1), uz = (bz - az) / (L || 1);
      if (A.kind === GATE) [ax, az] = trim(i, B);
      if (B.kind === GATE) [bx, bz] = trim(j, A);
      if (A.kind === TOWER) { ax += ux * towerTrim(A.tier); az += uz * towerTrim(A.tier); }
      if (B.kind === TOWER) { bx -= ux * towerTrim(B.tier); bz -= uz * towerTrim(B.tier); }
      const half = this.thk(Math.min(3, end(A) ? B.tier : end(B) ? A.tier : Math.min(A.tier, B.tier))) / 2 * (A.kind === WALL && B.kind === WALL && (A.opts & RAMPART) !== 0 && (B.opts & RAMPART) !== 0 ? RAMPART_WIDE : 1);
      // the mitre: at a bent plain joint the end is cut on the slant, the outer face carried on and the inner one cut short by half the thickness times
      // tan(bend / 2), so the faces of the two runs meet; the sign says which side the other run (the inside of the bend) lies on
      const side = (k: number, from: Node) => { const o = [...adj[k]].map(m => nodes[m]).find(m => m !== (k === i ? B : A)) ?? from; return (-uz * (o.x - from.x) + ux * (o.z - from.z)) >= 0 ? 1 : -1; };
      const mA = bendTan[i] ? side(i, A) * bendTan[i] * half : 0, mB = bendTan[j] ? -side(j, B) * bendTan[j] * half : 0;
      // the wall beside a gate sets the style of the run
      const t = Math.min(3, end(A) ? B.tier : end(B) ? A.tier : Math.min(A.tier, B.tier));
      // the side that faces the village (the town hall), and any open stretch where a stair comes up at either end
      const mx = (ax + bx) / 2, mz = (az + bz) / 2, inner = this.inSide(mx, mz, -uz, ux);
      const gaps: [number, number][] = [], Lr = Math.hypot(bx - ax, bz - az);
      // an embrasure in the outer parapet where a battery on either end fires through it
      const ports: [number, number][] = [];
      const pA = batSpot[i], pB = batSpot[j];
      if (pA && pA.j === j) ports.push([pA.at - 0.75, pA.at + 0.75]);
      if (pB && pB.j === i) ports.push([Lr - pB.at - 0.75, Lr - pB.at + 0.75]);
      if (A.kind === WALL && A.opts & 1) gaps.push([0, STAIR_GAP]);
      if (B.kind === WALL && B.opts & 1) gaps.push([Lr - STAIR_GAP, Lr]);
      // a run between two rampart pieces is a rampart; one between a rampart and a plain wall is plain (the rampart's own post makes the step)
      this.wide = A.kind === WALL && B.kind === WALL && (A.opts & RAMPART) !== 0 && (B.opts & RAMPART) !== 0 ? RAMPART_WIDE : 1;
      if (Math.hypot(bx - ax, bz - az) > 0.4 && !(end(A) && end(B))) this.segment(b[t], ax, az, bx, bz, t, idx, inner, gaps, mA, mB, ports);
      // ivy: each piece that has it grows it over its own half of the run, on both faces (clear of a tower's footing)
      // (where a plain post's buttress stands proud of the face, the leaves climb over it)
      if (t >= 1 && ((A.opts | B.opts) & IVY)) {
        const own = (k: number) => THICK[nodes[k].tier] * ((nodes[k].opts & RAMPART) !== 0 ? RAMPART_WIDE : 1) / 2;
        const butt = (k: number) => nodes[k].kind === WALL && nodes[k].tier >= 1 && !tower[k] && bendTan[k] <= 0.05 ? own(k) + 0.2 : 0;
        const bA = butt(i), bB = butt(j), lowA = HEIGHT[A.tier] - 0.45, lowB = HEIGHT[B.tier] - 0.45;
        const depth = (s: number, h: number) => Math.max(half, s < bA && h < lowA ? bA : 0, s > Lr - bB && h < lowB ? bB : 0);
        for (const [N, k, from, to] of [[A, i, 0, Lr / 2], [B, j, Lr / 2, Lr]] as const) {
          if (N.kind !== WALL || (N.opts & IVY) === 0) continue;
          const clear = tower[k] ? own(k) + 0.5 : 0;
          this.ivyRun(b[5], ax, az, ux, uz, N === A ? from + clear : from, N === B ? to - clear : to, depth, t, N.idx);
        }
      }
      this.wide = 1;
    }
    nodes.forEach((n, i) => {
      const th = n.tier;
      if (n.kind === TOWER) {   // a tower in a wall stands on a solid block of that wall's masonry (the highest tier it joins) up to its platform; the tower model is its top alone (buildings.ts, wallTowers)
        if (!adj[i].size) return;   // (one standing alone is the building as it always was)
        const nb = [...adj[i]].map(j => nodes[j]), t = Math.min(3, Math.max(...nb.map(m => m.tier))), d = Math.hypot(nb[0].x - n.x, nb[0].z - n.z) || 1;
        const start = b[t].pos.length / 9;
        this.pillar(b[t], n.x, n.z, towerBaseHalf(n.tier), TOWER_FLOOR[Math.min(3, n.tier)], t, false, undefined, [(nb[0].x - n.x) / d, (nb[0].z - n.z) / d]);
        b[t].ranges.push({ start, end: b[t].pos.length / 9, idx: n.idx });
        return;
      }
      if (n.kind === FENCE) { if (degree[i] === 0) { const a = n.rot * Math.PI / 4, dx = Math.cos(a) * 1.8, dz = -Math.sin(a) * 1.8; this.fenceRun(b[0], n.x - dx, n.z - dz, n.x + dx, n.z + dz, n.idx); } return; }
      if (n.kind === GATE) {
        const [ux, uz] = axis[i]!;
        this.gate(b[th], n.x, n.z, ux, uz, th, n.idx, n.opts, !!n.shut); return;
      }
      if (degree[i] === 0) { const a = n.rot * Math.PI / 4, dx = Math.cos(a) * 2.4, dz = -Math.sin(a) * 2.4; this.segment(b[th], n.x - dx, n.z - dz, n.x + dx, n.z + dz, th, n.idx); }
      const dirs: [number, number][] = [...adj[i]].map(j => { const d = Math.hypot(nodes[j].x - n.x, nodes[j].z - n.z) || 1; return [(nodes[j].x - n.x) / d, (nodes[j].z - n.z) / d] as [number, number]; });
      this.wide = n.kind === WALL && (n.opts & RAMPART) !== 0 ? RAMPART_WIDE : 1;
      if (n.kind === WALL) this.frames.set(n.idx, { x: n.x, z: n.z, ux: dirs[0]?.[0] ?? 1, uz: dirs[0]?.[1] ?? 0, tier: th, wide: this.wide });
      this.post(b[th], n.x, n.z, th, n.idx, dirs, tower[i], bendTan[i] > 0.05);
      if (degree[i] === 0 && th >= 1 && n.opts & IVY) { const a = n.rot * Math.PI / 4, ux = Math.cos(a), uz = -Math.sin(a), d = this.thk(th) / 2; this.ivyRun(b[5], n.x - ux * 2.4, n.z - uz * 2.4, ux, uz, 0, 4.8, () => d, th, n.idx); }
      this.decorate(b, n, th, dirs, tower[i], batSpot[i] ? [nodes[batSpot[i]!.j], batSpot[i]!.at] : null, [...adj[i]].map(j => {
        const own = batSpot[i], other = batSpot[j], ports: number[] = [];
        if (own && own.j === j) ports.push(own.at);
        if (other && other.j === i) ports.push(Math.hypot(nodes[j].x - n.x, nodes[j].z - n.z) - other.at);
        return ports;
      }));
      this.wide = 1;
    });

    this.walks = this.buildWalks(nodes, adj);
    for (let t = 0; t < this.mats.length; t++) {
      const g = new THREE.BufferGeometry();
      g.setAttribute('position', new THREE.Float32BufferAttribute(b[t].pos, 3));
      g.setAttribute('uv', new THREE.Float32BufferAttribute(b[t].uv, 2));
      g.setAttribute('color', new THREE.Float32BufferAttribute(b[t].col, 3));   // the materials use vertex colours; without any the wall renders black
      g.setAttribute('normal', new THREE.Float32BufferAttribute(b[t].nrm, 3));
      this.meshes[t].geometry.dispose(); this.meshes[t].geometry = g; this.ranges[t] = b[t].ranges;
    }
  }


  /** The wall walks guards can use: every connected stretch of stone wall that has a stair. A walk goes along the stretch from the stair and back again. */
  private buildWalks(nodes: Node[], adj: Set<number>[]): WallWalk[] {
    const out: WallWalk[] = [], seen = new Set<number>();
    const stoneOf = (n: Node) => (n.kind === GATE || n.kind === WALL) && n.tier >= 1;
    const floor = (n: Node): [number, number, number] => {
      if (n.kind === GATE) { const t = Math.min(3, n.tier), top = gateTopOf(t); return [n.x, n.z, this.gy(n.x, n.z) + top + (t >= 1 ? 0.3 : 0)]; }
      return [n.x, n.z, this.gy(n.x, n.z) + HEIGHT[Math.min(3, n.tier)]];
    };
    nodes.forEach((n, i) => {
      if (seen.has(i) || !stoneOf(n)) return;
      // the connected stone stretch round this node
      const comp: number[] = [], q = [i]; seen.add(i);
      while (q.length) { const c = q.pop()!; comp.push(c); for (const j of adj[c]) if (!seen.has(j) && stoneOf(nodes[j])) { seen.add(j); q.push(j); } }
      const stair = this.pending.find(p => comp.some(c => nodes[c].idx === p.idx)); if (!stair || comp.length < 2) return;
      // a walk visiting every node of the stretch (depth first, coming back along the same way at a dead end)
      const start = comp.find(c => nodes[c].idx === stair.idx)!, order: number[] = [], vis = new Set<number>();
      const dfs = (c: number) => { vis.add(c); order.push(c); for (const j of adj[c]) if (!vis.has(j) && comp.includes(j)) { dfs(j); order.push(c); } };
      dfs(start);
      out.push({ stair: [stair.foot, stair.topStep], walk: order.map(c => floor(nodes[c])) });
    });
    return out;
  }

  dispose() { this.meshes.forEach(m => m.geometry.dispose()); this.mats.forEach(m => m.dispose()); }

  private gy(x: number, z: number) { return Math.max(-0.3, this.terrain.heightAt(x, z)); }

  private tri(b: Builder, p: number[][], uv: number[][]) {
    // a flat face: its normal as three's computeVertexNormals gives one, (c - b) x (a - b)
    const [a, q, c] = p, ex = c[0] - q[0], ey = c[1] - q[1], ez = c[2] - q[2], fx = a[0] - q[0], fy = a[1] - q[1], fz = a[2] - q[2];
    let nx = ey * fz - ez * fy, ny = ez * fx - ex * fz, nz = ex * fy - ey * fx; const l = Math.hypot(nx, ny, nz) || 1; nx /= l; ny /= l; nz /= l;
    for (let k = 0; k < 3; k++) { b.pos.push(...p[k]); b.uv.push(...uv[k]); b.col.push(...b.cur); b.nrm.push(nx, ny, nz); }
  }
  /** Add a ready-made (smooth-shaded) geometry, moved by `m`, in the colour `col`. */
  private addGeo(b: Builder, geo: THREE.BufferGeometry, m: THREE.Matrix4, col: number[]) {
    const g = (geo.index ? geo.toNonIndexed() : geo.clone()).applyMatrix4(m), P = g.attributes.position, N = g.attributes.normal, U = g.attributes.uv;
    for (let i = 0; i < P.count; i++) { b.pos.push(P.getX(i), P.getY(i), P.getZ(i)); b.nrm.push(N.getX(i), N.getY(i), N.getZ(i)); b.uv.push(U.getX(i), U.getY(i)); b.col.push(...col); }
    g.dispose();
  }
  private quad(b: Builder, a: number[], bb: number[], c: number[], d: number[], ua: number[], ub: number[], uc: number[], ud: number[]) {
    this.tri(b, [a, bb, c], [ua, ub, uc]); this.tri(b, [a, c, d], [ua, uc, ud]);
  }

  /** An upright box with its long axis along (ux, uz), from y0 to y1; the top and the four sides. */
  private obox(b: Builder, cx: number, cz: number, ux: number, uz: number, hl: number, hw: number, y0: number, y1: number, top = true) {
    const nx = -uz, nz = ux, c = (a: number, l: number) => [cx + ux * hl * a + nx * hw * l, cz + uz * hl * a + nz * hw * l] as const;
    const k = [c(-1, -1), c(1, -1), c(1, 1), c(-1, 1)];
    for (let f = 0; f < 4; f++) { const a = k[f], d = k[(f + 1) % 4], w = Math.hypot(d[0] - a[0], d[1] - a[1]); this.quad(b, [a[0], y0, a[1]], [d[0], y0, d[1]], [d[0], y1, d[1]], [a[0], y1, a[1]], [0, y0 / TILE], [w / TILE, y0 / TILE], [w / TILE, y1 / TILE], [0, y1 / TILE]); }
    if (top) this.quad(b, [k[0][0], y1, k[0][1]], [k[1][0], y1, k[1][1]], [k[2][0], y1, k[2][1]], [k[3][0], y1, k[3][1]], [0, 0], [hl * 2 / TILE, 0], [hl * 2 / TILE, hw * 2 / TILE], [0, hw * 2 / TILE]);
  }

  /** A wall run: a straight wall with a flagstone wall walk along the top and a parapet on each side (low on timber and plain stone, battlemented on the top tier).
   *  `inner` is +1 or -1: the side of the wall that faces the village. `gaps` are stretches of the inner parapet that are left open, where a stair comes up. */
  /** `mA`, `mB`: a mitre at either end: a point `f` of the way across (-1 .. 1) ends at `f * mA` from the start and `L + f * mB` from the end. */
  private segment(b: Builder, ax: number, az: number, bx: number, bz: number, tier: number, idx: number, inner = 1, gaps: [number, number][] = [], mA = 0, mB = 0, ports: [number, number][] = []) {
    const L = Math.hypot(bx - ax, bz - az); if (L < 0.2) return;
    const ux = (bx - ax) / L, uz = (bz - az) / L, nx = -uz, nz = ux, th = this.thk(tier) / 2, H = HEIGHT[tier], pw = tier === 0 ? 0 : PARA_W;
    const start = b.pos.length / 9;
    const W = (s: number, f: number) => s + f * (mA * (1 - s / L) + mB * (s / L));   // (the mitre, spread along the run so the ends come out slanted)
    const P = (s: number, side: number) => { const w = W(s, side); return [ax + ux * w + nx * th * side, az + uz * w + nz * th * side] as const; };
    const u = (s: number) => (s + idx * 0.37) / TILE;
    const stops: number[] = []; for (let s = 0; s < L - 0.01; s += 1.0) stops.push(s); stops.push(L);
    for (let i = 0; i < stops.length - 1; i++) {
      const s0 = stops[i], s1 = stops[i + 1], c0 = P(s0, 0), c1 = P(s1, 0), g0 = this.gy(c0[0], c0[1]), g1 = this.gy(c1[0], c1[1]);
      const f0 = Math.min(g0, this.gy(c0[0] + nx * 3, c0[1] + nz * 3), this.gy(c0[0] - nx * 3, c0[1] - nz * 3)) - 0.7, f1 = Math.min(g1, this.gy(c1[0] + nx * 3, c1[1] + nz * 3), this.gy(c1[0] - nx * 3, c1[1] - nz * 3)) - 0.7;   // foundation: down to the lowest ground beside the wall
      for (const side of [1, -1]) {
        const p0 = P(s0, side), p1 = P(s1, side);
        this.quad(b, [p0[0], f0, p0[1]], [p1[0], f1, p1[1]], [p1[0], g1 + H, p1[1]], [p0[0], g0 + H, p0[1]], [u(s0), f0 / TILE], [u(s1), f1 / TILE], [u(s1), (g1 + H) / TILE], [u(s0), (g0 + H) / TILE]);
      }
      // the wall top: parapet strips either side of the paved walk
      const fw = th - pw, strips: [number, number, boolean][] = pw > 0 ? [[1, fw / th, false], [fw / th, -fw / th, true], [-fw / th, -1, false]] : [[1, -1, false]];
      for (const [a, c, floor] of strips) {
        const l0 = P(s0, a), l1 = P(s1, a), r1 = P(s1, c), r0 = P(s0, c);
        b.cur = floor ? [FLOOR[0], FLOOR[1], FLOOR[2]] : [1, 1, 1];
        this.quad(b, [l0[0], g0 + H, l0[1]], [l1[0], g1 + H, l1[1]], [r1[0], g1 + H, r1[1]], [r0[0], g0 + H, r0[1]], [u(s0), 0], [u(s1), 0], [u(s1), this.thk(tier) / TILE], [u(s0), this.thk(tier) / TILE]);
        b.cur = [1, 1, 1];
      }
      // parapets
      if (pw > 0) for (const side of [1, -1]) {
        const open = (side === inner ? gaps : ports).some(([a, c]) => s1 > a && s0 < c);
        if (open) continue;
        const gm = Math.min(g0, g1) + H - 0.04, ph = PARAPET[tier] + 0.04;
        // A slight coping overhang separates the parapet face from the curtain below.
        const off = th - pw / 2 + 0.035;
        if (tier === 3) {   // battlements: a merlon 0.62 long, then an embrasure
          const m0 = s0, m1 = Math.min(s1, s0 + 0.62);
          const w0 = W(m0, side * off / th), w1 = W(m1, side * off / th);
          this.obox(b, ax + ux * (w0 + w1) / 2 + nx * off * side, az + uz * (w0 + w1) / 2 + nz * off * side, ux, uz, (w1 - w0) / 2, pw / 2, gm, gm + ph + 0.1);
        } else { const w0 = W(s0, side * off / th), w1 = W(s1, side * off / th); this.obox(b, ax + ux * (w0 + w1) / 2 + nx * off * side, az + uz * (w0 + w1) / 2 + nz * off * side, ux, uz, (w1 - w0) / 2, pw / 2, gm, gm + ph); }
      }
    }
    for (const s of [0, L]) { // end caps
      const l = P(s, 1), r = P(s, -1), g = this.gy(ax + ux * s, az + uz * s), gf = Math.min(g, this.gy(l[0] + nx * 2.5, l[1] + nz * 2.5), this.gy(r[0] - nx * 2.5, r[1] - nz * 2.5)) - 0.7;
      this.quad(b, [l[0], gf, l[1]], [r[0], gf, r[1]], [r[0], g + H, r[1]], [l[0], g + H, l[1]], [0, gf / TILE], [this.thk(tier) / TILE, gf / TILE], [this.thk(tier) / TILE, (g + H) / TILE], [0, (g + H) / TILE]);
    }
    b.ranges.push({ start, end: b.pos.length / 9, idx });
  }

  /** A flight of stone steps built against the village side of a wall, running along it and rising towards the post at (x, z). It ends in a landing level with the wall walk,
   *  where the inner parapet is left open (the first STAIR_GAP of the run), so a guard at the top turns onto the walk instead of stepping off into the air. */
  private stairs(bs: Builder[], x: number, z: number, ux: number, uz: number, inner: number, tier: number, idx: number) {
    // a body of darker dressed stone (not the wall's own masonry), an oak plank on each step and on the landing, and a timber railing on the open side
    const stone = bs[6], wood = bs[0], H = HEIGHT[tier], th = this.thk(tier) / 2, nx = -uz * inner, nz = ux * inner, n = Math.ceil(H / 0.34), off = th + 0.62;
    const s0 = stone.pos.length / 9, w0 = wood.pos.length / 9, gTop = this.gy(x, z) + H;
    const at = (k: number) => STAIR_GAP + (k - 1) * STEP_RUN + STEP_RUN / 2, topOf = (k: number, g: number) => Math.max(g + 0.1, gTop - k * (H / n));
    // the landing: from the post's footing to the end of the parapet's gap, reaching right back to the wall's face so it joins the wall walk
    {
      const a = 0.4, e = STAIR_GAP, inA = th - 0.02, outA = off + 0.56, mid = (a + e) / 2, across = (inA + outA) / 2;
      const cx = x + ux * mid + nx * across, cz = z + uz * mid + nz * across, g = Math.min(this.gy(cx, cz), this.gy(x + ux * e + nx * outA, z + uz * e + nz * outA));
      stone.cur = [0.92, 0.9, 0.88]; this.obox(stone, cx, cz, ux, uz, (e - a) / 2 + 0.005, (outA - inA) / 2, g - 0.5, gTop - 0.06);
      wood.cur = [0.7, 0.55, 0.4]; this.obox(wood, cx, cz, ux, uz, (e - a) / 2 + 0.01, (outA - inA) / 2 + 0.02, gTop - 0.06, gTop + 0.02);
    }
    for (let k = 1; k < n; k++) {
      const s = at(k), cx = x + ux * s + nx * off, cz = z + uz * s + nz * off, g = this.gy(cx, cz), top = topOf(k, g);
      stone.cur = [0.92, 0.9, 0.88]; this.obox(stone, cx, cz, ux, uz, STEP_RUN / 2 + 0.005, 0.56, g - 0.5, top - 0.06);
      // the tread: a plank a little proud of the riser, darker towards the worn middle of the stair
      wood.cur = k % 2 ? [0.78, 0.62, 0.46] : [0.72, 0.57, 0.42]; this.obox(wood, cx + ux * 0.02, cz + uz * 0.02, ux, uz, STEP_RUN / 2 + 0.03, 0.6, top - 0.06, top + 0.03);
    }
    // the railing: level along the landing's open edge, then down the flight with a post every few steps and at the foot
    const ro = off + 0.6 - 0.07, rh = 0.9;
    wood.cur = [0.55, 0.42, 0.3];
    const rail: [number, number, number][] = [];
    const post = (s: number, top: number) => { const cx = x + ux * s + nx * ro, cz = z + uz * s + nz * ro; this.obox(wood, cx, cz, ux, uz, 0.06, 0.06, top - 0.1, top + rh); rail.push([cx, top + rh, cz]); };
    post(0.45, gTop); post(STAIR_GAP - 0.06, gTop);
    const steps: number[] = []; for (let k = 3; k < n; k += 3) steps.push(k); if (n > 1 && steps[steps.length - 1] !== n - 1) steps.push(n - 1);
    for (const k of steps) { const s = at(k); post(s, topOf(k, this.gy(x + ux * s + nx * ro, z + uz * s + nz * ro))); }
    for (let r = 0; r < rail.length - 1; r++) this.beam(wood, rail[r], rail[r + 1], 0.05);
    for (let r = 0; r < rail.length - 1; r++) this.beam(wood, [rail[r][0], rail[r][1] - rh * 0.5, rail[r][2]], [rail[r + 1][0], rail[r + 1][1] - rh * 0.5, rail[r + 1][2]], 0.035);   // a lower rail
    wood.cur = [1, 1, 1]; stone.cur = [1, 1, 1];
    stone.ranges.push({ start: s0, end: stone.pos.length / 9, idx }); wood.ranges.push({ start: w0, end: wood.pos.length / 9, idx });
    const foot = STAIR_GAP + (n - 1) * STEP_RUN, bx = x + ux * foot + nx * off, bz = z + uz * foot + nz * off;
    // (a guard comes up onto the middle of the landing, then turns in to the wall walk)
    return { foot: [bx, bz, this.gy(bx, bz)] as [number, number, number], top: [x + ux * (0.4 + STAIR_GAP) / 2 + nx * off, z + uz * (0.4 + STAIR_GAP) / 2 + nz * off, gTop] as [number, number, number] };
  }

  /** A square timber from `p` to `q`, `w` its half thickness (a handrail: it may slope). */
  private beam(b: Builder, p: [number, number, number], q: [number, number, number], w: number) {
    const dx = q[0] - p[0], dy = q[1] - p[1], dz = q[2] - p[2], L = Math.hypot(dx, dy, dz); if (L < 0.01) return;
    const hl = Math.hypot(dx, dz) || 1, sx = -dz / hl, sz = dx / hl;   // (level, across the beam)
    const ux = (dy * sz) / L, uy = (dz * sx - dx * sz) / L, uz = (-dy * sx) / L;   // (across it, the other way: d × s)
    const c = (o: [number, number, number], a: number, e: number) => [o[0] + (sx * a + ux * e) * w, o[1] + uy * e * w, o[2] + (sz * a + uz * e) * w];
    const ring: [number, number][] = [[-1, -1], [1, -1], [1, 1], [-1, 1]];
    for (let k = 0; k < 4; k++) {
      const [a0, e0] = ring[k], [a1, e1] = ring[(k + 1) % 4];
      this.quad(b, c(p, a0, e0), c(p, a1, e1), c(q, a1, e1), c(q, a0, e0), [0, 0], [0.1, 0], [0.1, L / TILE], [0, L / TILE]);
    }
  }

  /** A square pillar from below the ground up to `top` above it, with a stone cap on the better tiers. */
  private pillar(b: Builder, x: number, z: number, w: number, top: number, tier: number, cap: boolean, absTop?: number, ax: [number, number] = [1, 0]) {
    const [ux, uz] = ax, nx = -uz, nz = ux, rot = (px: number, pz: number) => [x + ux * px + nx * pz, z + uz * px + nz * pz] as const;
    const g = this.gy(x, z), y1 = absTop ?? g + top, y0 = Math.min(g, this.gy(x + w + 2.5, z), this.gy(x - w - 2.5, z), this.gy(x, z + w + 2.5), this.gy(x, z - w - 2.5)) - 0.7;
    const corners = [rot(-w, -w), rot(w, -w), rot(w, w), rot(-w, w)];
    for (let k = 0; k < 4; k++) {
      const a = corners[k], c = corners[(k + 1) % 4];
      this.quad(b, [a[0], y0, a[1]], [c[0], y0, c[1]], [c[0], y1, c[1]], [a[0], y1, a[1]], [0, y0 / TILE], [w * 2 / TILE, y0 / TILE], [w * 2 / TILE, y1 / TILE], [0, y1 / TILE]);
    }
    this.quad(b, [corners[0][0], y1, corners[0][1]], [corners[1][0], y1, corners[1][1]], [corners[2][0], y1, corners[2][1]], [corners[3][0], y1, corners[3][1]], [0, 0], [1, 0], [1, 1], [0, 1]);
    if (cap && tier >= 1) { // stone cap
      const c = w + 0.12, y2 = y1 + 0.28;
      const cc = [rot(-c, -c), rot(c, -c), rot(c, c), rot(-c, c)];
      for (let k = 0; k < 4; k++) { const a = cc[k], d = cc[(k + 1) % 4]; this.quad(b, [a[0], y1, a[1]], [d[0], y1, d[1]], [d[0], y2, d[1]], [a[0], y2, a[1]], [0, 0], [1, 0], [1, 0.3], [0, 0.3]); }
      this.quad(b, [cc[0][0], y2, cc[0][1]], [cc[1][0], y2, cc[1][1]], [cc[2][0], y2, cc[2][1]], [cc[3][0], y2, cc[3][1]], [0, 0], [1, 0], [1, 1], [0, 1]);
    }
  }

  /** A post where wall pieces meet, squared to the wall. As a `tower` (on the stone tiers) it stands higher than the wall walk and has a doorway through it on
   *  each side the wall runs in, so a guard can walk straight through; otherwise it is only a buttress against both faces (none where the wall bends: the runs are mitred there), capped below the parapet, and the
   *  walk and its battlements run on over it unbroken, as on a real curtain wall between its towers. */
  private post(b: Builder, x: number, z: number, tier: number, idx: number, dirs: [number, number][] = [], tower = true, bent = false) {
    const start = b.pos.length / 9, H = HEIGHT[tier], ax: [number, number] = dirs[0] ? [dirs[0][0], dirs[0][1]] : [1, 0];
    if (!tower && tier >= 1) {
      if (!bent) this.pillar(b, x, z, this.thk(tier) / 2 + 0.2, H - 0.75, tier, true, undefined, ax);   // (a bent joint is mitred: no buttress, which would stand askew)
      b.ranges.push({ start, end: b.pos.length / 9, idx }); return;
    }
    const w = this.thk(tier) / 2 + 0.28;
    this.pillar(b, x, z, w, H + (tier === 0 ? 0.35 : tier === 3 ? 1.5 : 0.9), tier, true, undefined, ax);
    if (tier >= 1) for (const [dx, dz] of dirs) this.door(b, x + dx * (w + 0.015), z + dz * (w + 0.015), dx, dz, this.gy(x, z) + H, tier);
    b.ranges.push({ start, end: b.pos.length / 9, idx });
  }

  /** A low doorway in the face of a post or gate pillar: a dark opening in a lighter frame, standing at the level of the wall walk. */
  private door(b: Builder, x: number, z: number, dx: number, dz: number, floorY: number, tier: number) {
    const nx = -dz, nz = dx, hw = 0.34, h = 1.15 + tier * 0.05, fw = 0.1;
    const q = (w: number, y0: number, y1: number, out: number, col: number[], cx = 0) => { const a = [x + nx * (cx - w) + dx * out, z + nz * (cx - w) + dz * out], c = [x + nx * (cx + w) + dx * out, z + nz * (cx + w) + dz * out]; b.cur = col; this.quad(b, [a[0], y0, a[1]], [c[0], y0, c[1]], [c[0], y1, c[1]], [a[0], y1, a[1]], [0, 0], [0.1, 0], [0.1, 0.1], [0, 0.1]); b.cur = [1, 1, 1]; };
    q(hw + fw, floorY, floorY + h + fw, 0.025, [1.15, 1.12, 1.05]);   // pale frame
    q(hw, floorY, floorY + h, 0.05, [0.07, 0.05, 0.04]);              // the dark opening
  }

  /** A gateway: two pillars and a lintel across the opening, in the line of the wall (axis u). */
  private gate(b: Builder, x: number, z: number, ux: number, uz: number, tier: number, idx: number, opts = 0, shut = false) {
    const start = b.pos.length / 9, H = HEIGHT[tier], pw = Math.max(0.72 + tier * 0.06, THICK[tier] / 2 + 0.12), top = gateTopOf(tier), nx = -uz, nz = ux;
    const gTop = Math.max(this.gy(x, z), this.gy(x + ux * GATE_HALF, z + uz * GATE_HALF), this.gy(x - ux * GATE_HALF, z - uz * GATE_HALF)) + top;   // one height for both pillars and the lintel, even on a slope
    for (const s of [-1, 1]) this.pillar(b, x + ux * GATE_HALF * s, z + uz * GATE_HALF * s, pw, top, tier, true, gTop, [ux, uz]);
    // lintel: a beam between the pillars, clear of the ground by about 2.9
    const g0 = gTop - top, yb = gTop - 0.08, ya = yb - 1.0, hl = pw + 0.07, a0 = -GATE_HALF, a1 = GATE_HALF;   // a hair lower and wider than the pillars, so no face lies in the same plane as theirs (that flickers)
    const P = (s: number, side: number) => [x + ux * s + nx * hl * side, z + uz * s + nz * hl * side] as const;
    for (const side of [1, -1]) { const p = P(a0, side), q = P(a1, side); this.quad(b, [p[0], ya, p[1]], [q[0], ya, q[1]], [q[0], yb, q[1]], [p[0], yb, p[1]], [0, 0], [4, 0], [4, 1], [0, 1]); }
    { const p = P(a0, 1), q = P(a1, 1), r = P(a1, -1), s2 = P(a0, -1);
      this.quad(b, [p[0], yb, p[1]], [q[0], yb, q[1]], [r[0], yb, r[1]], [s2[0], yb, s2[1]], [0, 0], [4, 0], [4, 1], [0, 1]);
      this.quad(b, [s2[0], ya, s2[1]], [r[0], ya, r[1]], [q[0], ya, q[1]], [p[0], ya, p[1]], [0, 0], [4, 0], [4, 1], [0, 1]); }
    if (shut) {   // the doors are closed: two heavy timber leaves with iron bands fill the opening between the pillars
      const open = GATE_HALF - pw + 0.12, y0 = g0 - 0.3, y1 = ya + 0.02, gh = y1 - y0, wood: number[] = [0.42, 0.27, 0.15], iron: number[] = [0.2, 0.2, 0.22];
      b.cur = wood; this.obox(b, x, z, ux, uz, open, 0.16, y0, y1, false);
      b.cur = [0.3, 0.19, 0.1]; this.obox(b, x, z, ux, uz, 0.05, 0.22, y0, y1);   // the seam where the leaves meet
      b.cur = iron; for (const f of [0.22, 0.52, 0.8]) this.obox(b, x, z, ux, uz, open, 0.19, y0 + gh * f - 0.1, y0 + gh * f + 0.1);
      b.cur = [1, 1, 1];
    } else
    // a few portcullis bars hanging under the lintel
    for (let k = -3; k <= 3; k++) { const p = P(k * 0.38, 0), w = 0.05; this.quad(b, [p[0] - nx * w, ya - 1.0, p[1] - nz * w], [p[0] + nx * w, ya - 1.0, p[1] + nz * w], [p[0] + nx * w, ya, p[1] + nz * w], [p[0] - nx * w, ya, p[1] - nz * w], [0, 0], [0.1, 0], [0.1, 0.5], [0, 0.5]); }
    if (tier >= 1) for (const sgn of [-1, 1]) this.door(b, x + ux * sgn * (GATE_HALF + pw + 0.015), z + uz * sgn * (GATE_HALF + pw + 0.015), ux * sgn, uz * sgn, this.gy(x + ux * GATE_HALF * sgn, z + uz * GATE_HALF * sgn) + HEIGHT[tier], tier);
    if (opts) this.decorateGate(b, x, z, ux, uz, tier, gTop, pw, opts);
    b.ranges.push({ start, end: b.pos.length / 9, idx });
  }


  /** A pennant on a pole: the pole is timber, the cloth a coloured flag. */
  private pennant(b: Builder, x: number, y: number, z: number, h: number, ux: number, uz: number, col: number[]) {
    this.obox(b, x, z, 1, 0, 0.04, 0.04, y, y + h);
    b.cur = col; const nx = -uz, nz = ux;
    this.quad(b, [x, y + h - 0.1, z], [x + ux * 0.9, y + h - 0.2, z + uz * 0.9], [x + ux * 0.9, y + h - 0.7, z + uz * 0.9], [x, y + h - 0.75, z], [0, 0], [0.4, 0], [0.4, 0.3], [0, 0.3]);
    this.quad(b, [x, y + h - 0.75, z], [x + ux * 0.9, y + h - 0.7, z + uz * 0.9], [x + ux * 0.9, y + h - 0.2, z + uz * 0.9], [x, y + h - 0.1, z], [0, 0.3], [0.4, 0.3], [0.4, 0], [0, 0]);
    void nx; void nz; b.cur = [1, 1, 1];
  }
  /** The runs of wall (not fences), for telling inside from outside. */
  private segs: number[][] = [];
  /** Each wall piece's frame as `decorate` sees it (the way along its first run, its tier and width), for the stair ghost. */
  private frames = new Map<number, { x: number; z: number; ux: number; uz: number; tier: number; wide: number }>();

  /** The stair flight a wall piece (building `idx`) would get with the stairs option, as boxes: the landing and each step, on the side `stairs` builds it on (the village
   *  side), at the same places and heights. Null for anything that is not a wall piece. The wall designer shows these as a ghost before the stair is built. */
  stairGhost(idx: number): OBox[] | null {
    const f = this.frames.get(idx); if (!f) return null;
    const { x, z, ux, uz, tier } = f, nx0 = -uz, nz0 = ux;
    const inner = this.inSide(x + ux * 1.2, z + uz * 1.2, nx0, nz0);
    this.wide = f.wide; const th = this.thk(tier) / 2; this.wide = 1;
    const H = HEIGHT[tier], nx = -uz * inner, nz = ux * inner, n = Math.ceil(H / 0.34), off = th + 0.62, gTop = this.gy(x, z) + H;
    const at = (k: number) => STAIR_GAP + (k - 1) * STEP_RUN + STEP_RUN / 2, topOf = (k: number, g: number) => Math.max(g + 0.1, gTop - k * (H / n));
    const out: OBox[] = [];
    { // the landing, level with the wall walk
      const a = 0.4, e = STAIR_GAP, inA = th - 0.02, outA = off + 0.56, mid = (a + e) / 2, across = (inA + outA) / 2;
      const cx = x + ux * mid + nx * across, cz = z + uz * mid + nz * across, g = Math.min(this.gy(cx, cz), this.gy(x + ux * e + nx * outA, z + uz * e + nz * outA));
      out.push({ cx, cz, ux, uz, hl: (e - a) / 2, hw: (outA - inA) / 2, y0: g - 0.3, y1: gTop + 0.02 });
    }
    for (let k = 1; k < n; k++) {
      const s = at(k), cx = x + ux * s + nx * off, cz = z + uz * s + nz * off, g = this.gy(cx, cz);
      out.push({ cx, cz, ux, uz, hl: STEP_RUN / 2, hw: 0.6, y0: g - 0.3, y1: topOf(k, g) + 0.03 });
    }
    return out;
  }
  /** Which side of the wall at (x, z) (with normal n) faces in: +1 along n, -1 against it. The side inside what the walls enclose (a bastion's walls face
   *  out of the bastion, not away from the town hall); a wall that encloses nothing faces the town hall. */
  private inSide(x: number, z: number, nx: number, nz: number) {
    return insideSide(x, z, nx, nz, this.segs) || ((nx * (this.hall[0] - x) + nz * (this.hall[1] - z)) >= 0 ? 1 : -1);
  }
  /** How thick a wall of this tier is drawn: wider for a rampart (`wide`, set while one is being drawn). */
  private wide = 1;
  private thk(tier: number) { return THICK[tier] * this.wide; }
  /** A battery on a rampart: a heavy crossbow on its stand, or a cannon on its carriage, on the walk and pointing out over the parapet. */
  private battery(wood: Builder, metal: Builder, x: number, y: number, z: number, ox: number, oz: number, gun: boolean) {
    const k = 1.7;   // (drawn larger than life: it must read from the game's camera)
    const m = new THREE.Matrix4().compose(new THREE.Vector3(x, y, z), new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), Math.atan2(-oz, ox)), new THREE.Vector3(k, k, k));
    for (const part of batteryParts(gun)) this.addGeo(part.metal ? metal : wood, part.geo, m, part.col);
  }
  /** An iron fire basket on a post. */
  private brazier(b: Builder, x: number, y: number, z: number) {
    b.cur = [0.18, 0.17, 0.17]; this.obox(b, x, z, 1, 0, 0.05, 0.05, y, y + 0.7); this.obox(b, x, z, 1, 0, 0.22, 0.22, y + 0.7, y + 0.9);
    b.cur = [1.6, 0.8, 0.2]; this.obox(b, x, z, 1, 0, 0.16, 0.16, y + 0.9, y + 1.15); b.cur = [1, 1, 1];
  }

  /** Ivy on both faces of the stretch from `from` to `to` along a run that starts at (ax, az) and runs along (ux, uz); `depth(s, h)` is how far the face
   *  stands from the run's centre line `s` along it and `h` up it. */
  private ivyRun(b: Builder, ax: number, az: number, ux: number, uz: number, from: number, to: number, depth: (s: number, h: number) => number, tier: number, idx: number) {
    if (to - from < 0.3) return;
    const start = b.pos.length / 9;
    for (const side of [1, -1]) {
      const nx = -uz * side, nz = ux * side;
      growIvy(b, {
        width: to - from, height: HEIGHT[tier] - 0.15,
        at: (s, h) => { const d = depth(from + s, h), x = ax + ux * (from + s) + nx * d, z = az + uz * (from + s) + nz * d; return [x, this.gy(x, z) + h, z]; },
        out: () => [nx, nz],
      }, idx * 2.37 + side + from * 0.11);
    }
    while (b.uv.length / 2 < b.pos.length / 3) b.uv.push(0, 0);
    b.ranges.push({ start, end: b.pos.length / 9, idx });
  }

  /** Optional upgrades of a wall piece (banners, hoarding, braziers): drawn on the wall top at the post, clear of the stairs and the parapets' gaps. */
  private decorate(b: Builder[], n: Node, tier: number, dirs: [number, number][], tower = true, bat: [Node, number] | null = null, ports: number[][] = []) {
    const o = n.opts; if (!o) return;
    const H = HEIGHT[tier], g = this.gy(n.x, n.z), ux = dirs[0]?.[0] ?? 1, uz = dirs[0]?.[1] ?? 0, nx = -uz, nz = ux;
    const start = b[tier].pos.length / 9;
    const top = tower || tier === 0 ? g + H + (tier === 0 ? 0.35 : tier === 3 ? 1.5 : 0.9) : g + H;   // (on the post's top, or on the walk)
    if (o & 1) {   // stairs, built on the village side
      const inner = this.inSide(n.x + ux * 1.2, n.z + uz * 1.2, nx, nz), st = this.stairs(b, n.x, n.z, ux, uz, inner, tier, n.idx);
      this.pending.push({ idx: n.idx, foot: st.foot, topStep: st.top });
    }
    if (o & 2) this.pennant(b[0], n.x, top, n.z, 2.2, nx, nz, [0.85, 0.2, 0.2]);
    if (o & 4 && tier >= 2) {   // hoarding: a timber gallery hung over the outer face of each run leaving this post
      for (const [way, [dx, dz]] of dirs.entries()) {   // a gallery clamped to the outer face (planks from just below the wall top to a roof slab above it), with a corbel under each
        const outer = -this.inSide(n.x + dx * 2.8, n.z + dz * 2.8, -dz, dx), ox = -dz * outer, oz = dx * outer, face = this.thk(tier) / 2, par = PARAPET[tier];
        for (const k of [1.8, 3.8]) {
          const top = g + H + par + 0.3;
          for (const [from, to, open] of galleryLengths(k - 0.9, k + 0.9, ports[way] ?? [])) {   // (before a gun it is no higher than the muzzle, and has no roof)
            const mid = (from + to) / 2, long = (to - from) / 2, cx = n.x + dx * mid + ox * (face + 0.22), cz = n.z + dz * mid + oz * (face + 0.22);
            b[0].cur = [0.8, 0.62, 0.45]; this.obox(b[0], cx, cz, dx, dz, long, 0.3, g + H - 0.7, open ? g + H + 0.4 : top);
            b[0].cur = [0.55, 0.42, 0.3]; if (!open) this.obox(b[0], cx, cz, dx, dz, long + 0.1, 0.4, top, top + 0.12);
          }
          this.obox(b[0], n.x + dx * k + ox * (face + 0.12), n.z + dz * k + oz * (face + 0.12), dx, dz, 0.7, 0.12, g + H - 1.3, g + H - 0.7);
        }
      }
      b[0].cur = [1, 1, 1];
    }
    if (o & 8 && tier >= 1) this.brazier(b[0], n.x + nx * (this.thk(tier) / 2 - 0.55), g + H + 0.04, n.z + nz * (this.thk(tier) / 2 - 0.55));
    if (bat) {   // the battery stands on the walk, clear of the posts, and points out of what the walls enclose
      const [to, at] = bat, d = Math.hypot(to.x - n.x, to.z - n.z) || 1, bx = (to.x - n.x) / d, bz = (to.z - n.z) / d, px = -bz, pz = bx;
      const ax = n.x + bx * at, az = n.z + bz * at, outer = -this.inSide(ax, az, px, pz);
      const ms = b[4].pos.length / 9;
      this.battery(b[0], b[4], ax - px * outer * 0.3, this.gy(ax, az) + H + 0.04, az - pz * outer * 0.3, px * outer, pz * outer, (o & GUN) !== 0);
      b[4].ranges.push({ start: ms, end: b[4].pos.length / 9, idx: n.idx });
    }
    b[tier].ranges.push({ start, end: b[tier].pos.length / 9, idx: n.idx });
  }

  /** Optional upgrades of a gate (banners, braziers, spikes, a gate guard's hut). */
  private decorateGate(b: Builder, x: number, z: number, ux: number, uz: number, tier: number, gTop: number, pw: number, o: number) {
    const nx = -uz, nz = ux, cap = tier >= 1 ? 0.3 : 0;
    for (const s of [-1, 1]) {
      const px = x + ux * GATE_HALF * s, pz = z + uz * GATE_HALF * s;
      if (o & 1) this.pennant(b, px, gTop + cap, pz, 2.2, nx * s, nz * s, [0.85, 0.2, 0.2]);
      if (o & 2) this.brazier(b, px + nx * (pw + 0.35), gTop - 1.6 - 0.5, pz + nz * (pw + 0.35));
    }
    if (o & 4 && tier >= 1) for (let k = -3; k <= 3; k++) { const px = x + ux * k * 0.62, pz = z + uz * k * 0.62; b.cur = [0.2, 0.2, 0.22]; this.obox(b, px, pz, 1, 0, 0.04, 0.04, gTop, gTop + 0.55); }
    if (o & 8 && tier >= 1) {
      const inside = this.inSide(x, z, nx, nz), roofHalfLength = 1.35, roofHalfDepth = 1.15;
      // Put the hut behind a pillar, keeping the roof overhang clear of the passage.
      const along = inside * (GATE_HALF + Math.max(0, roofHalfLength - pw) + 0.1);
      const back = inside * (pw + roofHalfDepth + 0.1);
      const cx = x + ux * along + nx * back, cz = z + uz * along + nz * back, gy = this.gy(cx, cz);
      b.cur = [0.85, 0.75, 0.6];
      this.obox(b, cx, cz, ux, uz, 1.1, 0.9, gy - 0.3, gy + 1.9);
      b.cur = [0.5, 0.35, 0.28];
      this.obox(b, cx, cz, ux, uz, roofHalfLength, roofHalfDepth, gy + 1.9, gy + 2.1);
    }
    b.cur = [1, 1, 1];
  }

  /** A row of sharpened logs from (ax, az) to (bx, bz). */
  private fenceRun(b: Builder, ax: number, az: number, bx: number, bz: number, idx: number) {
    const L = Math.hypot(bx - ax, bz - az); if (L < 0.2) return;
    const ux = (bx - ax) / L, uz = (bz - az) / L, nx = -uz, nz = ux, start = b.pos.length / 9, n = Math.max(2, Math.round(L / 0.62));
    for (let i = 0; i <= n; i++) {
      const s = (i / n) * L, q = Math.sin(idx * 12.9898 + i * 78.233) * 43758.5453, j = q - Math.floor(q);
      this.log(b, ax + ux * s + nx * (j - 0.5) * 0.14, az + uz * s + nz * (j - 0.5) * 0.14, 1.9 + j * 0.7, 0.23);
    }
    b.ranges.push({ start, end: b.pos.length / 9, idx });
  }

  /** One round log with a pointed tip. */
  private log(b: Builder, x: number, z: number, h: number, r: number) {
    const g = this.gy(x, z), y0 = g - 0.5, y1 = g + h, y2 = y1 + 0.6, seg = 7;
    for (let k = 0; k < seg; k++) {
      const a0 = (k / seg) * Math.PI * 2, a1 = ((k + 1) / seg) * Math.PI * 2, x0 = x + Math.cos(a0) * r, z0 = z + Math.sin(a0) * r, x1 = x + Math.cos(a1) * r, z1 = z + Math.sin(a1) * r;
      this.quad(b, [x0, y0, z0], [x1, y0, z1], [x1, y1, z1], [x0, y1, z0], [k / seg, y0 / TILE], [(k + 1) / seg, y0 / TILE], [(k + 1) / seg, y1 / TILE], [k / seg, y1 / TILE]);
      this.tri(b, [[x0, y1, z0], [x1, y1, z1], [x, y2, z]], [[k / seg, y1 / TILE], [(k + 1) / seg, y1 / TILE], [(k + 0.5) / seg, y2 / TILE]]);
    }
  }

  /** Which wall piece (building index) did the ray hit? */
  pick(ray: THREE.Raycaster): number | null { return this.pickHit(ray)?.idx ?? null; }
  /** The wall piece the ray hits first, with how far away it is (so it can be compared with other things under the pointer). */
  pickHit(ray: THREE.Raycaster): { idx: number; d: number } | null {
    const hit = ray.intersectObjects(this.meshes, false)[0];
    if (!hit || hit.faceIndex == null) return null;
    const t = this.meshes.indexOf(hit.object as THREE.Mesh), f = hit.faceIndex;
    for (const r of this.ranges[t]) if (f >= r.start && f < r.end) return { idx: r.idx, d: hit.distance };
    return null;
  }
}
