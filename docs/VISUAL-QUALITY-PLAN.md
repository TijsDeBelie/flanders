# Visual quality plan: a fully detailed native game (Bevy 0.20)

This plan replaces `BEVY-VISUALS-PLAN.md`. Most of that plan is already done: the physical sky, image-based light, volumetric fog, TAA,
photo-scanned textures and BC7 compression. This plan goes further. It reviews everything the game draws, keeps nothing just because it
exists in code today, and sets out how to make the game look as detailed as Bevy allows. Each step scales from Low, which costs the least, up to
Ultra, which uses everything.

**Decisions (2026-12-13).** The native game now goes its own way: the browser game will be deleted once every feature has moved to the native
game, so nothing here needs to be mirrored in the browser. Medium becomes Low plus the cheap native improvements. Buildings take real time to
build (section 9). Large textures and models ship as a release download. Characters and the building kit are built from scratch in Blender.

Four rules hold throughout:

1. **The simulation stays the referee.** `game-core` is deterministic and shared by multiplayer and replays. Everything in this plan is
   presentation, except build time (section 9), which is a rule of the game. Physics, debris, ragdolls and the look of construction are
   drawn from the game state and never feed back into it.
2. **Each preset is a budget, not a switch.** Low runs on integrated graphics and old laptops. Medium is a mainstream GPU at 1080p. High is a
   good GPU at 1440p. Ultra has no budget: it takes every feature at its highest setting. Each feature below states what it does at each preset.
3. **Assets are CC0 or our own.** Poly Haven (textures *and* 3D models) and ambientCG are reachable from this environment. Blender runs here
   headless (`pip install bpy`, 5.3.1), so models can be made, rigged and baked here and committed. Hosts that are blocked here are listed in
   section 14, for you to fetch on your machine.
4. **Every change is checked in a picture.** A fixed set of camera shots is captured at all four presets before and after each change
   (section 13).

## 1. Where the game stands today: an honest review

Captured on 2026-12-13: the showcase village, zoom 45, pitch 32, at each preset (`presets-today.png` in the session). What reads well and what
does not:

| Area | Today | What is wrong with it |
| --- | --- | --- |
| **Buildings** | The browser's procedural low-poly models, exported to one glb (826 materials, 98 of them with normal maps). High and Ultra lay 1K/2K Poly Haven sets over the painted textures. | The geometry is the browser's boxes. Walls are flat slabs with square merlons, roofs have no thickness, there are no window frames, sills, beams, gutters or foundations. Better textures on a box still read as a box. There is one damage state (`damaged` at < 40% hp or burning) and no construction stage: a building appears complete the moment it is placed. |
| **Ground** | A height grid at 2.5 m (`terrain.rs`, 385²), a splat of painted layers, 512² procedural detail. Photo sets on High/Ultra. | From the strategy view the ground is a pale, almost white sand everywhere (Day 1 starts with a quarter of snow cover, `atmosphere::snow(0)`, which bleaches it). There are no rocks, pebbles, mud, puddles or worn paths with depth. 2.5 m triangles are far too coarse at eye level. |
| **Water** | A custom shader (`water.rs`): flat tinted surface, tide, sky colour on High/Ultra. | It is the weakest part of the picture. A flat turquoise sheet with a hard edge at the bank. No depth colour, no refraction, no shoreline foam, no flow on rivers, no real reflections. On High the river showed a visible slab edge beside the bridge. |
| **Trees** | Low-poly crowns from the glb, with rounded normals (`forest.rs`). | "Lollipop" crowns: from close by they are faceted blobs. No wind, no seasons (no autumn, no bare winter trees), and no undergrowth, ferns, bushes or stumps. |
| **Grass** | Up to 9,000 tufts within 115 m (`grass.rs`). | Sparse single tufts on bare ground. The density does not change with the preset. |
| **People** | Rigid articulated mannequins (`figure.rs`): joints turned by a gait, no skin, no faces. Photo cloth on High/Ultra. | They read as coloured pegs. There is no skinned mesh, no blending between animations, no work motions beyond the poses, no carried goods, and death is a pose with no fall. |
| **Lighting** | Low: no shadows. Medium: 1K shadows. High: physical sky, 2K cascades, SSAO, contact shadows, SMAA, bloom. Ultra: 4K PCSS, TAA, volumetric light shafts, depth of field. | A good base. What is missing: no light at night beyond the moon (no lit windows, torches or forges), no reflections on wet or metal surfaces, and no auto exposure. Ultra's depth of field blurs the foreground of the normal game view too strongly (it suits photo mode, not play). |
| **Effects** | CPU-built quad particles (`effects.rs`): fire, smoke, dust, sparks, bucket water. Rain. Snow as a ground tint. | They are few and flat. The smoke has no lighting or volume, there is no falling snow, no leaves, no splashes, no embers drifting from roofs, no mud or blood that stays. |
| **Physics** | None. | Ruins are piles placed at once, felled trees vanish, catapult stones vanish on impact, and the dead do not fall. |
| **Cameras** | An orbit camera (18–1150 m), follow-a-villager, photo mode. | No first-person or ground-level view, and the world is not built to be seen from there. |
| **Presets** | Only lighting, shadows, anti-aliasing and texture size change. | Grass, forest, terrain, water, effects and figures look the same at every preset. Low and Medium are almost identical (Medium only adds 1K shadows). |

