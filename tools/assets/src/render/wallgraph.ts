// Which wall pieces join up: a pure function (no three.js) so the model village test can check that every wall is really connected.
export const REACH = 8.6;                 // wall pieces closer than this join up
export const FENCE_REACH = 5.6;           // spiked-log pieces join up at a shorter distance
export const GATE_HALF = 3.6;             // a gate's two pillars stand this far from its centre: a doorway about 4.5 wide between the pillars, room for soldiers marching two abreast
/** A tower joins a wall or gate piece at most this far away (wallnet.rs TOWER_REACH): one dropped onto a run, in the place of a piece, closes it up. */
export const TOWER_REACH = 7.2;
const FENCE = 21, TOWER = 3;
export interface LinkNode { x: number; z: number; kind: number }

export function linkWalls(nodes: LinkNode[]) {
    // Candidate links, shortest first. Walls and gates link with each other, fences with fences. A link is skipped when it would
    // close a triangle (both ends already share a neighbour) or run past a piece that sits on the way (that piece links up instead).
    // (a tower joins walls and gates close by, never another tower: wallnet.rs `pair_reach`)
    const group = (n: LinkNode) => (n.kind === FENCE ? 1 : 0);
    const reach = (a: LinkNode, b: LinkNode) => group(a) !== group(b) || (a.kind === TOWER && b.kind === TOWER) ? -1 : a.kind === TOWER || b.kind === TOWER ? TOWER_REACH : a.kind === FENCE ? FENCE_REACH : REACH;
    const cand = new Map<string, { i: number; j: number; d: number }>(), degree = new Array(nodes.length).fill(0), adj: Set<number>[] = nodes.map(() => new Set<number>());
    nodes.forEach((a, i) => {
      const near = nodes.map((b, j) => ({ j, d: Math.hypot(a.x - b.x, a.z - b.z) })).filter(o => o.j !== i && o.d <= reach(a, nodes[o.j])).sort((p, q) => p.d - q.d).slice(0, 2);
      for (const o of near) { const lo = Math.min(i, o.j), hi = Math.max(i, o.j); cand.set(`${lo}-${hi}`, { i: lo, j: hi, d: o.d }); }
    });
    const edges: [number, number][] = [];
    for (const c of [...cand.values()].sort((p, q) => p.d - q.d)) {
      const A = nodes[c.i], B = nodes[c.j], dx = B.x - A.x, dz = B.z - A.z, l2 = dx * dx + dz * dz || 1;
      let ok = true;
      for (const n of adj[c.i]) if (adj[c.j].has(n)) { ok = false; break; }
      if (ok) nodes.forEach((P, k) => { if (!ok || k === c.i || k === c.j || group(P) !== group(A)) return; const t = ((P.x - A.x) * dx + (P.z - A.z) * dz) / l2; if (t > 0.08 && t < 0.92 && Math.hypot(P.x - (A.x + dx * t), P.z - (A.z + dz * t)) < 1.3) ok = false; });
      if (!ok) continue;
      edges.push([c.i, c.j]); adj[c.i].add(c.j); adj[c.j].add(c.i); degree[c.i]++; degree[c.j]++;
    }

  return { edges, adj, degree };
}

/** Which wall posts stand up as towers, the way a real curtain wall has them: at every end and junction (and wherever `fixed` says, such as a step down to a lower wall),
 *  at the sharpest bend of a sharp corner (a corner rounded over several pieces gets one tower at most, not one at each), and along a run only every `every` pieces or
 *  so, spaced evenly, with plain wall walk between. Two towers never stand on neighbouring pieces unless both are ends, junctions or fixed. `skip[i]`
 *  (gates, fences) are never towers here and break a run. */
