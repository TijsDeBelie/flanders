// Where the crossbowmen posted on a wall piece stand: pure maths over buildings_flat (no three.js), so tests can run it directly.

const S = 10;   // buildings_flat(): kind, tier, x, z, rot, ...
const WALL = 2, GATE = 22;

/** Height of a wall's walk above the ground by tier (palisade, timber, stone, battlement): the top of the wall the renderer draws. The core's
 *  `wall_walk_height` (battle.rs) is the same for the tiers with a walk; tests/wallbrush.test.mjs keeps them equal. */
export const WALL_TOP = [2.4, 3.0, 3.8, 4.4];

/** How far apart the crossbowmen on one piece stand along it: the core's `WALL_POST_GAP` (battle.rs), so they stand in battle where they stood in peace. */
export const WALL_POST_GAP = 0.7;

/** The unit direction a wall piece runs in at building offset `i`: towards its nearest neighbouring wall or gate piece (within 7), else its own rotation. */
export function wallAlong(flat: ArrayLike<number>, walls: number[], i: number): [number, number] {
  const x = flat[i + 2], z = flat[i + 3];
  let best = 7 * 7, dx = 0, dz = 0;
  for (const j of walls) {
    if (j === i) continue;
    const ex = flat[j + 2] - x, ez = flat[j + 3] - z, d = ex * ex + ez * ez;
    if (d > 0.01 && d < best) { best = d; dx = ex; dz = ez; }
  }
  for (let j = 0; j < flat.length; j += S) {
    if (flat[j] !== GATE) continue;
    const ex = flat[j + 2] - x, ez = flat[j + 3] - z, d = ex * ex + ez * ez;
    if (d > 0.01 && d < best) { best = d; dx = ex; dz = ez; }
  }
  if (dx || dz) { const l = Math.hypot(dx, dz); return [dx / l, dz / l]; }
  const a = flat[i + 4] * Math.PI / 4; return [Math.cos(a), -Math.sin(a)];
}

/** What changes where wall crossbowmen stand: every garrisoned wall piece's place and tier. */
export function wallSig(flat: ArrayLike<number>, garrison: ArrayLike<number>): string {
  const out: string[] = [];
  for (let i = 0; i < flat.length; i += S) if (flat[i] === WALL && (garrison[i / S] ?? 0) > 0) out.push(`${i / S}:${flat[i + 1]}:${flat[i + 2]}:${flat[i + 3]}`);
  return out.join('|');
}
