import { createRequire } from 'node:module';
import { writeFile } from 'node:fs/promises';
import { ROAD_MATERIALS, roadPixels } from '../src/render/roadlook.ts';

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const size = 256;
const layers = ROAD_MATERIALS.map(name => Array.from(roadPixels(name, size)));
const browser = await chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
});
try {
  const page = await browser.newPage();
  const encoded = await page.evaluate(({ size, layers }) => {
    const canvas = document.createElement('canvas');
    canvas.width = size;
    canvas.height = size * layers.length;
    const context = canvas.getContext('2d');
    layers.forEach((rgba, layer) => {
      context.putImageData(new ImageData(Uint8ClampedArray.from(rgba), size, size), 0, size * layer);
    });
    return canvas.toDataURL('image/png').split(',')[1];
  }, { size, layers });
  await writeFile(new URL('../../crates/flanders-bevy/assets/road-surfaces.png', import.meta.url), Buffer.from(encoded, 'base64'));
} finally {
  await browser.close();
}