## 2. The quality ladder

This is the matrix every section below fills in. A cell left blank means the feature is off.

| Feature | Low | Medium | High | Ultra |
| --- | --- | --- | --- | --- |
| Building geometry | browser models (LOD1) | detailed kit, LOD1–2 | detailed kit, LOD0 near | LOD0 everywhere it is visible; meshlets for dense pieces |
| Texture resolution | painted 256–512 | 1K photo sets | 2K | 4K, plus detail maps |
| Parallax (relief) mapping | | | stone, cobbles, thatch | all masonry and roofs, more steps |
| Decals (moss, grime, cracks, soot, paths) | | a few baked into textures | clustered decals | clustered decals, more of them and denser |
| Terrain mesh near the camera | 2.5 m | 1.25 m | 0.6 m + displacement | 0.3 m + displacement and scatter |
| Ground scatter (rocks, pebbles, sticks, flowers) | | sparse | dense | dense, with real models within 40 m |
| Grass | 4k tufts, 60 m | 9k, 115 m | 40k blades, 160 m, wind | 120k blades, 220 m, wind, interaction |
| Trees | browser crowns | new trees, LOD + impostors | new trees, wind, seasons | + falling leaves, swaying branches near the camera |
| Water | tinted, depth colour | + foam at the shore, flow | + SSR, refraction, waves | + caustics, wetness at the shore, spray |
| Shadows | blob shadows under units | 1K cascades | 2K, contact shadows | 4K PCSS, shadows from point lights |
| Night lights | windows glow (emissive) | + torches as unshadowed lights | + clustered lights | + shadowed lights, light textures |
| AO / reflections | | | SSAO, SSR on water | SSAO High, SSR on water, wet roads and metal |
| Fog / atmosphere | distance fog | + height fog | physical sky, aerial perspective | + volumetric light, fog volumes in valleys and smoke |
| Anti-aliasing | MSAA 4× | MSAA 4× + CAS | SMAA High + CAS | TAA + CAS; DLSS when available |
| Exposure | fixed | fixed | auto exposure | auto exposure |
| Particles | 25% | 50% | 100%, GPU | 200%, GPU, lit and soft |
| People | rigid figures | skinned, 2 LODs | skinned, IK feet, faces | + cloth, ragdolls |
| Physics debris | canned animation | 30 bodies | 150 bodies | 500 bodies, ragdolls |
| Post effects | | | bloom | bloom, motion blur (option), DoF only in photo mode |

**Medium (decided).** Low stays roughly where the browser was. Medium is Low plus the cheap native improvements in the table: 1K photo sets,
1K shadows, the detailed kit at its lower LODs, foam and flow on water, denser grass, skinned people at low detail and CAS sharpening. It no
longer has to match the browser.

## 3. Buildings: geometry, materials, states

The biggest step up in the whole plan. Textures alone cannot fix a box.

**3.1 A native building kit.** Replace the browser's procedural geometry with a native kit, built in Blender (headless `bpy`) as modular parts:

- timber frames with real beams and bevels
- wattle-and-daub panels
- stone courses with irregular blocks
- thatch with visible layers and a thick eave
- shingle and tile roofs with ridges
- window frames, shutters, sills and glass
- doors with hinges
- chimneys, gutters and foundations that step down the slope

Each of the 52 building kinds and its 4 tiers is assembled from these parts by a script. The script also bakes LOD0 (about 20–60k triangles),
LOD1 (about 5k) and LOD2 (about 800), plus an impostor for the far view. Kit parts share one texture atlas set per material family, so draw
calls stay low.

- The game's footprints, door positions and the `village-flag` and `smoke` nodes must stay where they are. The export keeps the same node
  names, so `scene.rs`, `flag.rs` and `effects.rs` keep working.
- Ultra uses **meshlets** (`meshlet` and `meshlet_processor` features) for the densest parts: stone walls, roofs, the town hall, the castle. Bevy
  then draws only the clusters that are visible, at full detail. Meshlets need preprocessing at build time (`MeshletMesh` assets).

**3.2 Materials.**

- 4K Poly Haven and ambientCG sets on Ultra, 2K on High, 1K on Medium.
- Height maps feed Bevy's `ParallaxMappingMethod::Relief` on stone, cobbles, tiles and thatch: 8 steps on High, 24 on Ultra.
- Detail normal maps blend in at close range.
- Wood gets `anisotropy` along the grain. Iron gets proper metallic maps.
- Wet surfaces (rain, the shore, morning dew) raise smoothness and darken the albedo through a global "wetness" uniform, the same way snow works
  today.
- Every building gets per-instance variation: tint, dirt and age, from a hash of its position, so no two houses look the same.

