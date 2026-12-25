import { defineConfig } from 'vite';

// Serves the page that builds the models (bevy-reference.html), for bevy-assets.mjs to open in a browser of its own.
export default defineConfig({
  // Found before the page opens: found only then, vite reloaded the page, sometimes after an export had started.
  optimizeDeps: { entries: ['bevy-reference.html'] },
});
