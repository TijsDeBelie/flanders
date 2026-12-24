# Flanders native viewer

Flanders reads `game-core` directly and opens a native desktop window. Launching with no arguments or with `--play` opens the local village and resumes its checkpoint from the platform's user data directory. It checkpoints on a clean window close. Use `--play --save PATH` for another local village file. The reference modes can generate the Royal City, show a fixed siege fixture, or open a Rust world snapshot.

Build with Rust 1.97.1 or later. A graphical run needs a desktop window server and a graphics driver supported by Bevy. The initial Linux feature uses X11, including XWayland. Building on Linux also needs the ALSA development headers (`libasound2-dev` on Debian and Ubuntu) for sound.

```sh
cargo run -p flanders-bevy --release
cargo run -p flanders-bevy --release -- --siege
cargo run -p flanders-bevy --release -- --snapshot path/to/world.snapshot
cargo run -p flanders-bevy --release -- --inspect --siege
cargo run -p flanders-bevy --release -- --village 0 --live
```

Hold the right mouse button to orbit, including down to a street-level view. Use the wheel to zoom and WASD or a middle-button drag to pan. `--inspect` works without a window or GPU and prints the state hash, building count and CPU time for world loading and scene extraction.

## Sound and goals

Sound is synthesised at start-up in the same way as the browser: no audio files are shipped. Building, upgrading, demolishing, good and bad news, button presses, battle horns and clashes, and fires each have a sound. Wind, water, rain, the village hum and fire play as beds whose volume follows the camera. Voices, carts, the smithy, woodcutting, stone dressing, birds, crickets and owls come and go with what stands near the point the camera looks at. Press F11 to mute and Alt+[ or Alt+] to change the volume. These settings are saved in the platform's user settings directory. `--mute` starts silent without changing the saved setting.

The next three goals of the browser's checklist appear at the top right of a live village. Press O to hide or show them.

## Graphics quality

Press F10 to cycle **Low**, **Medium**, **High** and **Ultra**, or start with `--graphics low|medium|high|ultra`. The choice is saved in `native-graphics.json` beside the other native settings. A new install starts on High. `--software` always uses Low.

- **Low** uses 4× MSAA, a 60 m grass radius and the smallest terrain, forest and particle budgets. The sun casts no shadows.
- **Medium** uses 1K photo textures, 1024-pixel shadow maps, a 115 m grass radius, denser terrain and forest detail, a second water ripple layer, and CAS sharpening.
- **High** adds ambient occlusion, contact shadows, bloom, SMAA, adaptive exposure, water reflections and 2048-pixel cascades that follow the zoom.
- **Ultra** uses 4096-pixel soft shadows, higher-quality ambient occlusion, TAA, volumetric light and wider scenery budgets. Photo mode provides optional depth of field.

The camera eases toward each pan, zoom, orbit and minimap jump instead of stepping. Pass `--no-camera-smoothing` to turn this off. `--zoom DISTANCE` sets the starting camera distance, for example for close-up benchmark captures.

Run the fixed look-development shots with the packaged assets and a display. The tool records matched village, street, river, siege, night, snow and battle screenshots and p50/p95/p99 frame times at all four presets.

```sh
FLANDERS_ASSETS=/path/to/assets node crates/flanders-bevy/tools/lookdev.mjs /path/to/flanders-bevy /path/to/new-output
```

Run both builds with the same assets, display and renderer. Pass shot names after the output directory to rerun selected views. Use `--resume` with the original executable and output directory to finish an interrupted run. Software-rendered frame times are useful for smoke testing the capture path. Use a target GPU to qualify performance.

Terrain cells now fold along whichever diagonal follows the slope, so river banks and cuttings follow their contour instead of a sawtooth. Picking and ground height use the same triangles.

Medium through Ultra subdivide nearby terrain to 1.25, 0.625 and roughly 0.31 m respectively. The extra relief fades as the camera moves away. Water and shoreline wetness share a distance field rebuilt after changes to the land or channels. High and Ultra refract the opaque scene through water and draw wakes around vessels and bridge supports.

