// The wall designer: a brush the player paints onto wall pieces, one click (or one drag across the wall) at a time, instead of opening every piece and ticking
// its options. Each stroke is made of ordinary commands (option, garrison, upgrade), the same ones the side pane sends, so peers and replays see nothing new.
// The decisions are pure (no DOM, no wasm) so tests can run them; the bar at the top of the screen is built by `WallBrushBar`.

export const WALL = 2, GATE = 22;
const S = 10;   // buildings_flat(): kind, tier, x, z, rot, ...

/** What a brush does to a piece: switch a wall option on (or off), post a crossbowman (or take one down), or raise the piece a tier (to stone). */
export type BrushDo = { kind: 'option'; bit: number } | { kind: 'garrison' } | { kind: 'stone' };
export interface Brush { id: string; name: string; tip: string; do: BrushDo; icon: string }

/** The brushes, in the order of the bar. Option bits are the wall's (catalog.rs: stairs 0, banners 1, hoarding 2, braziers 3, rampart 4, crossbow 5, gun 6, ivy 7). */
export const BRUSHES: Brush[] = [
  { id: 'stone', name: 'Stone', tip: 'Raise the piece to a stone wall (two upgrades from a palisade).', do: { kind: 'stone' }, icon: 'wall' },
  { id: 'stairs', name: 'Stairs', tip: 'A stair up to the wall walk on the village side, here.', do: { kind: 'option', bit: 0 }, icon: 'stairs' },
  { id: 'rampart', name: 'Rampart', tip: 'Widen this piece into a broad rampart: siege engines and rams do 40% less, and it has room for two more crossbowmen or a battery.', do: { kind: 'option', bit: 4 }, icon: 'rampart' },
  { id: 'crossbow', name: 'Crossbowman', tip: 'Post an archer from the barracks on this piece with a crossbow (1 iron, 1 tools).', do: { kind: 'garrison' }, icon: 'crossbowman' },
  { id: 'hoarding', name: 'Hoarding', tip: 'A timber gallery over the outer face: boiling oil on anyone on a ladder against it.', do: { kind: 'option', bit: 2 }, icon: 'hoarding' },
  { id: 'banners', name: 'Banners', tip: 'Pennants on the parapet: defenders fight a little harder.', do: { kind: 'option', bit: 1 }, icon: 'banner' },
  { id: 'braziers', name: 'Braziers', tip: 'Fire baskets for the night watch.', do: { kind: 'option', bit: 3 }, icon: 'fire' },
];

/** What one dab of the brush on building `idx` should do, or why it does nothing there. `undo` (Shift held) takes the thing away instead. */
export type Step = { act: 'option'; bit: number; on: boolean } | { act: 'garrison'; n: number } | { act: 'upgrade'; times: number } | { act: 'skip'; why: string };

export function brushStep(b: Brush, flat: ArrayLike<number>, idx: number, opts: number, garrison: number, cap: number, undo: boolean): Step {
  const kind = flat[idx * S], tier = flat[idx * S + 1];
  if (kind !== WALL && !(kind === GATE && b.do.kind === 'stone')) return { act: 'skip', why: 'not a wall piece' };
  switch (b.do.kind) {
    case 'stone':
      if (undo) return { act: 'skip', why: 'a wall is never lowered' };
      return tier >= 2 ? { act: 'skip', why: 'already stone' } : { act: 'upgrade', times: 2 - tier };
    case 'garrison':
      if (undo) return garrison > 0 ? { act: 'garrison', n: garrison - 1 } : { act: 'skip', why: 'nobody posted here' };
      if (tier < 2) return { act: 'skip', why: 'crossbowmen need a stone wall' };
      return garrison < cap ? { act: 'garrison', n: garrison + 1 } : { act: 'skip', why: 'no room for more crossbowmen' };
    case 'option': {
      const has = (opts & (1 << b.do.bit)) !== 0;
      if (undo) return has ? { act: 'option', bit: b.do.bit, on: false } : { act: 'skip', why: `no ${b.name.toLowerCase()} here` };
      return has ? { act: 'skip', why: `already has ${b.name.toLowerCase()}` } : { act: 'option', bit: b.do.bit, on: true };
    }
  }
}

/** The wall pieces a drag from (x0, z0) to (x1, z1) passes over (within `reach` of the line), nearest the start first: a drag paints every piece it crosses. */
export function piecesAlong(flat: ArrayLike<number>, x0: number, z0: number, x1: number, z1: number, reach = 2.6): number[] {
  const dx = x1 - x0, dz = z1 - z0, l2 = dx * dx + dz * dz || 1, out: [number, number][] = [];
  for (let i = 0; i < flat.length; i += S) {
    const k = flat[i]; if (k !== WALL && k !== GATE) continue;
    const px = flat[i + 2], pz = flat[i + 3], t = Math.max(0, Math.min(1, ((px - x0) * dx + (pz - z0) * dz) / l2));
    if (Math.hypot(px - (x0 + dx * t), pz - (z0 + dz * t)) <= reach) out.push([t, i / S]);
  }
  return out.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(p => p[1]);
}

/** The bar of brushes shown while the wall designer is on. `pick` is called with the chosen brush (or null when it is closed), `undo` by its Undo button. */
export class WallBrushBar {
  el: HTMLDivElement;
  current: Brush | null = null;
  private pick: (b: Brush | null) => void;
  private undo: () => void;
  constructor(icon: (name: string) => string, pick: (b: Brush | null) => void, undo: () => void = () => {}) {
    this.pick = pick; this.undo = undo;
    this.el = document.createElement('div'); this.el.id = 'wall-brush'; this.el.className = 'wall-brush'; this.el.hidden = true;
    this.el.innerHTML = `<span class="wb-title">Wall designer</span>${BRUSHES.map((b, i) => `<button class="pbtn tile" data-brush="${b.id}" title="${b.tip} (key ${i + 1})">${icon(b.icon)}<span>${b.name}</span></button>`).join('')}<span class="wb-help">Click or drag along the wall · Shift removes · 1–${BRUSHES.length} pick · Esc closes</span><button class="pbtn" data-brush="undo" title="Take the last stroke back: Ctrl+Z. Crossbowmen hand their crossbows back; options taken off are not refunded, and raising to stone cannot be undone." disabled>↶ Undo</button><button class="pbtn" data-brush="close" title="Close the wall designer">✕</button>`;
    this.el.addEventListener('click', e => {
      const t = (e.target as HTMLElement).closest<HTMLElement>('[data-brush]'); if (!t) return;
      if (t.dataset.brush === 'close') { this.close(); return; }
      if (t.dataset.brush === 'undo') { this.undo(); return; }
      this.set(BRUSHES.find(b => b.id === t.dataset.brush) ?? null);
    });
    document.body.appendChild(this.el);
  }
  get open() { return !this.el.hidden; }
  show(b: Brush = this.current ?? BRUSHES[1]) { this.el.hidden = false; this.set(b); }
  set(b: Brush | null) {
    this.current = b;
    for (const btn of this.el.querySelectorAll<HTMLElement>('[data-brush]')) btn.classList.toggle('active', btn.dataset.brush === b?.id);
    this.pick(b);
  }
  close() { this.el.hidden = true; this.current = null; this.pick(null); }
  /** Whether the Undo button can be pressed. */
  setUndo(can: boolean) { const u = this.el.querySelector<HTMLButtonElement>('[data-brush="undo"]'); if (u) u.disabled = !can; }
}