**3.3 Clustered decals** (`pbr_clustered_decals` feature):

- moss and grime at the foot of walls
- cracks and missing plaster on damaged buildings
- soot above windows and on burnt buildings
- worn footpaths at doors
- cart ruts on roads, mud puddles after rain
- blood and scorch marks after battles, which fade over a few days

Medium bakes the common ones into the textures; High and Ultra place them live.

**3.4 Partial states.** All of these are visual only, driven from the state the core already has (`born`, `hp`, `burning`, `tier`, ruins):

- **Construction** follows the real progress of the site (section 9): marked ground, then foundation, then scaffolding and frame, then walls,
  then the roof going on, then the scaffolding coming down. Builders hammer at the frame, and stacks of planks and stone shrink as it goes up.
  The kit makes this cheap: each stage is a subset of the parts. Low shows fewer stages (ground, frame, finished).
- **Upgrades.** Scaffolding goes up around the old building and it is rebuilt into the new tier in stages.
- **Damage**, in four stages by health: 100–75% intact; 75–50% cracks and a few missing tiles; 50–25% holes in the roof, broken shutters, a
  leaning beam; below 25% a partial collapse. Fire chars the timber and roof progressively (an emissive ember layer while burning, black
  afterwards).
- **Ruins** come from the same parts, collapsed by physics on High and Ultra (section 7), so a ruin looks like *that* building fallen down.
- **Seasons and age.** Snow lies on roofs and ledges (the shader already has `snow`; give it slope and height), and icicles hang on Ultra.
  Moss grows on old stone, and thatch greys with age.
- **Life at the building:** goods stacked by the door according to its stock, laundry lines, firewood piles that shrink through the winter,
  a lit forge, and animals in the pens.

## 4. Terrain and ground

- **Near detail.** Split terrain chunks near the camera to 1.25 / 0.6 / 0.3 m (by preset), with height detail from a displacement texture of
  the ground layer (rock and soil look lumpy, grass less so), morphing between levels so nothing pops. This is required for first-person
  (section 10).
- **Materials.** Height-blended splatting: grass, soil, mud, rock, sand, gravel and snow, each a photo set. Blends follow height maps, so
  pebbles show through thin grass rather than a soft crossfade. Use triplanar mapping on slopes and cliffs, so rock faces are not stretched.
- **Fix the pale ground.** The snow at the start of spring and the bright sand albedo together make the strategy view white. Recolour the
  base layer by season and moisture, and fade the start-of-year snow sooner.
- **Scatter.**
  - Within 40 m: Poly Haven rock, boulder, stump and fern models (`rock_moss_set_*`, `boulder_01`, `tree_stump_*`, `fern_02`, `shrub_*`,
    `dandelion_01`, `grass_medium_*`), placed by rules (rocks on slopes, ferns under trees, flowers in meadows).
  - Farther out: GPU-instanced cards.
- **Paths and wear** stay simulated as today; render them with depth (ruts, mud and puddles) instead of colour only.

## 5. Vegetation

- **New trees.**
  - Fir and pine from Poly Haven (`fir_tree_01`, `pine_tree_01` and saplings), and broadleaf trees (oak, beech, birch, willow) made in Blender
    with leaf cards.
  - Each has LOD0–2 and an octahedral impostor for far away.
  - The forest density, trees felled and the forester's planting stay as the core says.
- **Wind.** A vertex shader for trees, grass and crops: trunk sway, branch flutter and leaf flicker, driven by the existing `WIND` and a gust
  texture.
- **Seasons.** Spring blossom, summer green, autumn colours with leaves falling near the camera (particles), and bare branches in winter
  (broadleaf trees swap to winter LODs). The core's season and `snow` already drive it.
- **Grass.** Proper blades with wind. Density and distance come from the preset (section 2). On Ultra, villagers and soldiers bend the grass
  where they walk, using a small trail texture.
- **Crops.**
  - Fields show growth stages through the year: tilled, sprouting, green, golden, cut, stubble.
  - Gardens have rows of vegetables, and the pastures and pigsties show their animals.

## 6. Water

Rewrite `water.rs` around these:

- **Depth.** Colour and absorption by water depth, read from the depth prepass: clear at the bank, dark in the middle.
- **Shoreline.** A foam band and wet sand, from a distance-to-shore texture computed once from the height map.
- **Flow.** Rivers carry flow maps from the terrain's downhill direction, so ripples and foam move downstream, and flow faster at narrow
  places and the mill race.
- **Waves.** Gerstner waves on the sea and lakes (Ultra), ripples on rivers, and rain rings when it rains.
- **Reflections.** Screen-space reflections (`ScreenSpaceReflections`, High and Ultra) mixed with the atmosphere environment map, plus Fresnel.
- **Refraction.** Bevy's transmission on High and Ultra (`ScreenSpaceTransmission` is already on the camera): the riverbed shows through the
  water, bent by the ripples.
- **Caustics** on the riverbed (Ultra).
- **Ships and bridges** throw wakes and foam.

## 7. Physics (Avian 0.8)

