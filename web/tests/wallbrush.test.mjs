// The wall designer's brushes (src/wallbrush.ts) and where wall crossbowmen stand (src/render/wallposts.ts).
import test from 'node:test';
import assert from 'node:assert/strict';
import { BRUSHES, brushStep, piecesAlong } from '../src/wallbrush.ts';
import { wallAlong, wallSig, WALL_TOP } from '../src/render/wallposts.ts';

const b = (kind, tier, x, z, rot = 0) => [kind, tier, x, z, rot, 0, 0, 0, 0, 0];
const flat = (...bs) => Float32Array.from(bs.flat());
const brush = id => BRUSHES.find(x => x.id === id);

test('a brush turns an option on, Shift takes it off, and it says why when there is nothing to do', () => {
  const f = flat(b(2, 2, 0, 0), b(15, 0, 50, 50));
  assert.deepEqual(brushStep(brush('stairs'), f, 0, 0, 0, 2, false), { act: 'option', bit: 0, on: true });
  assert.deepEqual(brushStep(brush('stairs'), f, 0, 1, 0, 2, false).act, 'skip', 'already has stairs');
  assert.deepEqual(brushStep(brush('stairs'), f, 0, 1, 0, 2, true), { act: 'option', bit: 0, on: false });
  assert.deepEqual(brushStep(brush('rampart'), f, 0, 0, 0, 2, false), { act: 'option', bit: 4, on: true });
  assert.equal(brushStep(brush('stairs'), f, 1, 0, 0, 0, false).act, 'skip', 'the hall is no wall');
});

test('the crossbow brush posts one more up to the piece\'s room, only on stone', () => {
  const f = flat(b(2, 2, 0, 0), b(2, 1, 6, 0));
  assert.deepEqual(brushStep(brush('crossbow'), f, 0, 0, 1, 2, false), { act: 'garrison', n: 2 });
  assert.equal(brushStep(brush('crossbow'), f, 0, 0, 2, 2, false).act, 'skip', 'full');
  assert.deepEqual(brushStep(brush('crossbow'), f, 0, 0, 2, 2, true), { act: 'garrison', n: 1 }, 'Shift takes one down');
  assert.equal(brushStep(brush('crossbow'), f, 1, 0, 0, 0, false).act, 'skip', 'not on timber');
});

test('the stone brush raises timber and gates to stone in as many upgrades as it takes', () => {
  const f = flat(b(2, 0, 0, 0), b(22, 1, 6, 0), b(2, 3, 12, 0));
  assert.deepEqual(brushStep(brush('stone'), f, 0, 0, 0, 0, false), { act: 'upgrade', times: 2 });
  assert.deepEqual(brushStep(brush('stone'), f, 1, 0, 0, 0, false), { act: 'upgrade', times: 1 }, 'a gate too');
  assert.equal(brushStep(brush('stone'), f, 2, 0, 0, 0, false).act, 'skip');
  assert.equal(brushStep(brush('stone'), f, 0, 0, 0, 0, true).act, 'skip', 'a wall is never lowered');
});

test('a drag paints the pieces it passes over, in the order it reaches them', () => {
  const f = flat(b(15, 0, 0, 0), b(2, 2, 10, 0), b(2, 2, 15, 0.5), b(2, 2, 20, 0), b(2, 2, 20, 30), b(22, 2, 25, 1));
  assert.deepEqual(piecesAlong(f, 26, 0, 9, 0), [5, 3, 2, 1]);
  assert.deepEqual(piecesAlong(f, 9, 0, 9, 0), [1], 'a click without a drag is the piece under it');
});

test('crossbowmen line up along their piece of wall', () => {
  const f = flat(b(2, 2, 0, 0), b(2, 2, 0, 4.8), b(2, 2, 30, 30, 2));
  const walls = [0, 10, 20];
  const [ux, uz] = wallAlong(f, walls, 0);
  assert.ok(Math.abs(ux) < 1e-6 && Math.abs(uz - 1) < 1e-6, 'towards the next piece');
  const [vx, vz] = wallAlong(f, walls, 20);
  assert.ok(Math.abs(vx) < 1e-6 && Math.abs(vz + 1) < 1e-6, 'a lone piece follows its own turn');
  assert.equal(wallSig(f, [0, 2, 0]), `1:2:0:${Math.fround(4.8)}`, 'only the garrisoned piece');
  assert.equal(WALL_TOP.length, 4);
});

test('the client draws the wall walk and the crossbowmen where the core puts them', async () => {
  const { readFile } = await import('node:fs/promises');
  const { WALL_POST_GAP } = await import('../src/render/wallposts.ts');
  const rs = await readFile(new URL('../../crates/game-core/src/battle.rs', import.meta.url), 'utf8');
  const walk = rs.match(/fn wall_walk_height\(tier: u8\) -> f32 \{ \[([^\]]+)\]/);
  assert.ok(walk, 'battle.rs has wall_walk_height');
  const core = walk[1].split(',').map(Number);
  for (let t = 1; t < 4; t++) assert.equal(core[t], WALL_TOP[t], `tier ${t}: the walk the core stands defenders on is the one drawn`);
  const gap = rs.match(/const WALL_POST_GAP: f32 = ([\d.]+);/);
  assert.ok(gap); assert.equal(Number(gap[1]), WALL_POST_GAP, 'the same spacing along the piece');
});

