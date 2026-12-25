# Flanders native Bevy migration

Ship Flanders as a native desktop game. The Bevy executable owns the window, renderer, controls, UI, audio, saves and multiplayer connection. Players install and launch it directly. Use the existing web build as a benchmark and a source of save files during development. The native release runs without a browser, a webview, JavaScript or Wasm.

The first milestone is a native build that loads the Royal City and a saved siege, renders them with the new stone and timber materials, and shows a measured frame-time improvement at comparable settings. Start on Windows and Linux for the prototype. Confirm the full platform list before packaging a release.

Visual parity is a release requirement. Use the same models, wall silhouettes, layout, material palette, lighting and weather as the browser reference. Compare the same snapshot at fixed camera poses, times of day and weather conditions. Review building and wall close-ups, the town from map height, and an active siege. Establish parity at matched settings before judging higher-resolution materials.

## Status and engine choice (2026-12-12)

Stages 1 and 3 are largely done. The native client plays a full local village: construction, terrain tools, walls, roads, bridges, armies, battles, the Crown chapters, saves, imported browser backups and direct signed peer replay. Open work: live networked play and discovery, the full offline campaign (computer rivals, the homage and siege chapters), unit animation, wall accessories, installers, and frame-time measurements on real GPUs.

**Engine.** Stay on Bevy. It runs `game-core` in-process with no bindings, so the deterministic simulation, replay and state hashes stay exactly as they are. Its renderer already includes the effects the visual upgrade needs: physically based materials, cascaded shadows, SSAO, contact shadows, bloom, SMAA and TAA, depth of field, volumetric fog and screen-space reflections. These are used by the High and Ultra presets. Moving to Unreal or Godot would mean rewriting the 16,000-line native client and putting an FFI boundary in front of the simulation. It would not improve the look by itself, because the look depends mostly on the art.

**Blender.** You do not need Blender to ship. The browser's procedural model code is the art source, and `tools/assets/bevy-assets.mjs` bakes it into `flanders-models.glb` at build time. The browser is only a build tool, and the installed game runs fully native. Blender becomes the right tool for stage 2's hand-authored northern European castle set and close-up hero buildings. Bevy loads glTF directly, so Blender assets can replace templates in the model library one at a time, matched by kind and tier. Plan that as art production with an artist. Code changes alone will not produce it.

**Next visual steps, by value.** (1) Re-export the model library with the authored PBR stone, timber and roof sets once they exist. (2) Animated units and crowds. (3) TAA in place of SMAA, once the grass and water shaders write motion vectors. (4) Volumetric light in mist and rain, and screen-space reflections on moats. (5) Smooth the water edge, which still follows the grid in steps.

## What to keep and what to split

| Today | Native plan |
|---|---|
| [`crates/game-core/src/lib.rs`](../crates/game-core/src/lib.rs) and sibling Rust modules | Keep `game-core` as the deterministic library for terrain, buildings, economy, AI, combat, royal sieges, saves and state hashes. The crate already builds as an `rlib`. Bevy can call `World::step`, `world_restore`, `snapshot`, `state_hash` and `World::royal_city` directly. |
| Wasm exports and flattened arrays | Use the existing Rust API to start. Add typed read-only views or reusable render buffers for buildings, terrain chunks, armies and events where profiling shows copy or allocation cost. Keep internal state private. Move JS-specific bindings behind a feature or into a thin adapter as those interfaces are touched. Preserve snapshot encoding and replay order while splitting Rust modules. |
| [`web/src/main.ts`](../web/src/main.ts) and [`commands.ts`](../web/src/commands.ts) | This is the main split. Port command validation and dispatch, fixed-tick session orchestration, AI village coordination, diplomatic arrivals, and royal-city interactions into Rust modules. Keep the ordering used by `stepLocal` and the command replay path. Put startup and Bevy plugin registration in a small native `main.rs`. Organize world rendering, camera and input, UI, audio, storage and networking as separate modules. |
| [`web/src/render/`](../web/src/render/) and the web UI | Rebuild presentation in Bevy. Reuse geometry rules, model references, text, controls and interaction designs where useful. Keep simulation coordinates and picking consistent with the Rust terrain, doors and wall graph. |

Keep a single authoritative `World` per village or royal city. Bevy entities hold render and interaction state. A fixed-tick Rust session applies commands and steps the worlds. Rendering interpolates between read-only views of that state. Move replay and route preparation to bounded background jobs, then apply their results on the simulation thread at the same tick boundaries. Native code calls `game-core` in-process.

## Delivery sequence

### 1. Baseline and native viewer