`avian3d` 0.8 is built for Bevy 0.20. Physics is **presentation only**: bodies are spawned from game events and are never read back by the
core, so replays and multiplayer stay exact. Small differences between machines do not matter, because nothing depends on where the debris
lands.

- **Collapsing buildings.** When a building is destroyed, it breaks into its kit parts: beams, tiles, stones and planks fall and tumble. After
  a few seconds they settle, are frozen into the static ruin mesh, and become the ruin. Low uses a canned collapse animation.
- **Falling trees.** When a woodcutter fells a tree, the tree tips over, bounces once and lies there. The woodcutter then trims it to logs, and
  the logs are carried off.
- **Siege.**
  - Catapult stones bounce and roll after they land; walls chip, and the chips fall.
  - Arrows stick in wood and the ground for a while.
  - Battering rams shake the gate.
- **Ragdolls** (Ultra; a falling animation on High). Fallen soldiers crumple with skinned ragdolls, and lie on the field until the battle is
  over.
- **Cloth.** Flags, banners, laundry and market awnings get a cheap verlet cloth simulation (our own, on the CPU) blown by the wind. Ultra adds
  soldiers' tabards.
- **Small things.** Carts bump on rough roads, buckets slosh, and leaves and snow drift.
- **Budget** of active bodies: 30 on Medium, 150 on High, 500 on Ultra. The oldest freeze first.

## 8. People and animals

- **Skinned characters.** Replace the rigid joint hierarchy with skinned glTF characters.
  - One base body for men and women, children and the elderly, built in Blender here with a game skeleton.
  - Faces, hair and beards. Clothes are layers (tunic, hood, apron, mail and tabard) that pick colours from the person, as today.
  - LODs: about 6k / 2k / 600 triangles. Low keeps today's rigid figures.
- **Animation.** Bevy's `AnimationGraph` blends the clips:
  - walk and run blended by speed
  - carrying: a sack, a log, a basket or a bucket, matched to the goods carried (the core knows what they carry)
  - work at each building: chop, saw, hammer, sow, reap, smith, fish and churn
  - sit, talk and wave
  - fights: thrust, slash, block, shoot, reload and die
- **Foot IK** on slopes and steps (High and Ultra).
- **Horses and livestock.** Horses, oxen, sheep, pigs and chickens get the same treatment, using the existing wildlife paths.
- **Crowds.** GPU skinning is batched per mesh and material. Beyond 80 m use pre-baked vertex animation textures, so that 1,000 soldiers stay
  cheap.

## 9. Construction time in the game itself (decided: real build time)

Buildings take real time to build. This is a change to the rules in `game-core`, not only to the picture. It was looked into against the code
(no code is changed yet); this is the design.

**A site is a building of its own kind.**
- A new kind `SITE` (52) in the catalogue: no jobs, no beds, no production, no service, and a category no menu shows.
- What it will become is kept in the building's `mode`, and the work done so far in its `progress`. Both fields exist already, so a site
  needs no new per-building data.
- The whole of `game-core` decides by `kind` what a building does: housing, work, storage, defence, the services and the happiness they
  give. A site is therefore ignored by all of it without touching those systems, and a house under construction houses nobody.
- Its index in `buildings` is the one the finished building keeps. Selection, the player's orders and the multiplayer and replay records
  (which name buildings by index) keep working.
- What depends on size must read the planned kind:
  - placement blocking and the obstruction marks
  - the levelled pad under it
  - the march and member obstacles
  - the forest and royal-city checks
  - ruin and scorch sizes

  That is about 25 places, all of the form `footprint(b.kind, b.tier)` or `DEFS[b.kind].r`. They move to one helper, `Building::size_kind()`
  / `foot()`.

**What builds slowly.** Houses, farms, workshops, mines, services, towers and the big halls. Roads, bridges, drawbridges, the earthworks
(moat, river, raise, lower), walls, fences, gates and plazas stay instant at first. Walls taking time is a good siege rule, but it changes the
defence balance; it is left for later.

**Work and builders.**
- Each kind needs `build work` = 8 × the sum of its cost + 20 builder-seconds. A house is about 40 s with three builders, a chapel about
  2 min, the embassy about 1.5 days.
- Builders are villagers taken from the workforce in `staffing`, before ordinary jobs. Sites are served oldest first, up to 4 builders each.
  At most 40% of the workers build at once (at least 2), so a burst of building slows the village without starving it.
- A staffed Builders' Yard adds its own masons to the nearest site, which makes yards worth building early.
- The player sees the progress, the builders and the time left. They can cancel a site for a full refund, and later move it up the queue.

**Finishing.**
- The site becomes its planned kind with tier 0. It gets its working status and full health, and `born` is set to that tick, so roads grow
  in from then.
- The ground under it is fitted again and an event says it is built.
- A site that is destroyed leaves no ruin to rebuild: it is simply lost, along with what was spent.

**Upgrades** keep the building working at its old tier while scaffolding goes up. The new tier counts once the work is done (the same work
formula on the upgrade cost). That needs one new list in the world (`upgrading: Vec<(index, work)>`), kept up to date when buildings are
demolished, so it comes as a second step after new buildings.

