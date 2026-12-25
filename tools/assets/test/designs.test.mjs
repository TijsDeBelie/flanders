import { test } from 'node:test';
import assert from 'node:assert/strict';
import { carried } from '../bevy-designs.ts';

test('the pack has every plain building and only the listed designs', () => {
  for (let kind = 0; kind < 60; kind++) for (let tier = 0; tier < 4; tier++) assert.ok(carried(kind, tier, 0));
  assert.ok(carried(0, 3, 83) && carried(3, 2, 51));
  assert.ok(!carried(0, 1, 83), 'a poor house has no model of its own for a design');
  let designs = 0;
  for (let kind = 0; kind < 60; kind++) for (let tier = 0; tier < 4; tier++) for (let options = 1; options < 256; options++) designs += Number(carried(kind, tier, options));
  assert.equal(designs, 16);
});
