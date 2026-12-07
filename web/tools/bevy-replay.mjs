import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { initSync, state_hash_part_names, world_restore } from '../src/wasm/game_core.js';

const [binary, snapshot, count = '64'] = process.argv.slice(2);
const ticks = Number(count);
if (!binary || !snapshot || !Number.isInteger(ticks) || ticks < 0 || ticks > 10_000) {
  console.error('Usage: node tools/bevy-replay.mjs NATIVE_BINARY SNAPSHOT [TICKS]');
  process.exit(1);
}

initSync({ module: readFileSync(new URL('../src/wasm/game_core_bg.wasm', import.meta.url)) });
const world = world_restore(readFileSync(snapshot));
if (!world) throw new Error('Wasm could not restore the world snapshot');
const royal = world.royal_status().length > 0;
const parts = ['state', ...state_hash_part_names().split(',')];
const output = execFileSync(binary, ['--snapshot', snapshot, '--advance', count, '--inspect', '--trace-replay'], {
  encoding: 'utf8',
  maxBuffer: 16 * 1024 * 1024,
});
const rows = output.split(/\r?\n/).filter(line => line.startsWith('replay '));
if (rows.length !== ticks + 1) throw new Error(`Expected ${ticks + 1} native replay rows, got ${rows.length}`);

for (const [index, row] of rows.entries()) {
  const [, tick, ...native] = row.split(' ');
  const reference = Array.from(world.state_hash_and_parts(), hash => hash.toString());
  if (tick !== world.tick().toString() || native.length !== reference.length || native.length !== parts.length) {
    throw new Error(`Incompatible native and Wasm replay trace at tick ${tick}`);
  }
  const different = parts.filter((_, field) => native[field] !== reference[field]);
  if (different.length) {
    console.error(`Tick ${tick} diverged in ${different.join(', ')} (native ${native[0]}, Wasm ${reference[0]})`);
    process.exit(1);
  }
  if (index < ticks) {
    if (royal) world.royal_step();
    else world.step();
  }
}
console.log(`Matched ${ticks + 1} checkpoints through tick ${world.tick()} (${world.state_hash()})`);