- Record release-build runs for a new village, a late-game settlement, the Crown city, and a full royal siege. Save fixed seeds, snapshots, camera paths, viewport, rendering settings and hardware alongside the results. Use the audit's [core benchmarks](FEUDAL-AUDIT.md#performance-checks) alongside these new whole-client measurements.
- Add a small Cargo binary, provisionally `crates/flanders-bevy`. Render the same terrain heights and castle geometry using `game-core` directly. Load one known snapshot and one generated Crown city. Add orbit, zoom and pan. Verify matching state hashes before and after headless replay of the siege.
- Run the same scenes on a discrete GPU and integrated graphics. Record frame-time median, 95th and 99th percentiles, CPU frame and render-submission time, GPU time where available, simulation tick time, peak RAM and VRAM, startup to input, and the first visit to the Royal March. Include terrain edits and pan-to-new-area stalls.

### 2. Establish the material and performance target

- Create a representative northern European castle set with stone blocks and distinct mortar, aged oak, roof tiles, ironwork, plaster, and wet soil. Inspect it at ordinary play distance and close up, in sun, overcast light and rain. Review side-by-side captures at matched camera positions before expanding production.
- Use Bevy's physically based `StandardMaterial` for buildings and props. Author base-color and normal maps, with packed occlusion, roughness and metallic maps as appropriate. Reuse materials and consistent texel density across modules. Keep source textures editable and version asset licenses. Bake mipmaps, compare GPU-compressed variants on target devices, and validate normal-map color space and tangent data. [Bevy StandardMaterial](https://docs.rs/bevy/latest/bevy/prelude/struct.StandardMaterial.html) · [Bevy asset compression and mipmaps](https://bevy.org/news/bevy-0-20/)
- Blend grass, dirt, rock and mud over terrain chunks with a custom material if needed. Use terrain height, slope and the existing paint masks for material placement. Add wetness and snow as material parameters or masks. Compare texture arrays or reusable atlases for repeated surfaces. Check tiling, texture seams, shimmer, wall flicker, water edges and visibility at map zoom. [Bevy array texture example](https://bevy.org/examples/shaders/array-texture/)
- Share mesh and material handles, instance repeated buildings and props, split large surfaces into cullable chunks, and update geometry when its source changes. Use distance-based detail for foliage, crowds, walls and shadows, then profile the royal siege before adding custom render passes or GPU-driven systems. [Bevy automatic instancing](https://bevy.org/examples/shaders/automatic-instancing/)
- Treat a 30% reduction in 95th-percentile frame time in the city and siege at matched quality as a provisional prototype goal. Set the release minimum on integrated graphics and the frame budget on discrete graphics after the baseline. Compare the higher texture preset separately and record its VRAM and frame costs. Keep tick timing and state hashes in the report so a faster renderer cannot hide simulation drift.

### 3. Make the native game playable

- Wire up a full offline campaign through the Rust command path. Cover building, roads, walls, gate controls, army selection, marching, battles and the Crown siege. Use the existing replay histories to compare state hashes at checkpoints. Port session logic that currently lives in the page, including computer rivals and feudal obligations. Keep commands and their effects testable in a headless native process.
- Implement native menus, setup, minimap, tutorial and glossary, audio and input rebinding. Build the Crown castle editor on the same JSON layout and Rust preview generator. Commit and publish edited layouts with the existing fingerprint and siege-anchor rules.
- Store native saves in per-user application data with atomic replacement, recoverable autosaves and validated checkpoints. Import existing `flanders-backup` files through the native file picker and validate their signed histories. Browser exports cover identities and village histories. Mid-siege royal checkpoints live separately, so prove an explicit transfer path before advertising mid-siege migration. [Browser backup format](../web/src/backup.ts) · [Crown layout format](../CROWN-EDITOR.md)

### 4. Restore multiplayer and ship

- Port the signed command protocol, validation, replay, reconnect and version checks. Pick a native transport after comparing same-machine, LAN and internet tests. The browser's Trystero setup currently combines Nostr discovery with WebRTC data channels. Keep transport behind an interface so discovery and relay decisions can be tested independently. Native-to-native play and imported saves are the release requirements. Treat cross-play with the web client as a separate compatibility decision. [Flanders multiplayer design](../MULTIPLAYER.md)
- Verify two native peers can play, reconnect, restart, and exchange homage and siege commands with matching state hashes. Check wire compatibility across supported operating systems and architectures. Cover save recovery, offline launch with packaged assets, input and display settings, and install and update flows.
- Package a standalone build. Approve the release once save and replay parity, multiplayer, measured frame-time improvement, and the signed-off material set pass on the target hardware.