The portable package includes Poly Haven ground scenery. To install it into a local asset directory, run `node web/tools/bevy-scatter.mjs ASSET_DIRECTORY` from the repository root. Older asset packs continue to use simple native scatter meshes.

Medium through Ultra use the native tree pack when installed. It contains scan-derived fir and pine plus original oak, beech, birch and willow, with three mesh detail levels, bare winter broadleaves and baked octahedral impostors. Run `node web/tools/bevy-vegetation.mjs ASSET_DIRECTORY` with Blender on the path to rebuild the pack. Re-export the reusable building library to get native farm and garden beds that follow the seasons.

The native building kit is packaged beside `flanders-models.glb` as `flanders-buildings.glb`. Medium starts with the reduced kit. High and Ultra use denser masonry, timber and roofs up close. A building keeps its native design at every distance: the camera-facing pictures that `web/tools/bevy-building-impostor.ts` bakes into the pack are no longer drawn, because they have the browser's painted textures and turned pale or dark beside the photo textures.

All buildings share one material per surface. What sets one apart (shade, age, damage, lit windows) travels in its mesh tag, see `BuildingShell::tag`. Do not give each building materials of its own: the renderer prepares a draw group per material, and that took half of each frame. To rebuild the kit, bake the parts with `blender --background --python web/tools/bake-building-kit.py -- /tmp/building-parts.glb`, then run `node web/tools/bevy-assets.mjs ASSET_DIRECTORY http://127.0.0.1:5173/ --kit /tmp/building-parts.glb` with the web development server running. The texture downloader accepts a separate building map size through `node web/tools/bevy-textures.mjs ASSET_DIRECTORY 2k 4k`.

New native campaigns assign builders to construction sites and tier upgrades. The Selected page shows progress, assigned builders and the estimated time remaining. Cancelling a site returns its materials. Each campaign records its construction rules in its save.

The `people` asset folder contains three LODs for the character and livestock rigs, animation clips and a vertex animation atlas for distant people. To rebuild both files, run `blender --background --python-exit-code 1 --python web/tools/bake-people.py -- ASSET_DIRECTORY/people/people.glb`. Medium uses the skinned models. High and Ultra also fit nearby characters' feet to the terrain.

The local minimap shows explored ground, buildings, neutral sites, field armies and the camera target. Click a spot on the map to move the camera there.

Run `cargo run -p flanders-bevy --release -- --edit-castle royal_castle_layout.json` to open the native Crown castle editor. A missing file starts from the shipped layout. The preview uses the same Rust generator as the game, and **Save layout** writes the draft in the browser editor's format. Use `--layout PATH` to inspect the draft in 3D or follow the publishing steps to use it in new games. [Publishing a Crown layout](../../docs/CROWN-EDITOR.md#publishing-a-layout)

Click **?** or press F1 to open the glossary. Type a medieval term, use Up and Down to browse results, and press Esc to return to the game. The browser and desktop use the same definitions and search aliases.

In a live village, open **Realm** with G. The manor, Crown, homage, fiefs and Church, and royal siege chapters open over the first five game days. **Unlock all feudal chapters** applies immediately and is saved in the platform's user settings directory. In the Crown chapter, answer demands for tribute, service, an aid or a royal visit, send outstanding tribute, and buy a licence to crenellate. The manor controls and Sunday truce also use the original simulation. The Homage chapter points to the Neighbours panel, where the feudal letters are sent. The Siege chapter shows the war with the Crown and its controls.

Use `--snapshot path/to/world.snapshot --advance 1 --inspect` to check a single simulation tick. After building both Rust targets, run `node web/tools/bevy-replay.mjs target/release/flanders-bevy siege.snapshot 192` to compare each tick and report the first divergent state section. The `flanders` and seed 1337 sieges restored at tick 8 match at every checkpoint through tick 200. Native Crown city generation also matches the Wasm build for seeds 1, 1337 and 24718116680949. These checks cover Linux x86-64 and Wasm on shared fixtures.

