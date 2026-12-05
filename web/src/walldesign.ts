// The wall tools of the side pane and the wall designer: crossbowmen on a wall piece, raising a whole wall to stone, and the brush strokes painted onto the wall.
// Everything here is ordinary commands (option, garrison, upgrade), the same ones the side pane sends, so peers and replays see nothing new. The world and the
// game's effects come in through `WallHost`, so tests can drive a stroke with a fake world and no DOM (the bar itself is only built by `open`).
import { WallBrushBar, BRUSHES, brushStep, type Brush, type Step } from './wallbrush.ts';
import { connectedWalls, planRaise, type RaisePlan } from './multiselect.ts';

export const WALL_KIND = 2, GATE_KIND = 22, CROSSBOW_UNIT = 7;
/** Stone is tier 2: the wall the raiders' infantry cannot hack down, and the one that carries crossbowmen, ramparts and hoardings. */
export const STONE_TIER = 2;
const S = 10;   // buildings_flat(): kind, tier, x, z, rot, ...

/** What of the world the wall tools use (the wasm `World` has all of it). */
export interface WallWorld {
  buildings_flat(): ArrayLike<number>;
  options_flat(): ArrayLike<number>;
  garrison_flat(): ArrayLike<number>;
  garrison_cap(idx: number): number;
  garrison_set(idx: number, n: number): number;
  set_option(idx: number, bit: number, on: boolean): number;
  upgrade(idx: number): number;
  upgrade_batch(ids: Uint32Array): ArrayLike<number>;
  stocks(): ArrayLike<number>;
  battle_active(): boolean;
}
export type WallCommand = { op: 'option'; idx: number; kind: number; x: number } | { op: 'garrison'; idx: number; kind: number } | { op: 'upgrade'; idx: number };
/** What the wall tools need from the game around them. */
export interface WallHost {
  world(): WallWorld;
  commit(c: WallCommand): void;
  /** The village changed: rebuild what depends on its buildings (walls, roads, overlays). Called at most once a frame while a stroke is being painted. */
  changed(): void;
  /** A stroke or a raise is over: refresh the HUD and the side pane. */
  settled(): void;
  fx(kind: number, x: number, z: number, upgrade: boolean): void;
  sound(s: 'upgrade' | 'error' | 'click'): void;
  toast(text: string, tone: 'good' | 'bad' | 'info'): void;
  hint(text: string | null): void;
  maxTier(kind: number): number;
  upgradeCost(kind: number, newTier: number): ArrayLike<number>;
  /** Why an option cannot be added yet (`World.option_blocker`'s codes), in a few words. */
  optionBlock(code: number, name: string): string;
  /** Building errors by code (data.ts PLACE_ERRORS). */
  placeError(code: number): string | undefined;
  /** Run `f` on the next frame (requestAnimationFrame in the game). */
  nextFrame(f: () => void): void;
}

/** Why a garrison could not be changed, for a tower (archers) or a wall piece (crossbowmen), in a few words (the side pane makes a sentence of it: `sentence`). */
export function garrisonReason(code: number, wall: boolean, placeError: (code: number) => string | undefined = () => undefined): string {
  return code === -2 ? 'there are no more archers in the barracks: train some first' : code === -3 ? (wall ? 'this piece of wall has no room for more crossbowmen' : 'the tower is full')
    : code === -6 ? 'not enough iron and tools to arm them with crossbows' : code === -1 && wall ? 'only a stone wall carries crossbowmen: upgrade this piece first'
    : code === -4 ? 'not during a battle' : lower(placeError(-100 + code) ?? 'cannot do that now');
}
/** Why a wall option could not be switched, in a few words. */
export function optionReason(code: number, name: string, optionBlock: (code: number, name: string) => string): string {
  return [-11, -12, -33, -34].includes(code) ? optionBlock(code, name) : code === -6 ? 'not enough resources' : code === -10 ? 'this piece needs a better tier first' : 'cannot do that here';
}
/** Why an upgrade was refused, in a few words. */
export function upgradeReason(code: number): string { return code === -6 ? 'not enough resources' : code === -104 ? 'not during a battle' : 'cannot be upgraded now'; }
const lower = (s: string) => s.replace(/\.$/, '').replace(/^./, c => c.toLowerCase());
/** A reason as a sentence for a toast. */
export const sentence = (s: string) => s.replace(/^./, c => c.toUpperCase()) + '.';

/** What arming `n` archers with crossbows costs, from the unit's cost ([resource, amount] pairs). */
export function crossbowCost(one: [number, number][], n: number): [number, number][] { return one.map(([r, k]) => [r, k * n] as [number, number]); }

/** One thing a stroke did to one piece, with what takes it back (none for an upgrade: a wall is never lowered). The piece's kind and place are kept, so an undo
 *  after the buildings changed (one demolished, the indices shifted) leaves a piece that is no longer the one painted alone. */
