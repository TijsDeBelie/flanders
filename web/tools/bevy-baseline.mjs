// Capture the current browser renderer from the same world snapshot and camera arc as the Bevy viewer.
// See crates/flanders-bevy/README.md for the matching native commands.
import { createRequire } from 'node:module';
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';

const [worldName, snapshotPath, out, rawUrl = 'http://127.0.0.1:5173/', frameCount = '120', warmupCount = '60'] = process.argv.slice(2);
const frames = Number(frameCount);
const warmup = Number(warmupCount);
if (!worldName || !snapshotPath || !out || !Number.isInteger(frames) || frames < 1 || frames > 10000
    || !Number.isInteger(warmup) || warmup < 0 || warmup > 10000) {
  console.error('Usage: node tools/bevy-baseline.mjs WORLD SNAPSHOT OUTPUT [URL] [FRAMES] [WARMUP]');
  process.exit(1);
}
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const software = process.env.FLANDERS_SOFTWARE === '1';
const browser = await chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
  args: ['--disable-frame-rate-limit', '--disable-gpu-vsync', ...(software ? ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] : [])],
  headless: software,
});
const bytes = Array.from(await readFile(snapshotPath));
await mkdir(out, { recursive: true });

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1 });
  page.on('pageerror', error => console.error(`Browser error: ${error.message}`));
  page.on('console', message => {
    if (message.type() === 'error' || message.text().startsWith('The Royal March:')) {
      console.error(message.text());
    }
  });
  page.setDefaultTimeout(60_000);
  await page.addInitScript(software => {
    // Let the compositor finish the last measured frame before taking a screenshot.
    const requestFrame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = callback => requestFrame(time => {
      if (!window.__flandersBaselineFreeze) callback(time);
    });
    localStorage.setItem('flanders:tutorial', 'done');
    localStorage.setItem('flanders:display', JSON.stringify({
      quality: software ? 'software' : 'custom',
      adaptive: false, fpsCap: 0, antialias: false, ambientOcclusion: false, glow: false,
    }));
  }, software);
  const url = new URL(rawUrl);
  url.searchParams.set('world', worldName);
  url.searchParams.set('debug', '1');
  await page.goto(url.href, { waitUntil: 'domcontentloaded' });
  await page.locator('#found-pve').evaluate(el => el.click());
  await page.waitForFunction(() => window.__dbg, null, { timeout: 120_000, polling: 250 });
  await page.evaluate(() => {
    const game = window.__game;
    game.setSpeed(0);
    game.setPhotoPhase(0.5);
    game.setSnow(0);
    game.setAutumn(0);
    game.setRain(0);
  });
  console.error(`Waiting for the Royal City in ${worldName}`);
  await page.waitForFunction(() => window.__dbg?.royal, null, { timeout: 360_000, polling: 250 });

  const state = await page.evaluate(async bytes => {
    const wasm = await import('/src/wasm/game_core.js');
    await wasm.default();
    const world = wasm.world_restore(Uint8Array.from(bytes));
    if (!world?.royal_status().length) throw new Error('Expected a Royal City snapshot');
    const game = window.__game, debug = window.__dbg;
    const royal = debug.royal;
    royal.setWorld(world);
    game.refreshTerrain(world);
    royal.syncFull();
    royal.afterTick();
    royal.markCaughtUp();
    return { x: world.origin_x(), z: world.origin_y(), stateHash: String(world.state_hash()), tick: Number(world.tick()) };
  }, bytes);
  console.error(`Measuring tick ${state.tick} after ${warmup} warmup frames`);
  const timeLimit = AbortSignal.timeout(600_000);
  const result = await Promise.race([
    new Promise((_, reject) => {
      timeLimit.addEventListener('abort', () => reject(new Error('Browser frame capture exceeded 10 minutes')), { once: true });
    }),
    page.evaluate(async ({ state, frames, warmup }) => {
      const { x, z, stateHash, tick } = state;
      const game = window.__game, debug = window.__dbg;
      const aim = progress => debug.view(x, z, 590, -0.85 + progress * 0.6, 0.65);
      const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
      aim(0);
      for (let i = 0; i < warmup; i++) await frame();
      const samples = [];
      let last = await frame();
      for (let i = 0; i < frames; i++) {
        const now = await frame();
        samples.push(now - last);
        last = now;
        aim((i + 1) / frames);
      }
      await frame();
      window.__flandersBaselineFreeze = true;
      samples.sort((a, b) => a - b);
      const percentile = p => samples[Math.round((samples.length - 1) * p)];
      return {
        stateHash,
        tick,
        viewport: [innerWidth, innerHeight],
        frameCount: frames,
        warmupFrames: warmup,
        lighting: { dayPhase: 0.5, snow: 0, autumn: 0, rain: 0 },
        p50Ms: percentile(0.5), p95Ms: percentile(0.95), p99Ms: percentile(0.99),
        browserReport: game.perf.report(),
      };
    }, { state, frames, warmup }),
  ]);
  await writeFile(join(out, 'browser-royal-siege.json'), JSON.stringify(result, null, 2) + '\n');
  console.log(JSON.stringify({ stateHash: result.stateHash, frames, p50Ms: result.p50Ms, p95Ms: result.p95Ms, p99Ms: result.p99Ms }));
  const screenshot = await page.evaluate(() => window.__game.captureFrame());
  const prefix = 'data:image/png;base64,';
  if (!screenshot.startsWith(prefix)) throw new Error('Expected a PNG from the browser game canvas');
  await writeFile(join(out, 'browser-royal-siege.png'), Buffer.from(screenshot.slice(prefix.length), 'base64'));
} finally {
  await browser.close();
}