Use `--orders path/to/orders.json --advance 64` with a village snapshot to replay local commands before opening the window or writing a new snapshot. The file is a JSON array of decoded commands with the browser's `op`, `tick`, and `n` fields. Ticks are absolute and sequence numbers must increase. Commands scheduled for the last requested tick are applied before writing the snapshot. Add the same trusted fixture file as the fourth argument to `bevy-replay.mjs` to compare the command history against the browser reducer.

Start a live village with `--record-orders session.jsonl` to record the commands you issue in the native window. Keep the starting snapshot and that journal together. Both replay tools and the native peer sender accept the journal directly, with one JSON order per line.

Open a current browser export with `--import-backup path/to/flanders-backup.json`. If it contains more than one village, supply the matching storage key with `--backup-key`. The importer checks the Ed25519 identity and the exact signed command bytes, plays the history to the saved tick, and can write the reconstructed world with `--write-snapshot`. This restores the village. Signing key migration, separate Crown siege checkpoints, and networked play are still in development.

For interactive testing, run `cargo run -p flanders-bevy --release -- --live --siege --save siege.snapshot`. Live mode starts paused. Use Space to play at the browser game's 0.5 ticks per second or pause, and N to advance one tick while paused. Ctrl+S writes the current Rust snapshot to the path supplied with `--save`. Open it again with `--live --snapshot siege.snapshot`.

With `--save` set, the session also checkpoints every 30 game ticks. Disk writes run in the background. The previous valid save is kept beside the current one with a `.previous` suffix, and the loader uses it when the current save is missing or invalid.

In a live village, click **Build** or press B for building categories and prices from the original catalog. The stock strip shows the day, population and common resources. The 1–4 shortcuts select a house, farm, storehouse or well. Click the ground to build, use R to turn the selection, and press Esc to clear it. The game checks the original placement rules and refreshes the terrain tiles under the foundation. The developer viewer’s title shows the selected building and the outcome. With the placement tool cleared, click a building to inspect its condition and upgrade or repair it. Wall runs and roads update as you build. Inspect a stone gatehouse to open or close its doors. The browser's wall and road artwork, drag tools, terrain tools, and the complete offline campaign still need native work.

Open **Build**, then **Land**, to paint, erase, level ground or plant trees. Use the bracket keys to resize the brush and press Esc to put it away. When levelling, Page Up and Page Down set the target height, and Home restores automatic levelling to the surrounding land. Saplings cost one wood apiece and take a day and a half to grow.

Place moat pieces from **Defence** and river pieces from **Land**. Click for one piece, or drag to lay a line of moat, river, wall or fence pieces. Hold Alt to draw at any angle. Press R to adjust the width of a moat. Connected moats share a water level and carved rivers can descend with the land. Water follows the terrain when the excavation or its banks change.

Choose **Bridge** under **Defence** and click near water to find a crossing. The span determines the cost. Select the deck to upgrade the bridge.

Roads use terrain-following ribbons with the browser's four surfaces, faded verges, and gradual paving transitions. The native icon and road textures are embedded. The scripts `web/tools/bevy-icons.mjs` and `web/tools/bevy-road-textures.mjs` regenerate them from the browser game.

Select a workplace to adjust or pause its staffing, or return it to automatic allocation. The inspector also shows field fertility and crop rotation, and lets you switch a smokehouse between fish and meat.

When the village asks for a decision, the panel shows its deadline and the same options as the browser. The reeve's proposed focus includes its cost and effect. Royal demands appear in the Crown chapter of the Realm panel.

Open **Army** with M to queue or cancel recruitment, muster the standing troops, select a field army, and recall or halt it. Close the panel and Shift-click the ground to set a destination for the selected army. Field armies use the original unit meshes in a simplified formation. The full formation and battle controls and siege effects remain in development.

