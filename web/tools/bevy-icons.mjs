import { createRequire } from 'node:module';
import { icon, KIND_ICON_NAMES, UNIT_ICON_NAMES } from '../src/ui/icons.ts';

const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT_MODULE || 'playwright');
const resources = [
  'wood', 'planks', 'stone', 'clay', 'bricks', 'ironore', 'iron', 'goldore',
  'gold', 'charcoal', 'grain', 'tools', 'fish', 'smokedfish', 'bread', 'meat', 'smokedmeat',
];
const names = [...KIND_ICON_NAMES, ...resources, 'pop', 'army', 'plague', 'happy'];
const playback = [
  '<rect x="3" y="2" width="3.6" height="12" rx=".6"/><rect x="9.4" y="2" width="3.6" height="12" rx=".6"/>',
  '<path d="M4 2l10 6-10 6z"/>',
  '<path d="M1 2l7 6-7 6zM8 2l7 6-7 6z"/>',
  '<path d="M0 3l5.4 5L0 13zM5.3 3l5.4 5-5.4 5zM10.6 3L16 8l-5.4 5z"/>',
];
const columns = 12;
const size = 32;
const browser = await chromium.launch({
  ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {}),
});
try {
  const page = await browser.newPage({
    viewport: { width: size * columns, height: size * Math.ceil((names.length + playback.length + UNIT_ICON_NAMES.length) / columns) },
  });
  const cells = [
    ...names.map(name => `<span>${icon(name, 28)}</span>`),
    ...playback.map(path => `<span><svg viewBox="0 0 16 16" width="25" height="25" fill="#efe4c8">${path}</svg></span>`),
    // After the playback glyphs, so the cells before them keep their places in the native atlas.
    ...UNIT_ICON_NAMES.map(name => `<span>${icon(name, 28)}</span>`),
  ].join('');
  await page.setContent(`<!doctype html><style>
    body { margin: 0; display: grid; grid-template-columns: repeat(${columns}, ${size}px); }
    span { display: grid; place-items: center; width: ${size}px; height: ${size}px; }
  </style>${cells}`);
  const output = new URL('../../crates/flanders-bevy/assets/ui-icons.png', import.meta.url);
  await page.screenshot({ path: decodeURIComponent(output.pathname), omitBackground: true });
} finally {
  await browser.close();
}
