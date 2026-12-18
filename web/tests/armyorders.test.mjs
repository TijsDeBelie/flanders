import { test } from 'node:test';
import assert from 'node:assert/strict';
import { attackTargetsFromLog, keepLiving, sanitizeOrders } from '../src/armyorders.ts';

test('a march on a village is read back from the history', () => {
  const m = attackTargetsFromLog([
    { op: 'march', idx: 3, x: 1, y: 2, to: 'pubA' },
    { op: 'march', idx: 4, x: 1, y: 2, to: 'pubB' },
    { op: 'march', idx: 5, x: 1, y: 2, to: 'pubC' },
    { op: 'place', idx: 9 },
  ]);
  assert.deepEqual([...m], [[3, 'pubA'], [4, 'pubB'], [5, 'pubC']]);
});

test('a later plain march, halt, recall, defend or the attack going in clears it', () => {
  const base = [{ op: 'march', idx: 1, to: 'k' }, { op: 'march', idx: 2, to: 'k' }, { op: 'march', idx: 3, to: 'k' }, { op: 'march', idx: 4, to: 'k' }, { op: 'march', idx: 5, to: 'k' }, { op: 'march', idx: 6, to: 'k' }, { op: 'march', idx: 7, to: 'k' }];
  const m = attackTargetsFromLog([...base, { op: 'march', idx: 1 }, { op: 'halt', idx: 2 }, { op: 'recall', idx: 3 }, { op: 'defend', idx: 4 }, { op: 'sendatk', idx: 5, to: 'k' }, { op: 'sendaid', idx: 6, to: 'k' }]);
  assert.deepEqual([...m], [[7, 'k']]);
});

test('a new target replaces the old one', () => {
  assert.equal(attackTargetsFromLog([{ op: 'march', idx: 1, to: 'a' }, { op: 'march', idx: 1, to: 'b' }]).get(1), 'b');
});

test('a damaged side store never throws and keeps only well-formed orders', () => {
  for (const bad of [null, undefined, 3, 'x', [], { visit: 'no' }]) assert.deepEqual(sanitizeOrders(bad), { visit: [], join: [], crown: [] });
  const o = sanitizeOrders({ visit: [[1, 10.5, -3], [2, 'x', 0], 'junk'], join: [[3, 4, 1], [5, 5, 0], [6, -1, 0]], crown: [7, -2, 1.5, 'z'] });
  assert.deepEqual(o, { visit: [[1, 10.5, -3]], join: [[3, 4, 1]], crown: [7] });
});

test('orders of armies that are gone are dropped, and a join needs both armies', () => {
  const o = keepLiving({ visit: [[1, 0, 0], [2, 0, 0]], join: [[3, 4, 0], [5, 9, 0]], crown: [6, 8] }, new Set([1, 3, 4, 5, 6]));
  assert.deepEqual(o, { visit: [[1, 0, 0]], join: [[3, 4, 0]], crown: [6] });
});