Two computer lords grow their own villages beside yours, as in the browser's single-player game. They build, trade, send envoys, offer pacts and raid you when they are strong enough. Their villages are saved next to the checkpoint as `<save>.rivals`. Open **Neighbours** with P to see each lord's road length, buildings, people, soldiers, relations and treaties. From that panel, send an envoy, offer a trade pact, peace or an alliance, propose a marriage, defy them or declare war. Caravans can sell goods or carry them as gifts. Once you are at war, select a field army in the Army panel and choose **Attack with selected army**. The army halts outside their border and then assaults the village. Messages appear as notices and in the chronicle (C). Pass `--no-rivals` to play alone.

The Neighbours panel also carries the feudal letters with the selected lord: offering or accepting homage, summons, scutage, aid, relief, titles, fiefs, dowries and hostages. They open with the Homage chapter, or earlier when a letter waits for an answer. The royal city steps beside your village. In the Realm panel's Siege chapter, select a field army and choose **March the selected army on the royal city**; the first press warns that it is rebellion. Armies storm the city ring by ring. When the keep falls, choose a ransom or the crown. The same chapter pays off the Crown's punitive army.

During a live battle, F2 selects all troops and F3–F6 select infantry, archers, cavalry or engines. Press H, J, V or L to choose hold, focus attack, fall back or flank, then click the battlefield. F7 and F8 set the aggressive or defensive stance, and F9 clears orders. A village controls its defenders and a Royal City siege controls its attackers. Arrows, crossbow bolts and stones follow the browser's flight timings. Company-level controls, projectile trails and impact effects remain open.

Open a Crown editor draft with `--layout path/to/royal_castle_layout.json`. This uses the same validated preview generator as the browser editor and takes `--siege` to test the draft's siege anchors. To publish a layout for future games, follow the [Crown editor instructions](../../docs/CROWN-EDITOR.md).

Pass `--benchmark 300` with a fixed seed or snapshot to measure a repeatable camera arc. The viewer waits for the reference asset, warms up for 60 frames, reports the 50th, 95th and 99th percentile frame times, and exits. Add `--capture native-royal-siege.png` to capture the last camera pose. `--warmup` sets the number of frames discarded before sampling. Run comparison benchmarks on the same physical GPU at matching quality and resolution.

The game opens on its title screen, without a village behind it: the art and the last played village are made ready meanwhile, and a choice shows the loading screen until the village is complete. `--skip-start-screen` starts on the loading screen; the options that load, capture or measure a village go straight to it. `--title-script "1 shot title.png; 2 press load; 3 shot load.png; 4 quit"` goes through the title by itself and photographs it (`ready` and `ready+2` wait for the village). For a picture of the interface, `--panel NAME` opens a page, `--ghost KIND` holds a building for placing, and `--pointer X Y` holds the pointer at that spot, in hundredths of the window, so a note under the pointer shows in the capture.

Add `--live` when capturing a snapshot's season and time of day. The session starts paused so the snapshot tick stays fixed during the camera arc. Cloud shadows drift on elapsed time, as in the browser.

## Browser baseline

Use the browser world's numeric seed for the shared fixture so the surroundings are generated from the same world. The baseline tool uses the same window size and camera arc in dry midday conditions and saves a screenshot and a JSON frame report. It needs Node.js, Playwright and the running web development server. `--software` on the native side and `FLANDERS_SOFTWARE=1` on the browser side disable shadow maps and use coarser terrain for software GPU smoke tests.

```sh
seed=$(node --input-type=module -e 'import { hashSeed } from "./web/src/worldname.ts"; console.log(hashSeed("flanders").toString())')
cargo run -p flanders-bevy --release -- --seed "$seed" --siege --inspect --write-snapshot flanders-siege.snapshot
node web/tools/bevy-baseline.mjs flanders flanders-siege.snapshot baseline http://localhost:5173/ 120
cargo run -p flanders-bevy --release -- --snapshot flanders-siege.snapshot --benchmark 120 --capture native-royal-siege.png
```

Export the visual reference from the same snapshot and install the model library for the original trees before running the native benchmark. A fallback-mesh run and a full browser rendering are different workloads. Software GPU timings establish that the harness works and leave the hardware performance target open.

