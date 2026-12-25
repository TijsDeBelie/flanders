import { createRequire } from 'node:module';
import { mkdir, mkdtemp, readFile, rename, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { checkModelLibrary, checkNativeBuildingKind, checkNativeBuildings, checkNativeLandmarks } from './bevy-model-library.mjs';

const args = process.argv.slice(2);
const landmarks = args.includes('--landmarks');
if (landmarks) args.splice(args.indexOf('--landmarks'), 1);
const kindIndex = args.indexOf('--kind');
const kind = kindIndex < 0 ? undefined : args.splice(kindIndex, 2)[1];
const kitIndex = args.indexOf('--kit');
const kit = kitIndex < 0 ? undefined : args.splice(kitIndex, 2)[1];
const [output, server = 'http://127.0.0.1:5173/', snapshot] = args;
if (!output || (landmarks && !kit) || (kindIndex >= 0 && (!kit || landmarks || !/^\d+$/.test(kind ?? '')))) {
  console.error('Usage: node tools/assets/bevy-assets.mjs ASSET_DIRECTORY [DEV_SERVER] [SNAPSHOT] [--kit PARTS.glb [--landmarks | --kind ID]]');
  process.exit(1);
}

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const browser = await chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
  ...(kit ? { args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] } : {}),
});
let temporary;
try {
  const page = await browser.newPage({ acceptDownloads: true });
  await page.goto(new URL('/bevy-reference.html', server).href);
  if (snapshot) await page.locator('input[name=snapshot]').setInputFiles(snapshot);
  if (kit) await page.locator('input[name=kit]').setInputFiles(kit);
  if (kind !== undefined) await page.locator('input[name=kind]').fill(kind);
  await page.locator('select[name=mode]').selectOption(landmarks ? 'landmarks' : kind !== undefined ? 'building' : kit ? 'buildings' : 'models');
  const button = page.getByRole('button', { name: 'Export glTF binary' });
  const timeout = kit ? 300_000 : 180_000;
  const [download] = await Promise.all([
    page.waitForEvent('download', { timeout }),
    (async () => {
      await button.click();
      await page.waitForFunction(
        () => {
          const state = document.querySelector('[role=status]')?.textContent;
          return state && state !== 'Building the model library…';
        },
        undefined,
        { timeout },
      );
      const status = await page.getByRole('status').textContent();
      if (!status.startsWith('Exported ')) throw new Error(status);
    })(),
  ]);

  await mkdir(output, { recursive: true });
  temporary = await mkdtemp(join(output, '.flanders-models-'));
  const name = kit ? 'flanders-buildings.glb' : 'flanders-models.glb';
  const file = join(temporary, name);
  const downloaded = await download.path();
  await rename(downloaded, file).catch(error => {
    if (error.code !== 'EXDEV') throw error;
    return download.saveAs(file);
  });
  await page.close();
  const bytes = await readFile(file);
  const count = kind !== undefined ? checkNativeBuildingKind(bytes, Number(kind))
    : (landmarks ? checkNativeLandmarks : kit ? checkNativeBuildings : checkModelLibrary)(bytes);
  const destination = join(output, name);
  await rename(file, destination);
  console.log(`Wrote ${destination} with ${count} model templates`);
} finally {
  await browser.close();
  if (temporary) await rm(temporary, { recursive: true, force: true });
}