interface Done { idx: number; kind: number; x: number; z: number; back: WallCommand | null }
interface Stroke { x: number; z: number; seen: Set<number>; undo: boolean; made: Done[]; why: string }

export class WallDesigner {
  private bar: WallBrushBar | null = null;
  private stroke: Stroke | null = null;
  private history: Done[][] = [];
  private queued = false;
  private host: WallHost;
  private icon: (name: string, size: number) => string;
  private keyName: () => string;
  constructor(host: WallHost, icon: (name: string, size: number) => string = () => '', keyName: () => string = () => 'Esc') { this.host = host; this.icon = icon; this.keyName = keyName; }

  /** The brush in hand, or null when the designer is closed. */
  get brush(): Brush | null { return this.bar?.open ? this.bar.current : null; }
  get painting(): boolean { return this.stroke !== null; }
  get canUndo(): boolean { return this.history.some(s => s.some(d => d.back)); }

  open() {
    this.bar ??= new WallBrushBar(n => this.icon(n, 20), b => this.host.hint(b ? `${b.name}: ${b.tip} · click or drag along the wall · Shift takes it away · ${this.keyName()} closes` : null), () => this.undo());
    this.bar.show(); this.bar.setUndo(this.canUndo);
  }
  close(): boolean { if (!this.bar?.open) return false; this.end(); this.bar.close(); return true; }
  /** Pick a brush without the bar (tests). */
  use(b: Brush) { this.open(); this.bar!.set(b); }
  /** Pick the bar's `i`-th brush (the digit keys while the designer is open). */
  pick(i: number) { const b = BRUSHES[i]; if (b && this.bar?.open) this.bar.set(b); }

  /** What the brush would do to piece `idx` (for the tip under the pointer). */
  preview(idx: number, undo: boolean): Step | null {
    const b = this.brush; if (!b) return null;
    const w = this.host.world();
    return this.stepFor(b, w, idx, undo);
  }

  /** A stroke starts at (x, z) (null: not over the ground), on piece `at` if the pointer is over one. */
  begin(x: number | null, z: number | null, at: number | null, undo: boolean) {
    if (!this.brush) return;
    this.end();
    this.stroke = { x: x ?? 0, z: z ?? 0, seen: new Set(), undo, made: [], why: x === null ? 'click on a wall piece' : '' };
    if (at !== null) this.dab(at);
  }
  /** The pointer moved on to (x, z) while painting: every piece passed over since the last move, in the order it reached them. */
  drag(x: number, z: number, along: (x0: number, z0: number, x1: number, z1: number) => number[]) {
    const st = this.stroke; if (!st) return;
    for (const i of along(st.x, st.z, x, z)) this.dab(i);
    st.x = x; st.z = z;
  }
  /** The stroke is over: refresh once, say what it did (or why it did nothing), and keep it for undo. */
  end() {
    const st = this.stroke; this.stroke = null; if (!st) return;
    if (st.made.length) {
      this.history.push(st.made); if (this.history.length > 20) this.history.shift();
      this.host.changed(); this.host.sound('upgrade'); this.host.settled();
    } else if (st.why) { this.host.sound('error'); this.host.toast(`${this.brush?.name ?? 'Brush'}: ${st.why}.`, 'bad'); }
    this.bar?.setUndo(this.canUndo);
  }

  /** Take the last stroke back (the options it added come off, the crossbowmen it posted go back to the barracks with their crossbows, and those it took down
   *  go back up). Raising to stone cannot be undone: a wall is never lowered. */
  undo() {
    this.end();
    const strokes = this.history; let last: Done[] | undefined;
    while ((last = strokes.pop()) && !last.some(d => d.back)) { /* a stroke of upgrades alone: nothing to take back, look further */ }
    if (!last) { this.host.sound('error'); this.host.toast('Nothing to undo (raising to stone cannot be undone).', 'info'); this.bar?.setUndo(false); return; }
    const w = this.host.world(); let n = 0, why = '';
    for (const d of [...last].reverse()) {
      if (!d.back) continue;
      const f = w.buildings_flat(), o = d.idx * S;
      if (o >= f.length || f[o] !== d.kind || Math.abs(f[o + 2] - d.x) > 0.01 || Math.abs(f[o + 3] - d.z) > 0.01) { why = 'a piece is gone'; continue; }
      const c = d.back, code = c.op === 'option' ? w.set_option(c.idx, c.kind, c.x === 1) : c.op === 'garrison' ? w.garrison_set(c.idx, c.kind) : -1;
      if (code === 0) { this.host.commit(c); n++; } else why = c.op === 'garrison' ? garrisonReason(code, true, this.host.placeError) : optionReason(code, 'it', this.host.optionBlock);
    }
    if (n) { this.host.changed(); this.host.sound('click'); this.host.settled(); this.host.toast(`Undone on ${n} piece${n === 1 ? '' : 's'}${why ? ` (not all: ${why})` : ''}.`, 'info'); }
    else { this.host.sound('error'); this.host.toast(`Could not undo: ${why || 'nothing left to take back'}.`, 'bad'); }
    this.bar?.setUndo(this.canUndo);
  }