export function towerPosts(nodes: LinkNode[], adj: Set<number>[], fixed: boolean[], skip: boolean[], every = 4): boolean[] {
  const n = nodes.length, tower = new Array<boolean>(n).fill(false), free = new Array<boolean>(n).fill(false), bend = new Array<number>(n).fill(0);
  for (let i = 0; i < n; i++) {
    if (skip[i]) continue;
    const nb = [...adj[i]];
    if (fixed[i] || nb.length !== 2) { tower[i] = true; continue; }   // (a gate ends a run as a tower does: the piece beside it stays plain)
    const a = nodes[nb[0]], b = nodes[nb[1]], p = nodes[i];
    const ax = a.x - p.x, az = a.z - p.z, bx = b.x - p.x, bz = b.z - p.z;
    bend[i] = Math.PI - Math.acos(Math.max(-1, Math.min(1, (ax * bx + az * bz) / ((Math.hypot(ax, az) * Math.hypot(bx, bz)) || 1))));
    free[i] = true;
  }
  // walk each run of free pieces between two towers (or round a closed ring of them)
  const seen = new Array<boolean>(n).fill(false);
  const runFrom = (start: number, prev: number): number[] => {
    const run: number[] = []; let c = start, p = prev;
    while (free[c] && !seen[c]) { seen[c] = true; run.push(c); const nx = [...adj[c]].find(j => j !== p)!; p = c; c = nx; }
    return run;
  };
  const CORNER = 1.0;   // (a bend of about 57 degrees or more: a curve of gentler bends, like a round bastion, is one sweep of wall)
  const place = (run: number[], closed: boolean) => {
    const len = run.length, chosen: number[] = closed ? [] : [-1, len];   // (an open run's ends are towers already)
    const dist = (a: number, b: number) => { const d = Math.abs(a - b); return closed ? Math.min(d, len - d) : d; };
    // corners first, the sharpest first, each clear of the other towers: a square corner by two pieces, a gentler one by three
    const order = run.map((_, k) => k).filter(k => bend[run[k]] > CORNER).sort((a, b) => bend[run[b]] - bend[run[a]]);
    for (const k of order) { const room = bend[run[k]] > 1.2 ? 2 : 3; if (chosen.every(c => dist(c, k) >= room)) chosen.push(k); }
    if (closed && !chosen.length) chosen.push(0);
    // then fill the long stretches between them evenly
    const sorted = [...chosen].sort((a, b) => a - b), gaps: [number, number][] = [];
    for (let q = 0; q + 1 < sorted.length; q++) gaps.push([sorted[q], sorted[q + 1]]);
    if (closed) gaps.push([sorted[sorted.length - 1], sorted[0] + len]);
    for (const [a, b] of gaps) {
      const segs = b - a, m = Math.ceil(segs / (every + 1)) - 1;   // (no stretch longer than `every` + 1 pieces)
      for (let q = 1; q <= m; q++) chosen.push((a + Math.round(segs * q / (m + 1))) % len);
    }
    for (const k of chosen) if (k >= 0 && k < len) tower[run[k]] = true;
  };
  for (let i = 0; i < n; i++) if (tower[i] || skip[i]) for (const j of adj[i]) if (free[j] && !seen[j]) place(runFrom(j, i), false);
  for (let i = 0; i < n; i++) if (free[i] && !seen[i]) place(runFrom(i, [...adj[i]][0]), true);
  return tower;
}

/** Which side of a wall is the inside of what it encloses: from (px, pz), on the wall's line, rays fan out to each side of it (along +n and -n) and count
 *  the runs of wall (`segs`: [ax, az, bx, bz]) they cross. The inner side is the one with more walls between it and the open country, so it also holds for a
 *  ring within a ring; one ray may slip through a gap. +1: inside is along +n; -1: along -n; 0: the wall does not enclose anything here (a line, or a gap). */
