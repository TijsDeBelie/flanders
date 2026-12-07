import { createRequire } from 'node:module';
import { mkdir, mkdtemp, readFile, rename, rm } from 'node:fs/promises';
import { join } from 'node:path';

const [output, server = 'http://127.0.0.1:5173/', snapshot] = process.argv.slice(2);
if (!output) {
  console.error('Usage: node tools/bevy-assets.mjs ASSET_DIRECTORY [DEV_SERVER] [SNAPSHOT]');
  process.exit(1);
}

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser = await chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
});
let temporary;
try {
  const page = await browser.newPage({ acceptDownloads: true });
  await page.goto(new URL('/tools/bevy-reference.html', server).href);
  if (snapshot) await page.locator('input[name=snapshot]').setInputFiles(snapshot);
  await page.locator('select[name=mode]').selectOption('models');
  const button = page.getByRole('button', { name: 'Export glTF binary' });
  const [download] = await Promise.all([
    page.waitForEvent('download', { timeout: 180_000 }),
    (async () => {
      await button.click();
      await page.waitForFunction(
        () => {
          const state = document.querySelector('[role=status]')?.textContent;
          return state && state !== 'Building the model library…';
        },
        undefined,
        { timeout: 180_000 },
      );
      const status = await page.getByRole('status').textContent();
      if (!status.startsWith('Exported ')) throw new Error(status);
    })(),
  ]);

  await mkdir(output, { recursive: true });
  temporary = await mkdtemp(join(output, '.flanders-models-'));
  const file = join(temporary, 'flanders-models.glb');
  await download.saveAs(file);
  const bytes = await readFile(file);
  if (bytes.toString('ascii', 0, 4) !== 'glTF' || bytes.readUInt32LE(8) !== bytes.length) {
    throw new Error('The model export is not a complete glTF binary');
  }
  const manifest = JSON.parse(bytes.toString('utf8', 20, 20 + bytes.readUInt32LE(12)));
  const scenes = new Set(manifest.scenes.map(scene => scene.name));
  if (!scenes.has('building-0-0-0-0-0') || ![0, 1].every(side =>
    Array.from({ length: 8 }, (_, kind) => scenes.has(`unit-${side}-${kind}`)).every(Boolean))) {
    throw new Error('The export is missing building or army templates');
  }
  for (const kind of [0, 1, 2]) for (const level of [0, 1, 2]) {
    if (!manifest.nodes.some(node => node.name === `tree-${kind}-${level}` && Number.isInteger(node.mesh))) {
      throw new Error('The export is missing tree mesh templates');
    }
  }
  const destination = join(output, 'flanders-models.glb');
  await rename(file, destination);
  console.log(`Wrote ${destination} with ${scenes.size} model templates`);
} finally {
  await browser.close();
  if (temporary) await rm(temporary, { recursive: true, force: true });
}
