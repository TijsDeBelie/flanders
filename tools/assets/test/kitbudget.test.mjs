import test from 'node:test';
import assert from 'node:assert/strict';
import { sceneTriangles, violations, judge, LEVEL0_MAX, LEVEL1_MAX, FAR_MAX, EXTRA_MAX } from '../bevy-kit-budget.mjs';

/** A glTF with one mesh per scene, each with the given triangle count. */
function gltf(scenes) {
  const accessors = [];
  const meshes = [];
  const nodes = [];
  const out = [];
  for (const [name, triangles] of Object.entries(scenes)) {
    accessors.push({ count: triangles * 3 });
    meshes.push({ primitives: [{ attributes: { POSITION: 0 }, indices: accessors.length - 1 }] });
    nodes.push({ mesh: meshes.length - 1 });
    out.push({ name, nodes: [nodes.length - 1] });
  }
  return { accessors, meshes, nodes, scenes: out };
}

test('triangles are counted from the index accessors, through child nodes', () => {
  const doc = {
    accessors: [{ count: 30 }, { count: 60 }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 0 }] }, { primitives: [{ attributes: { POSITION: 1 } }] }],
    nodes: [{ mesh: 0, children: [1] }, { mesh: 1 }],
    scenes: [{ name: 'a', nodes: [0] }],
  };
  assert.equal(sceneTriangles(doc).get('a'), 10 + 20);
});

test('a kit within every limit has no violations', () => {
  const found = violations(sceneTriangles(gltf({
    'building-0-0-0-0-0-kit-0': 9_000,
    'building-0-0-0-0-0-kit-1': 4_000,
    'building-0-0-0-0-0-kit-far': 2,
  })));
  assert.deepEqual(found, []);
});

test('each level is held to its own limit', () => {
  const found = violations(sceneTriangles(gltf({
    'building-1-0-0-0-0-kit-0': LEVEL0_MAX + 1,
    'building-1-0-0-0-0-kit-1': LEVEL1_MAX + 1,
    'building-1-0-0-0-0-kit-far': FAR_MAX + 1,
  })));
  assert.equal(found.length, 3);
});

test('an extra has a limit of its own at each level', () => {
  const found = violations(sceneTriangles(gltf({
    'extra-0-1-1-kit-0': EXTRA_MAX[0],
    'extra-0-1-1-kit-1': EXTRA_MAX[1] + 1,
    'extra-3-1-0+2-kit-0': EXTRA_MAX[0] + 1,
  })));
  assert.deepEqual(found.map(v => v.scene), ['extra-0-1-1-kit-1', 'extra-3-1-0+2-kit-0']);
});

test('a middle level that barely reduces its near level is over budget', () => {
  const found = violations(sceneTriangles(gltf({
    'building-2-0-0-0-0-kit-0': 20_000,
    'building-2-0-0-0-0-kit-1': 19_000,
  })));
  assert.equal(found.length, 1);
  assert.match(found[0].rule, /level 1/);
  // a tiny model has nothing to gain from a middle level
  assert.deepEqual(violations(sceneTriangles(gltf({ 'building-3-0-0-0-0-kit-0': 800, 'building-3-0-0-0-0-kit-1': 800 }))), []);
});

test('listed scenes may get lighter but never heavier, and new ones may not go over', () => {
  const found = violations(sceneTriangles(gltf({
    'building-4-0-0-0-0-kit-0': 90_000,
    'building-5-0-0-0-0-kit-0': 70_000,
  })));
  const verdict = judge(found, { 'building-4-0-0-0-0-kit-0': 100_000, 'building-5-0-0-0-0-kit-0': 65_000, 'building-6-0-0-0-0-kit-0': 80_000 });
  assert.equal(verdict.bad.length, 0);
  assert.deepEqual(verdict.heavier.map(v => v.scene), ['building-5-0-0-0-0-kit-0']);
  assert.deepEqual(verdict.fixed, ['building-6-0-0-0-0-kit-0']);
  assert.equal(judge(found, {}).bad.length, 2);
});
