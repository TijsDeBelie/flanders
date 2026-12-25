import { test } from 'node:test';
import assert from 'node:assert/strict';
import { extrasOf, makesWay } from '../bevy-extras.ts';

const definition = (id, ...tiers) => ({ id, maxTier: 3, opts: tiers.map(t => ({ t })) });

test('every extra is in the pack once, from the tier it can be had at', () => {
  const house = definition(0, 0, 0, 0, 1, 2);
  assert.deepEqual(extrasOf(house, 0).map(extra => extra.scene), ['extra-0-0-0', 'extra-0-0-1', 'extra-0-0-2']);
  assert.deepEqual(extrasOf(house, 1).map(extra => extra.bit), [0, 1, 2, 3]);
  assert.equal(extrasOf(house, 3).length, 5);
  assert.deepEqual(extrasOf(definition(38), 3), []);
});

test('a tower\'s banner also has its place on the spire, once a spire can be had', () => {
  const tower = definition(3, 0, 1, 1);
  assert.deepEqual(extrasOf(tower, 0), [{ bit: 0, beside: 0, scene: 'extra-3-0-0' }]);
  // (the game asks for these names: `BuildingArt::extra_names` in crates/flanders-bevy/src/scene.rs)
  assert.deepEqual(extrasOf(tower, 1).map(({ beside, scene }) => [beside, scene]),
    [[0, 'extra-3-1-0'], [4, 'extra-3-1-0+2'], [0, 'extra-3-1-1'], [0, 'extra-3-1-2']]);
});

test('what an extra takes the place of carries its number', () => {
  assert.equal(makesWay(3, 'roof'), 'native-until:2');
  assert.equal(makesWay(35, 'warehouseFooting'), 'native-until:3');
  assert.equal(makesWay(35, 'port-pile-1-2'), undefined);
  assert.equal(makesWay(0, 'roof'), undefined);
});
