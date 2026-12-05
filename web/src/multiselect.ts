// Multi-selection helpers: pure functions (no three.js, no wasm) so tests can run them directly.
import { linkWalls } from './render/wallgraph.ts';

export const WALL = 2, FENCE = 21, GATE = 22;
const STRIDE = 10;   // buildings_flat(): kind, tier, x, z, rot, ...

/** Every wall piece, fence post and gate joined to the one at `start` (by the same links the wall renderer draws), including `start`. Sorted. */
export function connectedWalls(flat: ArrayLike<number>, start: number): number[] {
  const idx: number[] = [], nodes: { x: number; z: number; kind: number }[] = [];
  for (let i = 0; i < flat.length; i += STRIDE) { const k = flat[i]; if (k === WALL || k === FENCE || k === GATE) { idx.push(i / STRIDE); nodes.push({ x: flat[i + 2], z: flat[i + 3], kind: k }); } }
  const s = idx.indexOf(start); if (s < 0) return [];
  const { adj } = linkWalls(nodes), seen = new Set<number>([s]), todo = [s];
  while (todo.length) { const n = todo.pop()!; for (const m of adj[n]) if (!seen.has(m)) { seen.add(m); todo.push(m); } }
  return [...seen].map(n => idx[n]).sort((a, b) => a - b);
}

export interface UpgradePlan {
  /** Buildings that will be upgraded, in order. */
  go: number[];
  /** Buildings already at their top tier. */
  full: number[];
  /** Buildings left out because the stock runs out before them. */
  poor: number[];
  /** Combined cost of `go`: [resource, amount] pairs. */
  total: [number, number][];
}

/** Work out which of `ids` can be upgraded with `stocks`, paying one after another (lowest index first), and what that costs altogether. */
export function planUpgrade(ids: number[], flat: ArrayLike<number>, maxTier: (kind: number) => number, costFlat: (kind: number, newTier: number) => ArrayLike<number>, stocks: ArrayLike<number>): UpgradePlan {
  const left = Array.from(stocks), sum = new Map<number, number>(), plan: UpgradePlan = { go: [], full: [], poor: [], total: [] };
  for (const i of [...new Set(ids)].sort((a, b) => a - b)) {
    const kind = flat[i * STRIDE], tier = flat[i * STRIDE + 1];
    if (tier >= maxTier(kind)) { plan.full.push(i); continue; }
    const c = costFlat(kind, tier + 1); let ok = true;
    for (let k = 0; k < c.length; k += 2) if ((left[c[k]] ?? 0) < c[k + 1]) ok = false;
    if (!ok) { plan.poor.push(i); continue; }
    for (let k = 0; k < c.length; k += 2) { left[c[k]] -= c[k + 1]; sum.set(c[k], (sum.get(c[k]) ?? 0) + c[k + 1]); }
    plan.go.push(i);
  }
  plan.total = [...sum.entries()].sort((a, b) => a[0] - b[0]);
  return plan;
}

export interface RaisePlan {
  /** Upgrade steps in the order they are made: one building index per step (a piece two tiers short appears twice). */
  steps: number[];
  /** How many different buildings get at least one step. */
  pieces: number;
  /** Pieces already at `target` or above. */
  done: number[];
  /** Pieces that stop short of `target` because the stock runs out. */
  short: number[];
  /** Combined cost of `steps`: [resource, amount] pairs. */
  total: [number, number][];
}

/** Raise every wall and gate piece of `ids` (fences are left alone) to tier `target` (or its top tier, if lower), paying round by round: every piece goes up one tier
 *  (lowest index first) before any goes up a second, so a short stock leaves the whole ring evenly built instead of one stretch finished and the rest bare. */
export function planRaise(ids: number[], flat: ArrayLike<number>, target: number, maxTier: (kind: number) => number, costFlat: (kind: number, newTier: number) => ArrayLike<number>, stocks: ArrayLike<number>): RaisePlan {
  const left = Array.from(stocks), sum = new Map<number, number>(), tier = new Map<number, number>(), stuck = new Set<number>();
  const plan: RaisePlan = { steps: [], pieces: 0, done: [], short: [], total: [] };
  const goal = (i: number) => Math.min(target, maxTier(flat[i * STRIDE]));
  for (const i of [...new Set(ids)].sort((a, b) => a - b)) {
    const k = flat[i * STRIDE]; if (k !== WALL && k !== GATE) continue;
    if (flat[i * STRIDE + 1] >= goal(i)) plan.done.push(i); else tier.set(i, flat[i * STRIDE + 1]);
  }
  for (let moved = true; moved;) {   // (round after round until no piece can go up another tier: as many rounds as the highest goal needs, whatever the tiers)
    moved = false;
    for (const [i, t] of tier) {
      if (stuck.has(i) || t >= goal(i)) continue;
      const c = costFlat(flat[i * STRIDE], t + 1); let ok = true;
      for (let k = 0; k < c.length; k += 2) if ((left[c[k]] ?? 0) < c[k + 1]) ok = false;
      if (!ok) { stuck.add(i); continue; }
      for (let k = 0; k < c.length; k += 2) { left[c[k]] -= c[k + 1]; sum.set(c[k], (sum.get(c[k]) ?? 0) + c[k + 1]); }
      tier.set(i, t + 1); plan.steps.push(i); moved = true;
    }
  }
  plan.pieces = new Set(plan.steps).size;
  for (const [i, t] of tier) if (t < goal(i)) plan.short.push(i);
  plan.total = [...sum.entries()].sort((a, b) => a[0] - b[0]);
  return plan;
}
