// Orders a field army carries that the core does not keep: which village it marches on, the wild place it enters on arrival, the army it marches to join, and
// whether it is bound for the royal city. They lived only in the page, so a reload (or iOS reloading the page after "The graphics were reset") lost them: an army
// sent against a village arrived, found no target, halted at the border and said the village was "no longer in this world" (audit 2026-12-09 B1, B2).
// Now the march targets are read back from the history itself, and the rest is kept beside the save. No imports: tests load it under plain node.

/** Kept beside the save. (The village an army marches on is not: it is read back from the history, see `attackTargetsFromLog`.) */
export interface ArmyOrders {
  /** [army id, x, z of the wild place it goes into] */
  visit: [number, number, number][];
  /** [army id, the army it marches to join, tries so far] */
  join: [number, number, number][];
  /** armies marching on the royal city */
  crown: number[];
}

export const NO_ORDERS = (): ArmyOrders => ({ visit: [], join: [], crown: [] });

const id = (v: unknown): v is number => typeof v === 'number' && Number.isInteger(v) && v >= 0 && v < 1e9;
const num = (v: unknown): v is number => typeof v === 'number' && Number.isFinite(v) && Math.abs(v) < 1e7;
const key = (v: unknown): v is string => typeof v === 'string' && v.length > 0 && v.length < 200;
const rows = (v: unknown): unknown[][] => Array.isArray(v) ? v.filter((r): r is unknown[] => Array.isArray(r)).slice(0, 500) : [];

/** What was stored, made safe: anything malformed is dropped, never thrown on (a damaged save still loads). */
export function sanitizeOrders(o: unknown): ArmyOrders {
  const out = NO_ORDERS();
  if (!o || typeof o !== 'object') return out;
  const r = o as Record<string, unknown>;
  for (const [a, x, z] of rows(r.visit)) if (id(a) && num(x) && num(z)) out.visit.push([a, x, z]);
  for (const [a, b, t] of rows(r.join)) if (id(a) && id(b) && a !== b && id(t)) out.join.push([a, b, t]);
  if (Array.isArray(r.crown)) for (const a of r.crown.slice(0, 500)) if (id(a)) out.crown.push(a);
  return out;
}

/** The village each army was last sent against, read from your own history: a `march` with `to` sets it; a plain march, a halt, a recall, defending, or
 *  the attack or aid going in clears it. (The history is the record that survives everything else: a backup, another device, a lost side store.) */
export function attackTargetsFromLog(cmds: readonly { op?: string; idx?: number; to?: string }[]): Map<number, string> {
  const m = new Map<number, string>();
  for (const c of cmds) {
    if (!c || !id(c.idx)) continue;
    if (c.op === 'march') { if (key(c.to)) m.set(c.idx, c.to); else m.delete(c.idx); }
    else if (c.op === 'halt' || c.op === 'recall' || c.op === 'defend' || c.op === 'sendatk' || c.op === 'sendaid') m.delete(c.idx);
  }
  return m;
}

/** Only the orders of armies that still exist; an army's own join target must exist too. */
export function keepLiving(o: ArmyOrders, alive: ReadonlySet<number>): ArmyOrders {
  return {
    visit: o.visit.filter(([a]) => alive.has(a)),
    join: o.join.filter(([a, b]) => alive.has(a) && alive.has(b)),
    crown: o.crown.filter(a => alive.has(a)),
  };
}