## Compare the existing artwork

Live play requires the original building and tree library. Set `FLANDERS_ASSETS` to an exported asset directory, or launch the standalone package with its adjacent `assets` directory. The `--placeholder-art` flag is for inspecting geometry without the library.

Every start compares the installed asset pack with the published one and replaces it when it is older. A download or install that fails leaves the old pack in place. Assets that you baked after the published pack, and a folder that `FLANDERS_ASSETS` points to, are kept: `--update-assets` replaces those too. Set `FLANDERS_NO_ASSET_UPDATE=1` to skip the check, for example while you work on the art. Release and tester builds accept only a pack signed with the update key.

A release or tester build also looks for a newer version of the game at the start. It downloads it in the background, says so on the start screen, and installs it at the next start. A release candidate follows the newest candidate (the rolling `tester` release) and the latest full release. A build from source does not update itself.

On Windows the game opens no command window. Started from a terminal, it prints there. Otherwise it writes a log to `%LOCALAPPDATA%\Flanders\Logs`.

The art exporter is a development tool. It uses the browser game's own building models, wall graph, road geometry, bridges and painted material maps. Bevy loads the resulting glTF file natively.

1. Save a fixed input with `cargo run -p flanders-bevy --release -- --siege --inspect --write-snapshot royal-siege.snapshot`.
2. Run the existing web dev server and open `/tools/bevy-reference.html`. Select that snapshot and export the glTF file. The file name identifies the exact source snapshot bytes.
3. Put the downloaded file in `assets/` at the repository root, or set `FLANDERS_ASSETS` to an asset directory. Run the viewer with `--snapshot royal-siege.snapshot`. It loads the matching glTF automatically. Pass `--reference filename.glb` to pick a specific asset under that directory.

Reference scenes carry the original building geometry, material maps, and a frozen frame of the browser's soldiers and siege equipment. The native terrain uses the browser's grid spacing, terrain palette, fog distance and seeded detail texture. The ground material adds grain and close-up bump lighting, with the bump fading out as the camera moves away. Terrain tiles share their full-resolution edges as the interior detail changes. Distant hills, coast and rivers draw on a coarser grid out to the fog, joined to the detailed ground at every edge vertex. In the native scene, the sea follows the browser's tide and ripple texture, natural rivers meet the tide, and carved moats and channels keep their own water levels. Native grass sways in gusts and tapers toward the edge, with masks for roads and building footprints. Live mode follows the game clock for the sun, moon, stars, rain overcast, autumn tints, snow, and damp surfaces. The sky draws at the far plane, so the terrain and buildings occlude it. The sun and clouds use the browser’s scattering and noise settings, and the stars use its seeded positions and twinkle. Snow collects on upward-facing building and wall surfaces. Drifting cloud shadows cover buildings, roads, terrain, grass, and trees. Native tree tiles update when woods are cleared or regrow. Grime at the foot of buildings and the full set of unit poses and effects remain open. Road transitions in the export use the nearest existing paving texture.

To use the original building art on any snapshot or new world, choose **Reusable building, army and tree models** on the exporter page. Put `flanders-models.glb` in the same asset directory. A portable build can place its `assets` directory beside the executable and launch from any working directory. When there is no snapshot-matched reference scene, Bevy positions the library's building templates from the loaded Rust world. The library contains every base building model and additional variants for the snapshot used during export. It also contains fixed poses for the eight unit types and both sides, which live mode moves and turns with the simulation. The three original tree species are generated from the same world seed on a background thread, then batched into tiles at three levels of detail. Live fortifications use terrain-following wall runs, tiered parapets, posts, spiked fences, and gates generated from the shared wall graph. Re-export the model library to include the browser's wood, stone, and iron textures for these surfaces. Wall accessories, tower interiors, drawbridges, and building and unit animations still need additional work. The native app reads the GLB directly from disk. Installers and performance comparisons on real GPUs remain open.