// ---------- the wall designer's strokes (src/walldesign.ts), on a fake world ----------
import { WallDesigner, garrisonReason, sentence } from '../src/walldesign.ts';

/** A small world: wall pieces with tiers, options and garrisons, stocks, and upgrades that cost 10 of resource 0 a tier. */
function fakeWorld(pieces, stock = 100) {
  const bs = pieces.map(([tier, x]) => b(2, tier, x, 0)), opts = pieces.map(() => 0), gar = pieces.map(() => 0), st = [stock, 0, 0];
  let archers = 5;
  const flat = () => Float32Array.from(bs.flat());
  return {
    bs, opts, gar, st,
    buildings_flat: flat, options_flat: () => opts, garrison_flat: () => gar, stocks: () => st, battle_active: () => false,
    garrison_cap: i => (bs[i][1] >= 2 ? 2 : 0),
    garrison_set(i, n) { if (bs[i][1] < 2) return -1; if (n > 2) return -3; const d = n - gar[i]; if (d > archers) return -2; archers -= d; gar[i] = n; return 0; },
    set_option(i, bit, on) { if (on) opts[i] |= 1 << bit; else opts[i] &= ~(1 << bit); return 0; },
    upgrade(i) { if (st[0] < 10) return -6; st[0] -= 10; bs[i][1]++; return 0; },
    upgrade_batch(ids) { return Array.from(ids, i => this.upgrade(i)); },
  };
}
function host(w) {
  const log = { commits: [], changed: 0, frames: [], toasts: [] };
  return { log, h: {
    world: () => w, commit: c => log.commits.push(c), changed: () => log.changed++, settled: () => {}, fx: () => {}, sound: () => {},
    toast: t => log.toasts.push(t), hint: () => {}, maxTier: () => 3, upgradeCost: () => [0, 10], optionBlock: () => 'blocked', placeError: () => undefined,
    nextFrame: f => log.frames.push(f),
  } };
}
const designer = (w, id) => {
  const { log, h } = host(w), d = new WallDesigner(h);
  d.bar = { open: true, current: brush(id), close() {}, setUndo() {}, show() {}, set() {} };   // (the bar is DOM: stand in for it)
  return { d, log };
};
const along = (n) => () => Array.from({ length: n }, (_, i) => i);

test('a drag across many pieces rebuilds the village once a frame and once at its end, not once a piece', () => {
  const w = fakeWorld([[2, 0], [2, 3], [2, 6], [2, 9], [2, 12]]), { d, log } = designer(w, 'stairs');
  d.begin(0, 0, 0, false); d.drag(12, 0, along(5));
  assert.equal(log.commits.length, 5, 'one option command a piece');
  assert.equal(log.frames.length, 1, 'one rebuild asked for, for the whole drag');
  assert.equal(log.changed, 0, 'nothing rebuilt while the dabs are made');
  log.frames[0](); assert.equal(log.changed, 1, 'the frame rebuilds once');
  d.end(); assert.equal(log.changed, 2, 'and the end of the stroke once more');
});

test('the stone brush leaves a piece alone rather than half raised when the stock cannot pay for both tiers', () => {
  const w = fakeWorld([[0, 0]], 15), { d, log } = designer(w, 'stone');
  assert.deepEqual(d.preview(0, false), { act: 'skip', why: 'not enough resources to raise it to stone' });
  d.begin(0, 0, 0, false); d.end();
  assert.equal(w.bs[0][1], 0, 'still a palisade: nothing spent');
  assert.equal(log.commits.length, 0);
  assert.match(log.toasts[0], /not enough resources/);
});

test('undo takes the last stroke back with ordinary commands, and skips a piece that is no longer there', () => {
  const w = fakeWorld([[2, 0], [2, 3]]), { d, log } = designer(w, 'crossbow');
  d.begin(0, 0, 0, false); d.drag(3, 0, along(2)); d.end();
  assert.deepEqual(w.gar, [1, 1]);
  d.undo();
  assert.deepEqual(w.gar, [0, 0], 'both taken down again');
  assert.deepEqual(log.commits.slice(-2), [{ op: 'garrison', idx: 1, kind: 0 }, { op: 'garrison', idx: 0, kind: 0 }], 'in reverse order');
  const { d: d2 } = designer(w, 'banners');
  d2.begin(0, 0, 0, false); d2.end();
  w.bs[0][2] = 40;   // (the piece at index 0 is now another one: the buildings changed)
  d2.undo();
  assert.equal(w.opts[0] & 2, 2, 'the banners of a piece that moved are left');
});

test('garrison reasons read as a phrase for the brush and a sentence for the side pane', () => {
  assert.equal(garrisonReason(-3, true), 'this piece of wall has no room for more crossbowmen');
  assert.equal(sentence(garrisonReason(-3, false)), 'The tower is full.');
  assert.equal(garrisonReason(-99, false, c => (c === -199 ? 'Too steep here.' : undefined)), 'too steep here');
});