**Keeping old games and tests whole.**
- A world-level `build_time` flag. It is off by default, so `game-core`'s 622 tests, saved games and recorded replays behave exactly as
  before. New native games turn it on.
- It is saved in a new snapshot layout block (`FLWORLDO`), the way layouts G–N were added, and mixed into the state hash so peers that
  disagree on it are caught.
- The rival villages (`ai.rs`) get the same flag as the player's world, so they play by the same rules.

**In the native game.**
- The site is drawn as its planned building in construction stages (section 3.4), with builders walking to it and working there.
- The Selected page shows progress, builders, the time left and the cancel button.
- The placement ghost and the build menu say how long a building takes.

## 10. Cameras: first person and close up

- **First person ("Walk", F key).**
  - At eye height on the terrain, with WASD and mouse look and a little head bob.
  - Collides with buildings (their footprints, or Avian colliders from the kit), walls, trees and water. Climbs stairs and the wall walks.
  - The strategy UI folds away to a minimal bar.
- **Ride along.** Follow a villager or soldier in first or third person (it extends today's "Follow"), and watch their working day or a
  battle from inside the line.
- **Cinematic and photo mode.**
  - A free camera (Bevy's `free_camera`), field of view, tilt-shift, time of day, weather, depth of field (moved here from Ultra's play
    view), film grain, vignette and chromatic aberration (Bevy's effect stack), and a high-resolution screenshot.
  - Camera paths for flyovers.
- **Detail at eye level.** First person is the hardest test of everything above. It needs:
  - the 0.3–0.6 m terrain
  - LOD0 buildings with parallax
  - scatter
  - skinned people with faces
  - doors that open (a short animation when someone goes in), interiors visible through open doors in a few key buildings (the smithy, the
    tavern and the great hall; Ultra only)
  - sounds placed in 3D

## 11. Lighting, sky and weather

- **Night.** Windows glow from inside, with occupancy-based flicker. Torches line the walls and lanterns hang at the gate, the forge glows,
  and campfires burn in battle camps.
  - Clustered point lights (High) with shadows on the nearest few (Ultra).
  - `pbr_light_textures` gives flickering patterns and window-frame shadows.
- **Auto exposure** (High and Ultra) replaces the fixed day/night EV values, so the step from a dark street to the bright sky feels natural.
- **Light probes.**
  - Irradiance volumes baked for each village tier around the town (light bouncing between houses, darker alleys).
  - Reflection probes at the market and the castle for metal and glass.
- **Weather.**
  - Rain becomes storms: heavier rain, puddles that grow (decals plus wetness), lightning with thunder, wind that bends trees harder.
  - Falling snow, and snow that piles up over days and melts.
  - Fog banks in the valleys and over the river at dawn (fog volumes), drifting clouds whose shadows cross the land (already partly done).
- **Path-traced preset (optional, "Ultra RT").**
  - `bevy_solari` with real-time global illumination, for GPUs with hardware ray tracing. It is denoised only with DLSS Ray Reconstruction
    (NVIDIA, needs the DLSS SDK).
  - It needs StandardMaterial versions of our custom materials while it is on.
  - It stays hidden on other GPUs. This comes last.

## 12. Effects (GPU particles)

- Move particles from CPU-built quads to the GPU. Use `bevy_hanabi` if a release supports Bevy 0.20 by then (to check when we adopt it);
  otherwise build our own compute-shader emitter.
- Particles are lit by the sun and the fire light, and soft (they fade against the depth buffer). Smoke uses a flipbook (a sprite sheet
  baked in Blender) and casts shadows on Ultra.
- New effects:
  - embers drifting from burning roofs, sparks from the forge
  - water mist at the mill wheel, rain splashes and ripples
  - snowfall, falling leaves, pollen in sunbeams
  - mud thrown by carts, dust where the army marches
  - blood that stays on the ground for a while, arrows in flight with trails
  - fire spreading in grass, with a burnt-ground decal left behind
  - chimney smoke that rises with the weather and lies low in cold, still air
- **Budget:** 25% / 50% / 100% / 200% of the base particle counts, Low to Ultra.

## 13. Performance, tooling and how we check the work

- **Culling and batching.** GPU occlusion culling (`OcclusionCulling`) on High and Ultra, the meshlets of section 3.1, and impostors for far
  trees and buildings. Texture arrays per material family keep draws batched.
- **Upscaling.** CAS sharpening everywhere. DLSS (the `dlss` feature) on NVIDIA when you provide the SDK. A render-scale slider for weaker
  GPUs.
- **Lookdev captures.** A fixed set of shots at all four presets, compared before and after each change:
  - the village at strategy distance
  - a street at eye level
  - the river
  - the castle wall in a siege
  - night
  - snow
  - a battle
- **Frame-time budgets** per preset, measured with `perf.rs` on real GPUs. This cloud machine renders in software (lavapipe), which is fine
  for pictures but tells us nothing about speed. Frame times have to come from your machine.
- **Settings.**
  - The four presets stay, plus "Custom": each group (textures, shadows, vegetation, water, effects, physics, people) gets its own setting in
    the Settings screen.
  - This is also the moment to move the settings to Bevy's `SettingsPlugin`.

## 14. Assets: where they come from

| What | Source | Reachable from here |
| --- | --- | --- |
| Textures: stone, wood, thatch, plaster, roof tiles, ground, cloth, metal | Poly Haven, ambientCG (CC0) | Yes (`api.polyhaven.com`, `dl.polyhaven.org`, `ambientcg.com`) |
| Rocks, stumps, ferns, shrubs, conifers, barrels, crates, buckets, tools, ladders, lanterns, benches | Poly Haven models (CC0): 522 models, about 130 that suit the period | Yes |
| The building kit, broadleaf trees, the people, horses and animals, and all their animations | Built in Blender here (`bpy` 5.3.1) | Yes |
| Medieval characters, animals and props as a faster start (Quaternius, Kenney: CC0) | quaternius.com, kenney.nl | No: you would download them and commit them, if you want that head start |
| Recorded sounds for the 3D soundscape | Freesound CC0 | No: on your machine |
| DLSS SDK (NVIDIA) | developer.nvidia.com | No, and it needs your acceptance of NVIDIA's licence |

Large assets (4K sets and models) should not bloat the git history. **Decided:** they ship as a release download, fetched at install and
update time the way the photo texture sets are fetched today. Characters, animals and the building kit are **built from scratch** in Blender
here, so the Quaternius and Kenney row above is not needed.

## 15. Order of work

Each phase ends with lookdev captures at all four presets and a frame-time check on your machine.

1. **Foundations** (1–2 weeks of sessions).
   - Per-preset settings for grass, forest, terrain, water and effects (today they ignore the preset).
   - The lookdev capture set.
   - Fix the pale ground and the water's slab edge.
   - Move depth of field from Ultra's play view to photo mode.
   - Auto exposure and CAS.
2. **Water and ground.** The water rewrite (section 6), height-blended terrain with triplanar rock, near-camera terrain detail, and Poly Haven
   scatter.
3. **Vegetation.** New trees with LODs and impostors, wind, seasons, the new grass, crop stages.
4. **The building kit.**
   - The Blender pipeline, then the kinds in order of how often they are seen: houses, farms, the town hall, walls and towers, the castle,
     then the rest.
   - Parallax, decals and per-instance variation come with it.
5. **Build time and building states.** Real build time in `game-core` (section 9: new buildings first, then upgrades), then construction
   stages, damage stages, fire and char, life at the building, snow on roofs.
6. **People.** Skinned characters, the animation graph, carried goods, work animations, horses and livestock.
7. **Physics.** Avian, collapsing buildings, falling trees, siege debris, cloth, then ragdolls.
8. **Night, weather and effects.** Point lights and light textures, light probes, storms, snowfall, GPU particles.
9. **Cameras.** First person, ride-along, cinematic photo mode, door and interior details.
10. **Ultra extras.** Meshlets, the optional path-traced preset, DLSS.
11. **Reference-quality close detail.** Use the supplied garden, arcade and ruin photographs to set the bar for architecture, ground, vegetation, lighting and life at pedestrian scale. Deliver the scenes and capture checks below.
12. **Building-by-building detail.** Rework the native catalogue one building at a time, starting with houses and farms.

### Phase 10. Optional native builds

The Display tab keeps the four presets. Changing a render category or render scale starts a custom profile, saved in the native Bevy settings file. The render scale affects the world pass and leaves the interface at the window resolution.

- Build with `cargo build -p flanders-bevy --features meshlets` to enable the Meshlets setting on capable devices. The viewer converts eligible building geometry in the background and caches the result for the session.
- Build with `--features nvidia` for DLSS Super Resolution, or `--features ray-tracing` for Ultra RT with DLSS Ray Reconstruction. These builds require Vulkan and the SDKs configured through `DLSS_SDK` and `VULKAN_SDK`. The settings appear after the viewer detects support on the current GPU.

### Phase 11. Reference-quality close detail

The five reference views cover a planted courtyard and fountain from above, an eye-level approach under trees, a ruined arcade up close, and a shallow stone basin surrounded by rock, deadwood and dry grasses. Use the same level of surface and environmental detail in original medieval Flemish scenes.

1. **Build three representative places.** Dress a civic courtyard with a roofed arcade, planted beds and fountain; a shaded lane or gate approach with occupied buildings; and a ruined enclosure with surviving arches, exposed wall cores, deadwood and a stone basin. Use existing building footprints, entrances and walkable routes. Build the first pass with the native kit, then turn the successful pieces into reusable variants for villages and the Royal City.
2. **Model what casts a shadow or changes a silhouette.** Give arches individual voussoirs, deep openings and believable wall thickness. Model uneven exposed stones, broken wall caps, mortar recesses, layered slate edges, eaves, column bases and junctions. Assign material variation by stone, tile and course. Reserve fine tool marks, pores, stains and tiny chips for material maps. Use actual openings and shadows to read the depth of the arcade at street level.
3. **Dress the ground and planting together.** Blend pale compacted paths, cobbles under cover, exposed soil and leaf litter at their edges. Place moss and weeds at joints, ivy against masonry, low flowering plants and shrubs under trees, and dry tufts and fallen branches in the ruin. Keep paths and sightlines legible. Break up repeated plant shapes and colours using region-appropriate species and consistent scale. Give fountains and basins wet rims, shallow depth colour, small ripples and a clear waterline.
4. **Match daylight and scale.** Tune sun temperature, white balance, exposure and sky fill against the bright gravel, warm stone, cool shade and foliage in the references. Preserve detail in bright stone and dark openings. Tree canopies should cast broken shadows across paths and walls. Use villagers, animals and ordinary objects to establish scale. Check that actors enter, pass one another and gather without stacking at shared doors, work points or pens.
5. **Ship the detail through the full quality ladder.** Keep landmark silhouettes, architectural openings and planting groups readable in Medium strategy views. Carry relief and layered vegetation into High and Ultra street views. Bake distant meshes and impostors from the same art, reuse material families and bound near-camera scatter. Add the source assets and bakes to the existing release pipeline.

**Acceptance.** Add fixed daytime shots for an oblique courtyard overview, a shaded street approach, a close view of a ruined arch, and a basin with ground cover. Compare each shot with the relevant supplied reference and the pre-phase capture. Review contact shadows, depth of openings, material scale, repetition, vegetation at edges, actor spacing and the transition between detail levels. Check the same scenes at all four presets and record frame-time results on a target GPU using the existing harness.

The native viewer exposes these views through `--panel courtyard`, `--panel shaded-lane`, `--panel ruined-arch` and `--panel ruin-basin`. Use `--village 1 --live --no-rivals` for the fixed terrain fixture and `--benchmark 120 --warmup 60 --capture PATH` for the image and timing log. For a quick art bake, pass `--landmarks` with `--kit PARTS.glb` to `tools/assets/bevy-assets.mjs`. The regular asset release includes the same kit alongside the other buildings.

For an existing installation, point `FLANDERS_ASSETS` at the newly unpacked assets directory to review the current bake. The viewer opens the local asset pack when one is already installed.

### Phase 12. Building-by-building detail

Use the courtyard, arcade and ruin references for the quality of construction, material scale, weathering and planting. Review each building from the front and an oblique angle under the same daylight. Check openings, eaves, masonry joints and the surface beneath the entrance across every upgrade tier. Keep entrances, roof attachments, upgrade options and gameplay footprints aligned with the existing catalogue.

Start with houses, farms and the everyday workshops before moving on to civic buildings, fortifications and larger estates. Keep one commit per building and bake the detailed geometry, reduced model and impostor from the same source. Pass `--kind ID` with `--kit PARTS.glb` to `tools/assets/bevy-assets.mjs` to review one building without rebuilding the complete catalogue.

- **House.** Separate roof faces and gables, recessed doors and windows, weathered stone foundations and thresholds, and period details specific to the four tiers.
- **Farm.** Full-depth barn entrances, worked field edges, tied straw sheaves, framed granaries, lattice sails and a covered loading shelter.
- **Blacksmith.** Open braced bays, a recessed masonry hearth, a shaped anvil and quench tub, and a covered stock rack at the highest tier.
- **Woodcutter.** Deep window and door frames, braced timber walls, bark and end grain on stacked logs, and a sheltered cutting yard.
- **Sawmill.** Open timber frame, raised plank deck, log carriage and frame saw, spoked drive wheel, and stacked boards and sawdust.
- **Forester.** Braced nursery hut, raised beds with individually shaped saplings, a rain barrel, and tier-specific propagation trays and fencing.
- **Quarry.** Irregular cut faces and rock fragments, a braced hoist with a wound drum, dressed stock and a sheltered cutting bench.
- **Clay Pit.** Exposed clay banks, a timber access ramp, slatted racks for drying unfired bricks and a recessed mixing trough.
- **Brickworks.** A barrel-vaulted kiln with a soot-darkened arch, recessed coals and a hollow chimney lip, plus covered drying shelves and a brick-moulding bench.
- **Iron Mine.** A recessed adit with dressed stone or braced timber, a stepped approach, natural ore fragments and a loaded cart on timber sleepers.
- **Gold Mine.** Mine entrance with a distinct sorting yard, traces of ore in rock, a crushing mortar and covered sorting benches with banded chests.
- **Charcoal Burner.** Earth-covered charcoal clamps with vent holes and stone flue collars, beside a braced shelter, cut billets and tied charcoal sacks.
- **Smelter.** Open-front workshop with a recessed bloomery, a tapered chimney and bellows, a cobbled floor and an ore shelter at the highest tier.
- **Mint.** Recessed barred windows, a dressed-stone entrance portico, built-up chimney and cornice, and an interior coining bench.
- **Well.** Cut limestone courses, an open shaft with a recessed water surface, a wound rope and suspended bucket, and a carved trough at the highest tier.
- **Chapel.** Recessed arched windows and doorway, stepped buttresses, open belfries with bells, and a pass-through tower at the highest tier.
- **Courthouse.** A stepped public arcade with a tiled canopy, column bases and capitals, hanging scales, planters and an open rooftop belfry.
- **Hunter’s Lodge.** Cut-log walls with recessed windows, timber-framed upper tiers, a sheltered entrance and a drying rack, with a round stair tower at the highest tier.
- **Builders’ Yard.** A braced workshop, working scaffold with a ladder and lashings, stacked timber and masonry, and a suspended stone on a timber hoist.
- **Library.** Tall arched reading windows, a braced porch, furnished shelves and desks, and a copper dome on a stone drum at the highest tier.
- **Plaza.** Separate limestone flagstones and cobbles, a flush cut-stone medallion, planted stone borders and four unobstructed approaches marked by bollards.
- **Garden.** Raised beds edged with herbs, an open entrance with gravel paths, timber trellises, a tool shed and a stone fountain at the highest tier.
- **Bakery.** A recessed brick oven with a domed chamber, covered serving counter, and a work area with scored loaves, flour sacks and a bread peel.
- **Fire Station.** A stone-trimmed engine arch with painted plank doors, an open bell tower, and a spoked water cart and buckets beside the entrance.
- **Infirmary.** A right-angled ward with recessed windows, an open cloister, raised herb beds, a washing basin and furnished patient beds.
- **Graveyard.** Open gate passages, cut-stone memorials, capped masonry walls and layered yew foliage around the burial paths.
- **Smokehouse.** A louvred smoke vent, a recessed firebox and shaped fish on drying racks, with a timber shelter over the racks at the highest tier.
- **Stable.** Separate stalls with braced gates and feed troughs, a cobbled central passage, water buckets and a framed tile roof.
- **Fishing Hut.** Recessed doors and windows on the bank, pegged jetty planks and mooring posts, a rowboat and framed fish and net racks.
- **Storehouse.** Open loading doors, braced crates, a recessed warehouse floor and a timber hoist clear of the eaves.
- **Market.** Sagging striped canvas, braced timber stalls and crates of produce around a clear central aisle.
- **Watermill.** Recessed windows and entrance, a furnished millstone, a double-rimmed paddle wheel and a timber flume with a visible water channel.
- **Toll Post.** A road-facing keeper’s hut, a raised timber barrier with a counterweight, and a lantern beside the approach.
- **Port.** A warehouse with deep openings, a pegged plank pier on round piles, and a braced cargo crane with a suspended crate.
- **Pasture.** Worn sod, a braced shelter and feed trough, and timber rails with an open approach for livestock.
- **Pigsty.** A muddy wallow with a shallow water surface, a boarded shelter, feed troughs and a clear enclosure entrance.
- **Barracks.** A framed hall entrance, an open drill yard with equipment racks, and upgraded masonry walls and towers.
- **Watchtower.** Braced timber legs and a side ladder, stone courses around the upper-tier entrances, and dressed corbels beneath the lookout.
- **Keep.** A timber motte with a stepped approach, recessed stone entrances and windows, dressed corbels and a paved parapet walk.
- **Town Hall.** A timber-framed guild hall with deep openings, a slate cloth hall roof, and a palace court with open masonry gates, a stone fountain and planted beds.
- **Embassy.** An open masonry gateway, a recessed great-hall frontage with a columned porch, and planted court beds framed by yews.
- **Curtain Wall.** Timber battens, low foundation courses and projecting coping, with the same relief on the connected wall meshes.
- **Palisade.** Irregular sharpened timber stakes with cut ends and backing rails on the placed fence runs.
- **Gate.** Timber braces and iron teeth at the first tier, then dressed arch stones, capped piers and a raised portcullis. Connected native gates show boarded leaves when closed.
- **Drawbridge.** Pegged planks, timber stringers and guard rails on the hinged deck, with stone post shoes and a rope drum on the winch frame.
- **Bridge.** Timber stringers under the plank decks, then shaped masonry arches and capped parapets. Placed spans follow the two bank heights and share their tier widths with the catalogue models.
- **Park.** A planted arcade court with limestone bed coping, layered ground cover and yews, and backed timber benches around the fountain.

- **Moat.** The placement model shows an irregular sod bank, damp soil, shallow water and sparse planting. Dug moats use the terrain and water from Phase 5.

The front and oblique model review covers all building tiers. Roads, rivers and grading use the road and terrain renderers. The remaining acceptance checks are live comparisons across all four presets and frame-time measurements on target hardware.

## 16. Decisions made

Answered on 2026-12-13:

1. **Medium** is Low plus the cheap native improvements (section 2).
2. **Construction** takes real time in the game (section 9).
3. **Large assets** ship as a release download (section 14).
4. **Characters** are built from scratch in Blender (section 14).
5. **The browser game** is not followed. The native game goes its own way, and the browser game will be deleted once every feature has
   moved over.
