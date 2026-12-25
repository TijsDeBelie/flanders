# Flanders browser and native parity audit

The native game at `a3ef9cb` (PR #171, tag `v0.2.1-rc.3`) still has gaps against the browser game. Both clients use the same Rust simulation and building catalogue, with different campaign defaults. A new native village uses timed construction and current ration rules from the start. The browser village builds immediately and begins with legacy ration rules, then switches on the first reserve command. The remaining gaps include player-facing controls, some in-game actions, saved-world workflows, and browser multiplayer and replay features. The audited baseline is the `web/` client at the same commit.

## Feature inventory

| Area | Native coverage and remaining differences | Main source paths |
| --- | --- | --- |
| Village and economy | The native ledger has housing and health, workforce assignment and filters, production chains and rates, stock reserves, markets, winter supplies, the chronicle, and a villager list with camera follow. Native worker rows use buttons for staffing and camera speed uses stepped controls. | `web/src/ui/ui.ts`, `crates/flanders-bevy/src/{village_report,ledger,market,steward}.rs` |
| Construction and land | The shared catalogue feeds the native build menu. Native has search, tier upgrades, design options, placement previews, shaped construction, roads, planting, levelling, paint, repair, demolition, and ruin rebuilding. The browser also has connected-wall selection, batch wall upgrades, the wall design brush, road-stretch and kingdom-wide resurfacing, and manual drawbridge controls. Native has individual upgrade and design actions. Drawbridge commands are supported in order replay. | `web/src/{main,multiselect,wallbrush,roadtool}.ts`, `crates/flanders-bevy/src/{construction,pen,selected,session}.rs` |
| Exploration and map | Minimap navigation, the enlarged map, reach and deposit overlays, wild places, and a separate Neighbours panel are available. The native enlarged map is centered on the current village, with less regional navigation than the browser map. | `web/src/{main,ui/minimap,pve}.ts`, `crates/flanders-bevy/src/{minimap,map_layers,neighbours_menu,session}.rs` |
| Field armies and battles | Native has training, recruitment, research, rally points, muster, halt, recall, split, merge, field march, and battle command controls. Select an army by its banner or with Tab, then **Shift-click the ground** to march. For a company during battle, **right-click** to march or attack and **right-drag** to form a line. Browser drag-box selection of field armies and battle companies, group march preserving existing spacing, and the general right-click action menu are missing. The browser raid banner also offers a bribe button. The native replay engine can apply that action, but the live battle controls expose no corresponding button. | `web/src/{main,companyui,bribe}.ts`, `crates/flanders-bevy/src/{army_menu,companies,session,battle_controls,orders}.rs` |
| Campaign, diplomacy and feudal play | AI neighbours grow, trade, send errands, and raid. Native provides diplomacy, Crown demands, the staged realm guide, and a royal siege with ransom or crown outcomes. Browser manor, bishop and fief panels expose a broader set of actions than the native Realm pane. Full late-campaign and multiplayer-feudal parity is open. | `web/src/{main,manor,pve,ui/ui}.ts`, `crates/flanders-bevy/src/{campaign,neighbours_menu,realm_guide,royal_siege}.rs` |
| Saving and migration | Native provides autosave, manual save, restart and one archived village restore. `--import-backup` reads signed browser backup history. The start menu has no browser-style world picker. Native supports separate save paths by command line and has no in-game equivalent to the browser’s backup export and restore UI. | `web/src/{savestore,backup,ui/settingsui,ui/ui}.ts`, `crates/flanders-bevy/src/{intro,main,backup,session,settings}.rs` |
| Replay and spectating | The browser has a playback bar to watch and seek through village history, including a world you are watching. Native has order replay and tracing by command line and replay for peer synchronization. There is no equivalent interactive playback and seeking UI. | `web/src/{main,replay,replayui}.ts`, `crates/flanders-bevy/src/{main,orders,peer}.rs` |
| Multiplayer | The browser discovers worlds with WebRTC and Nostr, shares join links, and synchronizes live village state. Native iroh invitations join a room whose players are neighbours: each sends its village as snapshots, and goods, soldiers and treaties as numbered deeds. The native CLI can transfer and validate signed order histories between peers. Browser join links and browser/native cross-play are open. | `web/src/net/{p2p,room,sync}.ts`, `crates/flanders-bevy/src/{together,net,peer}.rs` |
| Help and controls | Native has a goals checklist, first-five-days lessons, the searchable glossary, and staged feudal chapters. The browser offers per-action key rebinding and a reset-keys control. Native has a fixed key table. Some gestures and defaults differ, notably field army movement. | `web/src/{keys,tutorial,ui/ui}.ts`, `crates/flanders-bevy/src/{goals,help,realm_guide,settings,session}.rs` |
| Presentation, camera and performance | Native has graphics presets, render scale, photo mode, lighting, seasons, sound, villagers, wildlife, and frame-time diagnostics. Browser settings include automatic render resolution, separate effect toggles, path overlays, raid camera/pause options, and a novelty animal-eyes toggle. Native has a different combination of adjustable settings. The browser’s automatic component cost profiler has no matching in-game diagnostic. Visual quality and laptop performance require their own sign-off. | `web/src/{main,perf,photo,ui/settingsui}.ts`, `crates/flanders-bevy/src/{camera,graphics,settings,perf,photo,atmosphere,audio,wildlife}.rs` |
| Testing, editor and integration | Native has showcase and character lineups, stock and troop tools, raids, levelling and repair controls. Browser Model Village and the all-tiers Test Hall have no equivalent buttons in native settings. Native has a Crown layout editor via `--edit-castle`. The browser live-game automation bridge has no native entry point. | `web/src/{modelvillage,modelrunner,crown-editor,agent,ui/ui}.ts`, `crates/flanders-bevy/src/{castle_editor,settings,showcase}.rs` |

PWA installation and offline caching, browser storage, and browser touch gestures belong to the browser client. Their desktop equivalents are a packaged application, local saves, and desktop input. The separate visual-quality plan governs the native art and renderer.

## Implementation phases

- [x] Add manual drawbridge controls and raid payments, including their journal and peer replay commands.
- [x] Add road-stretch and kingdom-wide resurfacing and design controls.
- [x] Add connected-wall upgrades, stone conversion, garrisons, and the wall design brush.
- [x] Add connected-wall selection highlighting and undo for reversible wall design strokes.
- [x] Add field army and battle company box selection and right-click group march with spacing.
- [x] Add right-click actions for buildings, ruins, and terrain.
- [x] Add persistent keyboard rebinding, reset keys, and keyboard turn, tilt, and zoom.
- [x] Add clickable raid warnings, raid camera and pause preferences, and Classic rules for new villages.
- [x] Add the walking-path debug overlay and optional adaptive render scale.
- [x] Add a read-only building Test Hall for browsing the base models at every tier.
- [x] Add the concentric Model Village testing layout and confirmation prompt.
- [x] Add a realm-wide map with army and deposit markers, a village view, and shortcuts from settlement markers to diplomacy and the siege chapter.
- [x] Add fixed 30 and 60 fps limits, alongside screen rate and unlimited, and account for the selected limit when adjusting resolution.
- [x] Add the World switches: trees, smoke, villagers, googly eyes on wildlife, and miniature blur.
- [x] Show field armies as the browser does: camp, marching column, banner, dotted route, destination flag, and the note under the pointer.
- [x] Add the start menu with new game, load, play together and graphics quality.
- [x] Let the camera, the pointer, walls, roads and bridges go on over the far ground, 1,700 m from the village on every side. They stopped at 480 m, so the outer rings of a siege and armies far afield could not be seen.
- [ ] Draw the detailed ground around the camera, as the browser does. Beyond 480 m from the village the ground is coarse and has no grass, and the view ends at 1,700 m.
- [ ] Add the per-component profiler. The Test Hall still needs the browser's design combinations and roof palette previews.
- [x] Add multiple save slots, native backup export and graphical import for native snapshots and compatible browser backups.
- [x] Add opt-in native replay recording and a read-only viewer with playback and seeking.
- [x] Import signed browser backup history into the native replay viewer.
- [x] Show the villages of the other players of a room in the player's own world, and let them visit, trade, make treaties, fight, help each other and talk.
- [x] Expose manorial dues, bishop decisions, and building and upgrading fief holdings.
- [x] Muster a service army from a lord's summons, preserve its march through a save, and return the surviving soldiers after their term.
- [x] Order peace between a pair of the player's AI vassals when they are at war. The two orders travel by herald and each peace takes effect on arrival.
- [x] Show the AI neighbours and the royal city in the player's own world, where the camera can fly to them. This replaces the read-only snapshot in a separate window.
- [x] Compare every browser feature with the native game again (2026-12-24, branch `claude/browser-parity`): wall fittings, garrisons, roadside things, tunnel portals, battle remains, worn paths, the arrow to raiders, right-click orders for armies, the neighbours' opinions and flags, help between allies, the battle's closing line and the release notes were added. [The parity list](NATIVE-PARITY.md) has the result and what is still open.
- [x] Go over the browser code a second time (2026-12-24): turning mill wheels and sails, castle doors, shore fitting, the soldiers' movements in a fight, bridges of an army, camera shake, the name over a followed villager, resting while paused, and sounds. Siege works, rafts and bridges got the wood and stone textures.
- [x] Go over the browser code a third time (2026-12-24), by function: each of the 383 core functions the browser calls, each page's sentences and each hint was looked up in the native game. Added: ground tools and painted ground, the new-player guide, mist, armies of other villages, see-through previews of whole pen strokes, zoom towards the pointer, the full Crown page and the tallies of the kingdom's roads.
- [ ] Add browser multiplayer interoperability and the live automation bridge.
- [ ] Recheck fresh campaign defaults, migration and the complete feature matrix.

## Runtime checks

- Browser unit suite passed 84 test files. The four browser WebAssembly scenario test files also passed. Native suite passed 121 tests, and both normally ignored long scenarios passed when run separately. Those scenarios cover a raid by AI neighbours and an army storming the first ring of the royal city.
- Compiled fresh browser WebAssembly and restored the same native snapshots in both runtimes. The normal village matched through tick 1,200. The 1,780-building royal siege also matched after 1,200 additional ticks using the royal city simulation step.
- Checked actual starting rules by creating a normal native campaign and using the browser’s new-village constructor at the same site and seed. The native house required 116 builder-seconds and the newer ration rules were active. The browser house required zero builder-seconds and the legacy ration rules were active. Matching saved-world tests use the rules stored in each snapshot.
- Replayed a march order for a 12-soldier army in the native executable and in WebAssembly. Both moved the army to the destination and produced the same tick-120 state hash. This exercises the simulation and native order replay. The native click binding was verified in source.
- Imported a synthetic signed version-1 browser backup through the native executable and advanced it to the saved tick. This covers the supported import path. Migration of a long-running player save remains unverified.
- Opened the native realm map on Linux, selected a neighbouring village and the Royal city, and confirmed that both buttons opened their corresponding panels. Switched to the local Village map from the same overlay.
- Loaded a saved 30 fps setting and selected 60 fps in the native Display panel. The new value was written to the profile. The native update-loop tests exercise both target intervals. GPU performance on a Windows laptop remains unverified.
- Tested a feudal service army from the summons through save and reload, marching, arrival, and return after its term. Tested that arbitration queues both orders together and that both vassals observe peace when their heralds arrive.

| Scenario | Tick | Matching state hash |
| --- | ---: | ---: |
| Village, restored | 0 | `2798251477531450309` |
| Village | 120 | `6929901383935190363` |
| Village | 1,200 | `16484548625043048269` |
| Royal siege, restored | 8 | `7879123610940903515` |
| Royal siege | 128 | `13304345295359576767` |
| Royal siege | 1,208 | `4424014740810611093` |
| Village with army march | 120 | `13242149826775789046` |

This audit combined source inspection of both clients, existing tests, and targeted Linux runtime checks. Windows UI coverage, GPU presets on physical hardware, and late-campaign online combinations remain open. The inventory records the prerelease baseline. The implementation checklist tracks follow-up work on PR #171.