export function insideSide(px: number, pz: number, nx: number, nz: number, segs: readonly (readonly number[])[]): number {
  const cross = (ox: number, oz: number, dx: number, dz: number) => {
    let c = 0;
    for (const [ax, az, bx, bz] of segs) {
      const ex = bx - ax, ez = bz - az, den = dx * ez - dz * ex;
      if (Math.abs(den) < 1e-9) continue;
      const t = ((ax - ox) * ez - (az - oz) * ex) / den, u = ((ax - ox) * dz - (az - oz) * dx) / den;
      if (t > 0 && u >= 0 && u < 1) c++;
    }
    return c;
  };
  const depth = (sg: number) => {
    const walls: number[] = [];
    for (let k = -4; k <= 4; k++) {
      const c = Math.cos(k * 0.29 + 0.03), s = Math.sin(k * 0.29 + 0.03);
      walls.push(cross(px + nx * sg * 0.3, pz + nz * sg * 0.3, (nx * c - nz * s) * sg, (nx * s + nz * c) * sg));
    }
    return walls.sort((a, b) => a - b)[1];
  };
  return Math.sign(depth(1) - depth(-1));
}

/** The stretch of a wall's timber gallery from `from` to `to` in lengths before a gun (true) and beside it; `ports` is how far along the guns stand. */
export function galleryLengths(from: number, to: number, ports: readonly number[]): [number, number, boolean][] {
  const out: [number, number, boolean][] = [];
  let at = from;
  for (const port of [...ports].sort((a, b) => a - b)) {
    const first = Math.max(port - 0.75, at), last = Math.min(port + 0.75, to);
    if (last > first) { out.push([at, first, false], [first, last, true]); at = last; }
  }
  out.push([at, to, false]);
  return out.filter(([a, b]) => b - a > 0.12);   // (a sliver beside a gun goes with it)
}

/** Half the width of the square wall base a tower in a wall stands on, by the tower's tier: as wide as the tower's own footing, so the wall reads as one piece through it. */
export const towerBaseHalf = (tier: number) => [1.6, 1.95, 2.05, 2.45][Math.max(0, Math.min(3, tier))];
/** How high that base rises, by the tower's tier: to just under the floor of the tower's own platform or walkway (render/buildings.ts `tower`: the timber platform at 4.9,
 *  the timber ring at 4.2, the corbels at 6.8 and 8.6), so a tower in a wall keeps its height and its top sits on the base, rising above the wall like a wall tower. */
export const TOWER_FLOOR = [4.95, 4.25, 6.85, 8.65];

/** The towers that stand in a wall (joined to a wall or gate piece by `linkWalls`, the core's rule in wallnet.rs), by building index: the tier of the wall base they stand on
 *  (the highest of the pieces they join) and the way the first run comes in. A tower in a wall is its top alone on a base of that wall's masonry (TOWER_FLOOR high);
 *  a tower standing alone is not in the map. `flat` is buildings_flat (kind, tier, x, z, ...). */
export function wallTowers(flat: ArrayLike<number>): Map<number, { tier: number; ux: number; uz: number }> {
  const out = new Map<number, { tier: number; ux: number; uz: number }>();
  let any = false; for (let i = 0; i < flat.length; i += 10) if (flat[i] === TOWER) { any = true; break; }
  if (!any) return out;
  const nodes: (LinkNode & { tier: number; idx: number })[] = [];
  for (let i = 0; i < flat.length; i += 10) { const k = flat[i]; if (k === 2 || k === FENCE || k === 22 || k === TOWER) nodes.push({ x: flat[i + 2], z: flat[i + 3], kind: k, tier: flat[i + 1], idx: i / 10 }); }
  const { adj } = linkWalls(nodes);
  nodes.forEach((n, i) => {
    if (n.kind !== TOWER || !adj[i].size) return;
    const nb = [...adj[i]].map(j => nodes[j]), d = Math.hypot(nb[0].x - n.x, nb[0].z - n.z) || 1;
    out.set(n.idx, { tier: Math.min(3, Math.max(...nb.map(m => m.tier))), ux: (nb[0].x - n.x) / d, uz: (nb[0].z - n.z) / d });
  });
  return out;
}