Stone, clay, iron, and gold deposits follow the browser's placement, depletion, and dormancy rules. Native tiles batch their rocks, ore chips, and worked faces. Terrain edits refit nearby batches. Re-export the model library for lake cogs with standing crews, moored port cogs, and rowboats with seated crews. Lake routes are generated from natural terrain on a background thread. Moored cogs need a berth with hull clearance at low tide. Rowboats follow carved rivers and wide moats, turning back at open ends. All vessels follow the same animation clock and water levels. Deck crews keep their standing poses. Rowers animate between four baked poses.

Building templates keep the original close-up geometry and materials. Connected towers use the browser's tower top over the wall's masonry base, while freestanding towers keep their own lower bodies. The exporter adds lighter versions of detailed meshes for distant views, and Bevy switches between them with a distance buffer to avoid flicker at the boundary. Bevy generates mipmaps for the shared imported textures, filters color in linear light, and uses anisotropic sampling to keep roofs and façades readable at shallow angles. Re-export the library to pick up tower tops and distant models. Older libraries still render at full detail. Compare the same camera arc with and without `--full-building-detail` to measure the geometry change.

On a build machine with Playwright and the web dev server running, export the model library directly into the portable build:

```sh
cargo build --locked --release -p flanders-bevy
node web/tools/bevy-assets.mjs target/release/assets http://127.0.0.1:5173/
```

Distribute the executable together with that `assets` directory. The installed game reads those assets offline. Pass a snapshot as the third script argument to include its building variants.

Build a portable archive from those two files with the packaging script. It includes the SIL Open Font License notices for the browser game's Alegreya Sans, IM Fell English and IM Fell English SC fonts. [Font licenses](fonts/)

```sh
node web/tools/bevy-package.mjs target/release/flanders-bevy target/release/assets/flanders-models.glb flanders-linux.tar.gz
```

For Windows, pass the Windows executable ending in `.exe`; the launcher `flanders.exe` must sit beside it (`cargo build -p flanders-bevy` builds both). Extract the entire `Flanders` folder before starting the game, then open `Flanders.exe`: it starts the game without a command window and keeps its output in `%LOCALAPPDATA%\Flanders\Logs`.

### Windows installer

`Flanders-Setup-x64.exe` installs for the current user (no administrator rights), adds Start menu and optional desktop shortcuts, and can be removed from Windows' app list. Saves and settings are kept. Build it with Inno Setup 6 (`winget install JRSoftware.InnoSetup`); the release workflows do the same:

```powershell
powershell -ExecutionPolicy Bypass -File crates/flanders-bevy/installer/build.ps1
```

It builds the release game, packages it with the assets in `assets/` and writes the installer to `target/installer`.

Use the same snapshot for reference comparisons across targets. Matching replay and generation hashes across supported native targets remains a release requirement. The viewer's native siege snapshot round-trips with the same hash.

## Direct native peer replay

Two native processes can authenticate each other, exchange a signed command history, replay it from an identical village checkpoint, and check the exact resulting state hash. The peer receiver writes the result as a new snapshot. This exercises the transport and deterministic replay. Live village synchronization, diplomacy and discovery remain open.

Create a separate identity for each peer. Exchange the printed public keys and keep the identity files on their own machines. Enter the remote peer's printed public key in each command.

```sh
flanders-bevy --create-peer-key receiver.pkcs8
flanders-bevy --create-peer-key sender.pkcs8
flanders-bevy --peer-receive 127.0.0.1:29142 receiver.pkcs8 "$SENDER_PUBLIC" village.snapshot received.snapshot
flanders-bevy --peer-send 127.0.0.1:29142 sender.pkcs8 "$RECEIVER_PUBLIC" village.snapshot orders.json 64
```

Run the receiver and sender in separate terminals. The example uses loopback. The sender takes decoded native gameplay orders with sequence numbers starting at zero and absolute ticks. The final argument is the number of ticks to replay from the shared checkpoint. The receiver checks the protocol and game rules, uses a fresh challenge for each connection, and verifies the signed history before applying it.
