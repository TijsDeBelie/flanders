#!/usr/bin/env node
// Polygon budget for the building kit (flanders-buildings.glb), read from the glTF's accessor counts, so it needs no
// mesh data and runs in seconds on the full pack.
//
// Scenes are named building-KIND-TIER-...-kit-LEVEL, LEVEL being 0 (near), 1 (middle) or far (a billboard card).
//   level 0   at most LEVEL0_MAX triangles
//   level 1   at most LEVEL1_MAX triangles, and at most LEVEL1_RATIO of its level 0 once that has LEVEL1_FLOOR or more
//   far       at most FAR_MAX triangles
// The extras that hang on a building (extra-KIND-TIER-BIT-kit-LEVEL) have a limit of their own, EXTRA_MAX for each level: a
// building may have eight of them.
// Scenes that are over budget today are listed in kit-budget.json with the triangles they have now: they may get lighter
// but never heavier, and a scene that is not listed may not go over at all (a ratchet). After making a model lighter,
// run with --update to lower its entry (it only ever lowers entries and drops ones that now pass).
//
//   node tools/assets/bevy-kit-budget.mjs PATH/TO/flanders-buildings.glb [--update] [--quiet]

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const LEVEL0_MAX = 60_000;
export const LEVEL1_MAX = 30_000;
export const LEVEL1_RATIO = 0.7;
/** A near level lighter than this is cheap enough to be drawn from further away: its middle level need not save much. */
export const LEVEL1_FLOOR = 10_000;
export const FAR_MAX = 1_500;
export const EXTRA_MAX = [4_000, 3_500];

const here = path.dirname(fileURLToPath(import.meta.url));
const EXCEPTIONS = path.join(here, 'kit-budget.json');

/** The glTF JSON chunk of a .glb. */
export function readGltfJson(bytes) {
  if (bytes.readUInt32LE(0) !== 0x46546c67) throw new Error('not a .glb');
  const length = bytes.readUInt32LE(12);
  return JSON.parse(bytes.subarray(20, 20 + length).toString('utf8'));
}

/** Triangles of every scene, by scene name. */
export function sceneTriangles(gltf) {
  const accessors = gltf.accessors ?? [];
  const meshTriangles = (gltf.meshes ?? []).map(mesh =>
    mesh.primitives.reduce((sum, primitive) => {
      const count = primitive.indices !== undefined
        ? accessors[primitive.indices].count
        : accessors[primitive.attributes.POSITION].count;
      return sum + Math.floor(count / 3);
    }, 0));
  const nodes = gltf.nodes ?? [];
  const walk = index => {
    const node = nodes[index];
    return (node.mesh !== undefined ? meshTriangles[node.mesh] : 0)
      + (node.children ?? []).reduce((sum, child) => sum + walk(child), 0);
  };
  const out = new Map();
  for (const scene of gltf.scenes ?? []) {
    out.set(scene.name, (scene.nodes ?? []).reduce((sum, node) => sum + walk(node), 0));
  }
  return out;
}

/** What is over budget: [{ scene, triangles, limit, rule }]. */
export function violations(triangles) {
  const found = [];
  for (const [scene, count] of triangles) {
    const extra = /^extra-.*-kit-([01])$/.exec(scene);
    if (extra && count > EXTRA_MAX[extra[1]]) {
      found.push({ scene, triangles: count, limit: EXTRA_MAX[extra[1]], rule: 'extra over the triangle limit' });
    }
    const match = /^(building-.*)-kit-(0|1|far)$/.exec(scene);
    if (!match) continue;
    const [, key, level] = match;
    if (level === '0' && count > LEVEL0_MAX) {
      found.push({ scene, triangles: count, limit: LEVEL0_MAX, rule: 'level 0 over the triangle limit' });
    }
    if (level === 'far' && count > FAR_MAX) {
      found.push({ scene, triangles: count, limit: FAR_MAX, rule: 'far card over the triangle limit' });
    }
    if (level === '1') {
      const near = triangles.get(`${key}-kit-0`) ?? 0;
      const limit = near >= LEVEL1_FLOOR ? Math.min(LEVEL1_MAX, Math.floor(near * LEVEL1_RATIO)) : LEVEL1_MAX;
      if (count > limit) {
        found.push({ scene, triangles: count, limit, rule: 'level 1 not light enough against level 0' });
      }
    }
  }
  return found;
}

/** Splits violations by the exception list: [new problems, listed ones that got heavier, listed ones now fine]. */
export function judge(found, exceptions) {
  const now = new Map(found.map(v => [v.scene, v]));
  const bad = [];
  const heavier = [];
  for (const v of found) {
    const allowed = exceptions[v.scene];
    if (allowed === undefined) bad.push(v);
    else if (v.triangles > allowed) heavier.push({ ...v, allowed });
  }
  const fixed = Object.keys(exceptions).filter(scene => !now.has(scene));
  return { bad, heavier, fixed };
}

function main() {
  const args = process.argv.slice(2);
  const file = args.find(a => !a.startsWith('--'));
  if (!file) {
    console.error('usage: bevy-kit-budget.mjs flanders-buildings.glb [--update] [--quiet]');
    process.exit(2);
  }
  const quiet = args.includes('--quiet');
  const found = violations(sceneTriangles(readGltfJson(fs.readFileSync(file))));
  const exceptions = fs.existsSync(EXCEPTIONS) ? JSON.parse(fs.readFileSync(EXCEPTIONS, 'utf8')) : {};
  if (args.includes('--update')) {
    const next = {};
    for (const v of found) {
      const before = exceptions[v.scene];
      next[v.scene] = before === undefined ? v.triangles : Math.min(before, v.triangles);
    }
    fs.writeFileSync(EXCEPTIONS, `${JSON.stringify(Object.fromEntries(Object.entries(next).sort()), null, 2)}\n`);
    console.log(`kit budget: ${Object.keys(next).length} scenes listed (was ${Object.keys(exceptions).length})`);
    return;
  }
  const { bad, heavier, fixed } = judge(found, exceptions);
  if (!quiet) {
    console.log(`kit budget: ${found.length} scenes over budget, ${Object.keys(exceptions).length} listed, ${fixed.length} listed ones now pass`);
  }
  for (const v of bad) console.error(`NEW   ${v.scene}: ${v.triangles} triangles, limit ${v.limit} (${v.rule})`);
  for (const v of heavier) console.error(`HEAVIER ${v.scene}: ${v.triangles} triangles, was ${v.allowed} (${v.rule})`);
  if (fixed.length && !quiet) console.log(`lighter now, run with --update to lower the list: ${fixed.slice(0, 5).join(', ')}${fixed.length > 5 ? ', ...' : ''}`);
  if (bad.length || heavier.length) process.exit(1);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main();
