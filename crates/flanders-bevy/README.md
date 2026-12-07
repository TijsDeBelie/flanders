# Flanders native viewer

This is the first native Bevy milestone. It reads `game-core` directly and opens a desktop window. The viewer can generate the Royal City or a village, show a fixed siege fixture, or open a Rust world snapshot. It uses the actual terrain heights, wall runs, gate openings and battle positions. It can load a reusable building library or show simple fallback meshes.

Build with Rust 1.97.1 or later. A graphical run needs a desktop window server and a graphics driver supported by Bevy. The initial Linux feature uses X11, including XWayland.

```sh
cargo run -p flanders-bevy --release
cargo run -p flanders-bevy --release -- --siege
cargo run -p flanders-bevy --release -- --snapshot path/to/world.snapshot
cargo run -p flanders-bevy --release -- --inspect --siege
cargo run -p flanders-bevy --release -- --village 0 --live
```

Hold the right mouse button to orbit. Use the wheel to zoom and WASD or a middle-button drag to pan. `--inspect` works without a window or GPU and prints the state hash, building count and CPU time for world loading and scene extraction.

Use `--snapshot path/to/world.snapshot --advance 1 --inspect` to check a single simulation tick. After building both Rust targets, run `node web/tools/bevy-replay.mjs target/release/flanders-bevy siege.snapshot 64` to compare each tick and report the first divergent state section. The siege generated with the `flanders` world seed and restored at tick 8 matches through tick 200 after aligning a wall-detour angle with the browser. The seed 1337 siege still diverges in the battle at tick 70.

Use `--orders path/to/orders.json --advance 64` with a village snapshot to replay local commands before opening the window or writing a new snapshot. The file is a JSON array of decoded commands with the browser's `op`, `tick`, and `n` fields. Ticks are absolute and sequence numbers must increase. Commands scheduled for the last requested tick are applied before writing the snapshot. Building, road, terrain, training, army, and feudal orders listed in `src/orders.rs` are supported. Add the same file as the fourth argument to `bevy-replay.mjs` to compare the command history against the browser reducer. The prototype uses trusted fixture files. Signed backup import and multiplayer replay are still in development.

For interactive testing, run `cargo run -p flanders-bevy --release -- --live --siege --save siege.snapshot`. Live mode starts paused. Use Space to play at the browser game's 0.5 ticks per second or pause, and N to advance one tick while paused. Ctrl+S writes the current Rust snapshot to the path supplied with `--save`. Open it again with `--live --snapshot siege.snapshot`. This mode animates troop markers over the scene. Building damage, terrain changes, army commands and the offline campaign still need presentation and interaction work.

Open a Crown editor draft with `--layout path/to/royal_castle_layout.json`. This uses the same validated preview generator as the browser editor and takes `--siege` to test the draft's siege anchors. To publish a layout for future games, follow the [Crown editor instructions](../../docs/CROWN-EDITOR.md).

Pass `--benchmark 300` with a fixed seed or snapshot to measure a repeatable camera arc. The viewer waits for the reference asset, warms up for 60 frames, reports the 50th, 95th and 99th percentile frame times, and exits. Add `--capture native-royal-siege.png` to capture the last camera pose. `--warmup` sets the number of frames discarded before sampling. Run comparison benchmarks on the same physical GPU at matching quality and resolution.

## Browser baseline

Use the browser world's numeric seed for the shared fixture so the surroundings are generated from the same world. The baseline tool uses the same window size and camera arc in dry midday conditions and saves a screenshot and a JSON frame report. It needs Node.js, Playwright and the running web development server. `--software` on the native side and `FLANDERS_SOFTWARE=1` on the browser side disable shadow maps and use coarser terrain for software GPU smoke tests.

```sh
seed=$(node --input-type=module -e 'import { hashSeed } from "./web/src/worldname.ts"; console.log(hashSeed("flanders").toString())')
cargo run -p flanders-bevy --release -- --seed "$seed" --siege --inspect --write-snapshot flanders-siege.snapshot
node web/tools/bevy-baseline.mjs flanders flanders-siege.snapshot baseline http://localhost:5173/ 120
cargo run -p flanders-bevy --release -- --snapshot flanders-siege.snapshot --benchmark 120 --capture native-royal-siege.png
```

Export the visual reference from the same snapshot before running the native benchmark. A fallback-mesh run and a full browser rendering are different workloads. Software GPU timings establish that the harness works and leave the hardware performance target open.

## Compare the existing artwork

The art exporter is a development tool. It uses the browser game's own building models, wall graph, road geometry, bridges and painted material maps. Bevy loads the resulting glTF file natively.

1. Save a fixed input with `cargo run -p flanders-bevy --release -- --siege --inspect --write-snapshot royal-siege.snapshot`.
2. Run the existing web dev server and open `/tools/bevy-reference.html`. Select that snapshot and export the glTF file. The file name identifies the exact source snapshot bytes.
3. Put the downloaded file in `assets/` at the repository root, or set `FLANDERS_ASSETS` to an asset directory. Run the viewer with `--snapshot royal-siege.snapshot`. It loads the matching glTF automatically. Pass `--reference filename.glb` to pick a specific asset under that directory.

Reference scenes carry the original building geometry, material maps, and a frozen frame of the browser's soldiers and siege equipment. The native terrain uses the browser's grid spacing, terrain palette, fog distance and seeded detail texture. The sea and natural rivers use depth shading with ripples. Tidal movement, the moat material, day and night lighting, weather, and the models and animations for live units still need native parity work. Road transitions in the export use the nearest existing paving texture. The art export is a comparison fixture and can be large.

To use the original building art on any snapshot or new world, choose **Reusable building models** on the exporter page. Put `flanders-models.glb` in the same asset directory. A portable build can place its `assets` directory beside the executable and launch from any working directory. When there is no snapshot-matched reference scene, Bevy positions the library's building templates from the loaded Rust world. Live mode uses the library too. It contains every base building model and additional variants for the snapshot used during export. Native wall runs, gate and bridge models, terrain-fitted accessories, missing upgrades and per-building animation still need work. The native app reads the GLB directly from disk. Automated packaging and performance comparisons on real GPUs remain open.

Use the same snapshot for reference comparisons across targets. On the prototype's initial check, independently generating a Royal City from the same seed in x86-64 Rust and the browser Wasm build produced different hashes despite having the same building count. Matching replay and generation hashes across supported native targets remains a release requirement. The viewer's native siege snapshot round-trips with the same hash.
