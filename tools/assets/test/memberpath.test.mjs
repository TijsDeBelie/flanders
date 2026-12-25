import test from 'node:test';
import assert from 'node:assert/strict';
import { arrivalSlot, marchPoint, marchSlot } from '../src/marchfile.ts';

const corner = [0, 0, 0, 0, 5, 0, 0, 5, 5, 7, 0, 12];
test('a march interpolates along both legs of a corner', () => {
  assert.deepEqual(marchPoint(corner, 4), { x: 4, z: 0, mode: 0, yaw: Math.PI / 2 });
  assert.deepEqual(marchPoint(corner, 6), { x: 5, z: 1, mode: 0, yaw: 0 });
});
test('soldiers leave one by one with a consistent gap along the line', () => {
  assert.equal(marchSlot(corner, 3, 2, 1.5), null);
  assert.equal(marchSlot(corner, 4, 2, 1.5).x, 1);
  assert.equal(marchSlot(corner, 8, 1, 1.5).z, 1.5);
  assert.equal(marchSlot(corner, 13.5, 1, 1.5), null);
  assert.equal(marchSlot(corner, 18, 0, 1.5).z, 7);
});
test('the mode belongs to the crossed segment, so each soldier boards independently', () => {
  const route = [0, 0, 0, 0, 2, 0, 0, 2, 6, 0, 2, 6, 8, 0, 0, 8];
  assert.equal(marchSlot(route, 7, 0, 2).mode, 0);
  assert.equal(marchSlot(route, 7, 1, 2).mode, 2);
  assert.equal(marchSlot(route, 7, 3, 2).mode, 0);
});

test('an arrival spreads into a slot around a corner and holds there', () => {
  const approach = [3, 4, 0, -7, 3, 0, 0, -3, 0, 0, 0, 0];
  assert.equal(arrivalSlot(approach, 0.2, 1, 6, 1, false), null, 'people peel off the end in order');
  const moving = arrivalSlot(approach, 5, 0, 6, 1, false);
  assert.deepEqual([moving.x, moving.z], [3, 2], 'use both path segments around the corner');
  const settled = arrivalSlot(approach, 0, 0, 6, 1, true);
  assert.deepEqual([settled.x, settled.z, settled.yaw], [3, 4, 1]);
});

test('a column walks abreast where the track has room, and files through where it has not', async () => {
  const { abreastSlot, marchLanes, trackRooms, LANE } = await import('../src/marchfile.ts');
  assert.equal(marchLanes(5), 1); assert.equal(marchLanes(12), 2); assert.equal(marchLanes(40), 3);
  const road = [0, 0, 0, 0, 0, 20, 0, 20];   // straight north (+z)
  const wide = trackRooms(road, () => 3);
  assert.deepEqual([...wide], [3, 3]);
  // three abreast: the row of ranks 3, 4, 5 walks one gap behind the first, spread across the road
  const row = [3, 4, 5].map(r => abreastSlot(road, 10, r, 1.5, 3, wide));
  for (const p of row) assert.ok(Math.abs(p.z - 8.5) < 1e-6);
  assert.deepEqual(row.map(p => Math.round(Math.abs(p.x) * 100) / 100), [LANE, 0, LANE]);
  assert.ok(row[0].x * row[2].x < 0, 'on both sides of the line');
  // no room: the same row goes in single file, each a little behind the other, on the line
  const narrow = trackRooms(road, () => 0.4);
  const file = [3, 4, 5].map(r => abreastSlot(road, 10, r, 1.5, 3, narrow));
  for (const p of file) assert.equal(p.x, 0);
  assert.deepEqual(file.map(p => p.z), [8.5, 8, 7.5]);
  // water and felling legs have no room at all
  assert.deepEqual([...trackRooms([0, 0, 2, 0, 0, 5, 2, 5], () => 3)], [0, 0]);
  // one lane is the old single file
  assert.deepEqual(abreastSlot(road, 10, 2, 1.5, 1, wide), { x: 0, z: 7, mode: 0, yaw: 0 });
});
