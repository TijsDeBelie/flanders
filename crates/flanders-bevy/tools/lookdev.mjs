import { spawnSync } from 'node:child_process';
import { closeSync, mkdirSync, openSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const village = ['--seed', '1337', '--village', '0'];
const showcase = [...village, '--panel', 'showcase'];
const siege = ['--seed', '1337', '--siege'];
const shots = {
  strategy: [...showcase, '--advance', '48', '--zoom', '145', '--yaw', '-32', '--pitch', '42',
    '--focus-offset', '0', '-76'],
  street: [...showcase, '--advance', '48', '--zoom', '18', '--yaw', '180', '--pitch', '3',
    '--focus-offset', '0', '-48'],
  river: [...showcase, '--advance', '48', '--zoom', '45', '--yaw', '-14', '--pitch', '32',
    '--focus-offset', '0', '8'],
  siege: [...siege, '--zoom', '74', '--yaw', '-25', '--pitch', '17', '--focus-offset', '0', '70'],
  night: [...showcase, '--advance', '168', '--zoom', '75', '--yaw', '-32', '--pitch', '22'],
  snow: [...showcase, '--advance', '7968', '--zoom', '90', '--yaw', '-32', '--pitch', '32'],
  battle: [...village, '--advance', '68', '--zoom', '40', '--yaw', '-28', '--pitch', '34',
    '--focus-offset', '-8', '18'],
};

const [exe, destination, ...options] = process.argv.slice(2);
const resume = options.includes('--resume');
const requested = options.filter((option) => option !== '--resume');
if (!exe || !destination || requested.some((shot) => !Object.hasOwn(shots, shot))) {
  console.error(`Usage: node lookdev.mjs EXECUTABLE OUTPUT_DIRECTORY [--resume] [${Object.keys(shots).join('|')}]...`);
  process.exit(2);
}
const frames = process.env.FLANDERS_LOOKDEV_FRAMES ?? '120';
const warmup = process.env.FLANDERS_LOOKDEV_WARMUP ?? '60';
const output = resolve(destination);
const report = join(output, 'frame-times.json');
if (!resume) mkdirSync(output);
const results = resume && statSync(report, { throwIfNoEntry: false })
  ? JSON.parse(readFileSync(report, 'utf8'))
  : [];

for (const shot of new Set(requested.length ? requested : Object.keys(shots))) {
  const sceneArgs = [...shots[shot]];
  if (shot === 'battle') {
    const orders = join(output, 'battle-orders.json');
    writeFileSync(orders, JSON.stringify([
      { op: 'cheat', tick: 48, n: 0, kind: 2, x: 0, y: 20 },
      { op: 'cheat', tick: 48, n: 1, kind: 2, x: 1, y: 8 },
      { op: 'cheat', tick: 48, n: 2, kind: 4, x: 200, y: 980 },
    ], null, 2) + '\n');
    sceneArgs.push('--orders', orders);
  }
  for (const quality of ['low', 'medium', 'high', 'ultra']) {
    const name = `${shot}-${quality}`;
    const capture = join(output, `${name}.png`);
    const previous = results.findIndex((entry) => entry.shot === shot && entry.quality === quality);
    if (previous !== -1 && statSync(capture, { throwIfNoEntry: false })?.size) continue;
    const args = [
      ...sceneArgs, '--live', '--no-rivals', '--mute', '--graphics', quality,
      '--still', '--benchmark', frames, '--warmup', warmup, '--capture', capture,
    ];
    const log = join(output, `${name}.log`);
    const fd = openSync(log, 'w');
    let run;
    try {
      run = spawnSync(resolve(exe), args, { stdio: ['ignore', fd, fd], timeout: 600_000 });
    } finally {
      closeSync(fd);
    }
    const receipt = readFileSync(log, 'utf8')
      .match(/^frames=(\d+) p50_ms=([\d.]+) p95_ms=([\d.]+) p99_ms=([\d.]+)\b/m);
    if (run.status !== 0 || !receipt || !statSync(capture, { throwIfNoEntry: false })?.size) {
      console.error(`Capture failed for ${name}. See ${log}`);
      if (run.error) console.error(run.error.message);
      process.exit(1);
    }

    const [, samples, p50, p95, p99] = receipt;
    if (previous !== -1) results.splice(previous, 1);
    results.push({ shot, quality, args, frames: Number(samples),
      p50Ms: Number(p50), p95Ms: Number(p95), p99Ms: Number(p99) });
    writeFileSync(report, JSON.stringify(results, null, 2) + '\n');
    console.log(`${name}  p50 ${p50} ms  p95 ${p95} ms  p99 ${p99} ms`);
  }
}