  /** What the brush does to piece `idx`, with the stone brush's check that the whole raise can be paid (else a piece would be left half raised, timber). */
  private stepFor(b: Brush, w: WallWorld, idx: number, undo: boolean): Step {
    const f = w.buildings_flat();
    const step = brushStep(b, f, idx, w.options_flat()[idx] ?? 0, w.garrison_flat()[idx] ?? 0, w.garrison_cap(idx), undo);
    if (step.act === 'upgrade') {
      const plan = this.raisePlan([idx]);
      if (plan.short.length || plan.steps.length < step.times) return { act: 'skip', why: 'not enough resources to raise it to stone' };
    }
    return step;
  }

  /** Paint the brush onto piece `idx` (once a stroke). */
  private dab(idx: number) {
    const b = this.brush, st = this.stroke; if (!b || !st || st.seen.has(idx)) return; st.seen.add(idx);
    const w = this.host.world(), f = w.buildings_flat(), o = idx * S;
    if (f[o] !== WALL_KIND && f[o] !== GATE_KIND) return;
    const step = this.stepFor(b, w, idx, st.undo);
    if (step.act === 'skip') { st.why = step.why; return; }
    const piece = { idx, kind: f[o], x: f[o + 2], z: f[o + 3] };
    let back: WallCommand | null = null, ok = false;
    if (step.act === 'option') {
      const code = w.set_option(idx, step.bit, step.on);
      if (code === 0) { ok = true; this.host.commit({ op: 'option', idx, kind: step.bit, x: step.on ? 1 : 0 }); back = { op: 'option', idx, kind: step.bit, x: step.on ? 0 : 1 }; }
      else st.why = optionReason(code, b.name, this.host.optionBlock);
    } else if (step.act === 'garrison') {
      const was = w.garrison_flat()[idx] ?? 0, code = w.garrison_set(idx, step.n);
      if (code === 0) { ok = true; this.host.commit({ op: 'garrison', idx, kind: step.n }); back = { op: 'garrison', idx, kind: was }; }
      else st.why = garrisonReason(code, true, this.host.placeError);
    } else {
      for (let k = 0; k < step.times; k++) { const code = w.upgrade(idx); if (code !== 0) { st.why = upgradeReason(code); break; } ok = true; this.host.commit({ op: 'upgrade', idx }); }
    }
    if (!ok) return;
    st.made.push({ ...piece, back });
    const g = w.buildings_flat(); this.host.fx(g[o], g[o + 2], g[o + 3], step.act === 'upgrade');
    this.soon();
  }
  /** Rebuild what depends on the buildings once a frame while painting, not once a piece: a drag across twenty pieces is one rebuild a frame, and one at its end. */
  private soon() {
    if (this.queued) return; this.queued = true;
    this.host.nextFrame(() => { this.queued = false; if (this.stroke) this.host.changed(); });
  }

  /** Raising pieces `ids` to stone: the upgrades in order, round by round (see `planRaise`). */
  raisePlan(ids: number[]): RaisePlan {
    const w = this.host.world();
    return planRaise(ids, w.buildings_flat(), STONE_TIER, k => this.host.maxTier(k), (k, t) => this.host.upgradeCost(k, t), Array.from(w.stocks()));
  }
  /** The timber pieces of the wall piece `idx` belongs to (every piece connected to it). */
  wallOf(idx: number): number[] { return connectedWalls(this.host.world().buildings_flat(), idx); }
  /** Raise pieces `ids` to stone: ordinary upgrade commands (one per step, the same a click records), in the planned order, so peers and replays agree.
   *  The selection is left as it is. */
  raise(ids: number[]) {
    const w = this.host.world(), plan = this.raisePlan(ids);
    const codes = w.upgrade_batch(Uint32Array.from(plan.steps)); let done = 0; const fx = new Set<number>();
    for (const [n, i] of plan.steps.entries()) if ((codes[n] ?? -1) === 0) { done++; this.host.commit({ op: 'upgrade', idx: i }); fx.add(i); }
    const f = w.buildings_flat(); for (const i of [...fx].slice(0, 8)) this.host.fx(f[i * S], f[i * S + 2], f[i * S + 3], true);
    if (done) { this.host.sound('upgrade'); this.host.toast(done === plan.steps.length ? `${fx.size} wall piece${fx.size === 1 ? '' : 's'} raised to stone.` : `${done} of ${plan.steps.length} upgrades made (the others were refused).`, done === plan.steps.length ? 'good' : 'info'); }
    else { this.host.sound('error'); this.host.toast(w.battle_active() ? 'Not during a battle.' : 'Nothing could be raised.', 'bad'); }
    this.host.changed(); this.host.settled();
  }
}
