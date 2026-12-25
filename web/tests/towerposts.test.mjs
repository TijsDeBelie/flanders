import test from 'node:test';
import assert from 'node:assert/strict';
import { linkWalls, towerPosts } from '../src/render/wallgraph.ts';

const line = (n, step = 5) => Array.from({ length: n }, (_, i) => ({ x: i * step, z: 0, kind: 2 }));
const run = nodes => { const { adj } = linkWalls(nodes); return towerPosts(nodes, adj, nodes.map(() => false), nodes.map(() => false)); };

test('a straight wall has towers at its ends and only every few pieces between', () => {
  const t = run(line(10));
  assert.equal(t[0], true); assert.equal(t[9], true);
  const inner = t.slice(1, 9).filter(Boolean).length;
  assert.ok(inner >= 1 && inner <= 2, `inner towers ${inner}`);
  for (let i = 0; i < 9; i++) assert.ok(!(t[i] && t[i + 1]) || i === 0 || i === 8, `no two towers side by side at ${i}`);
  // no more than four plain pieces in a row
  let gap = 0; for (const x of t) { gap = x ? 0 : gap + 1; assert.ok(gap <= 4); }
});

test('a corner keeps its tower, and a short run needs none between', () => {
  const nodes = [...line(3), { x: 10, z: 5, kind: 2 }, { x: 10, z: 10, kind: 2 }];
  const t = run(nodes);
  assert.equal(t[2], true);          // the corner
  assert.equal(t[1], false);
});

test('fixed posts (a step down) are towers, and a closed ring of straight pieces still gets towers', () => {
  const nodes = line(7), { adj } = linkWalls(nodes);
  const fixed = nodes.map((_, i) => i === 3);
  assert.equal(towerPosts(nodes, adj, fixed, nodes.map(() => false))[3], true);
  // a large circle: every bend is under 20 degrees, so towers come from the spacing alone
  const ring = Array.from({ length: 24 }, (_, i) => ({ x: Math.cos(i / 24 * Math.PI * 2) * 19, z: Math.sin(i / 24 * Math.PI * 2) * 19, kind: 2 }));
  const r = run(ring), n = r.filter(Boolean).length;
  assert.ok(n >= 4 && n <= 7, `ring towers ${n}`);
});

test('a corner rounded over several pieces gets one tower, not one at each', () => {
  // a straight run, a quarter turn over four pieces (each bending 22.5..30 degrees), then another straight run
  const pts = [];
  for (let i = 0; i < 6; i++) pts.push([i * 5, 0]);
  let x = 25, z = 0, a = 0;
  for (let k = 0; k < 4; k++) { a += Math.PI / 2 / 4; x += Math.cos(a) * 5; z += Math.sin(a) * 5; pts.push([x, z]); }
  for (let i = 1; i <= 5; i++) pts.push([x, z + i * 5]);
  const nodes = pts.map(([x, z]) => ({ x, z, kind: 2 })), { adj } = linkWalls(nodes);
  const t = towerPosts(nodes, adj, nodes.map(() => false), nodes.map(() => false));
  const bendTowers = t.slice(5, 10).filter(Boolean).length;
  assert.ok(bendTowers >= 1 && bendTowers <= 2, `towers round the bend: ${bendTowers}`);
  for (let i = 1; i + 1 < t.length - 1; i++) assert.ok(!(t[i] && t[i + 1]), `neighbouring towers at ${i}`);
});

test('a square corner keeps its tower and its neighbours stay plain', () => {
  const nodes = [...line(5), ...Array.from({ length: 4 }, (_, i) => ({ x: 20, z: (i + 1) * 5, kind: 2 }))], { adj } = linkWalls(nodes);
  const t = towerPosts(nodes, adj, nodes.map(() => false), nodes.map(() => false));
  assert.equal(t[4], true); assert.equal(t[3], false); assert.equal(t[5], false);
});

test('the piece beside a gate stays plain: the gate ends the run', () => {
  const nodes = [...line(4), { x: 22, z: 0, kind: 22 }, ...Array.from({ length: 4 }, (_, i) => ({ x: 29 + i * 5, z: 0, kind: 2 }))], { adj } = linkWalls(nodes);
  const t = towerPosts(nodes, adj, nodes.map(() => false), nodes.map(n => n.kind !== 2));
  assert.equal(t[3], false); assert.equal(t[5], false); assert.equal(t[4], false);
});

import { galleryLengths, insideSide } from '../src/render/wallgraph.ts';

test('a timber gallery is low before a gun', () => {
  assert.deepEqual(galleryLengths(0.9, 2.7, [4]), [[0.9, 2.7, false]]);
  assert.deepEqual(galleryLengths(1, 3, [3]), [[1, 2.25, false], [2.25, 3, true]]);
  assert.deepEqual(galleryLengths(1, 4, [2]), [[1, 1.25, false], [1.25, 2.75, true], [2.75, 4, false]]);
});

test('inside and outside: a square enclosure with a bastion pushed out at one corner', () => {
  // a square from (0,0) to (40,40), whose corner at (40,40) is replaced by a bastion bulging out to (52,52)
  const pts = [[0, 0], [40, 0], [40, 30], [48, 34], [52, 42], [50, 50], [42, 52], [34, 48], [30, 40], [0, 40]];
  const segs = pts.map((p, i) => [...p, ...pts[(i + 1) % pts.length]]);
  // the piece from (40,30) to (48,34) runs east: the inside of the bastion is to its south (+z), even though the square's middle lies to the north-west
  assert.equal(insideSide(44, 32, 0, 1, segs), 1);
  assert.equal(insideSide(44, 32, 0, -1, segs), -1);
  // the main wall's west side: inside is east
  assert.equal(insideSide(0, 20, 1, 0, segs), 1);
  // the bastion's tip: inside is back towards the town
  assert.equal(insideSide(51, 46, -1, 0, segs), 1);
  // a ring within a ring within a ring: each has its inside towards the middle
  const ring = r => [[-r, -r, r, -r], [r, -r, r, r], [r, r, -r, r], [-r, r, -r, -r]];
  const rings = [40, 60, 80].flatMap(ring);
  for (const r of [40, 60, 80]) { assert.equal(insideSide(-r, 5, 1, 0, rings), 1); assert.equal(insideSide(r, 5, 1, 0, rings), -1); }
  // a lone straight wall encloses nothing
  assert.equal(insideSide(5, 0, 0, 1, [[0, 0, 10, 0]]), 0);
});
