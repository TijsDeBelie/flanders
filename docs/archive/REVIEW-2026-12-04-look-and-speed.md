# Look, speed and what to add: a full scan (2026-12-04)

What still looks off, what makes the game less smooth than it could be, and what comparable games do that Flanders does not yet. Each finding names the
code it rests on and, where there is one, a measurement. Proposals are ranked by value for effort within each part.

**How this was done.** The showcase village (281 buildings, two wall rings, a castle) was loaded in a headless browser and photographed from far, middle,
close and eye-level views, at dusk, by night and in snow. Draw calls and triangles were read from `renderer.info` over one whole frame (shadow pass,
scene and post included) after the building batches had all been made, and the scene was broken down by system. Frame *times* could not be measured:
the headless browser renders in software at under 1 frame a second, so only counts (draw calls, triangles, shader programs) are reported, and the
in-game monitor (F3) on a real device is the place to confirm any gain.

## Speed: what a frame costs

| View | Draw calls | Triangles | Shader programs |
| --- | ---: | ---: | ---: |
| Wide (whole village, 160 away) | 1,099 | 0.66 M | 150 |
| Middle (60 away) | ~860 | 0.59 M | 150 |
| Eye level (12 away, looking at the horizon) | ~1,200 | **1.92 M** | 154 |

Where the wide view's draws come from (visible meshes per system):

| System | Meshes drawn | Triangles | Note |
| --- | ---: | ---: | --- |
| Buildings, batched (`BuildingView.batchRoot`) | 468 | 118 k | one mesh per cell per surface: many small cells × ~15 surfaces |
| Terrain chunks (`Terrain.chunks`) | 225 | 333 k | every chunk drawn at the wide view |
| Forest (`forest.group`) | 207 of 3,410 | 442 k | |
| River water (`Terrain.riverWater`) | **186** | 219 k | one mesh per terrain chunk that has river in it |
| Buildings left unbatched (`BuildingView.root`) | 79 | 1 k | flags, multi-material parts |
| Crowd, animals, walls, paths, grass, birds | ~60 | 170 k | walls are 5 meshes for the whole ring: fine |

The shadow pass draws the shadow casters again, so the wall count is about the scene count plus the casters.

> **Correction after measuring with the draws attributed per draw call (not per visible mesh):** terrain and river chunks are already culled and
> drawn at a coarser level of detail from afar; in the wide view terrain costs 12 draws and the river 4. Merging the river was tried and gave nothing
> (1,099 → 1,093 draws, more triangles), so it was not kept. The real cost is the batched buildings: 382 scene draws plus 272 in the shadow pass,
> out of about 1,093. S2 is the one that matters; S1 and S3 below are kept only as a record.

### S1. Merge the river water (small, about −180 draws) — measured: not worth it
`terrain.ts` makes one river mesh per terrain chunk (`riverGrid(..., i0, j0, i1, j1)` in the chunk loop). It never moves (`freeze`) and uses one
material, so the pieces can be merged into one mesh, or a few large ones for culling. The 219 k triangles are also a lot for flat water; a coarser grid
where the river is wide would halve them.

### S2. Bigger building batches (medium, about −300 draws)
`BuildingView.batchCell` merges per cell and per surface; with small cells a village of 281 buildings still costs 468 draws. Options, cheapest first:
merge far cells into one batch per surface (they are not edited while far away), make the cells larger, or move static building parts to
`THREE.BatchedMesh` (one draw per material for the whole village, with per-building visibility for edits and the far-house proxies).

### S3. Terrain chunks from afar — measured: already done (chunk level of detail and culling work)
All 225 chunks are drawn at full resolution in the wide view. Group the chunks into 4 × 4 blocks with a coarser mesh beyond a distance (the ground
is a height field: a level of detail per block is straightforward), or at least check the frustum culling works per chunk (their bounding volumes
must follow height edits).

### S4. Eye level: 1.9 M triangles (medium)
Looking at the horizon draws near-detail forest and terrain all the way out. The far crown shader (`trees.ts`, `farMat`) already exists: switch to it
sooner when the camera is low (distance in screen size, not in world units), and give distant woods a cheap impostor band.

### S5. Shader programs: 150 (small)
Every `onBeforeCompile` variant is its own program; the first time a new kind of object appears (a fire, snow, a new building material) the game
compiles one and stutters. Warm them at load with `renderer.compileAsync(scene, camera)` behind the loading screen, and share
`customProgramCacheKey` where patches are identical (the snow and cloud patches are applied to many cloned materials).

### S6. The profiler does not know the new systems (small)
`setupPerf` in `main.ts` lists ten layers; grass tufts, birds, mist, cloud shadows and the wear map are not among them, so "Profile" cannot say what
they cost. Add them as layers.

### S7. CPU per frame (small)
Of the timed CPU sections, "villages (people, army)" is the largest after the render call, then "labels + minimap". The minimap and hall labels
need not update every frame: 10 times a second is enough.

## The look: what still reads wrong

Found in the screenshots, worst first.

### L1. The market square looks like a helipad
A flat, near-white paving with a ring in the middle (the plaza decoration of the market). Give it a cobble or flagstone texture (the `cobble`
painted texture exists), worn edges where it meets grass, and something at its centre that reads at a distance (a well, a market cross, a
fountain at higher tiers).

### L2. The sawmill's blade looks like a TV, its planks like plastic
`sawmill` in `buildings.ts`: the blade is `b.box(0.2, 1.1, 1.3, m.iron, ...)`, a flat dark slab standing on the bench, and the sawn planks are boxes
in `m.plaster`, so they render white and textureless. A round blade (a disc in `castmetal`, half sunk in the bench, with a tooth ring) and planks in
`m.wood` fix both.

### L3. Lollipop trees
The forester's saplings and the garden trees are a sphere on a stick (`b.sphere(..., leaf)` with a plain green material). Next to the forest's
textured crowns they look like toys. Use the forest's tree models, scaled down.

### L4. Stones too big on the round towers
On the castle's round towers the stone texture is scaled so that one block is about as tall as an arrow slit; the curtain walls next to them have
smaller blocks. Halve the tower texture scale, vary the colour per block, and darken the bottom metre of every wall and tower (grime and moss where
rain splashes up). Tiny Glade's walls are the reference: irregular stones, moss at the foot, ivy as an upgrade.

### L5. Thatch reads bright, flat and uniform
The thatch roofs are a strong uniform yellow with no darker weathered layer and a flat underside at the eaves. Tone the colour towards grey-brown,
darken it with age and in the lower courses, and give the eaves a visible thickness.

### L6. Water is flat and light from afar
From the wide view the rivers and the sea are an even light blue with a hard edge at the bank. A depth tint (darker in the middle), a band of foam
or wet sand at the bank, and a sky reflection at grazing angles (Anno 1800's water is the reference).

### L7. Gardens and decoration placeholders
The decoration plots in the lookdev world are flat outlines (beds drawn as frames on the grass). From close by they read as unfinished.

## What comparable games do that Flanders does not (yet)

| Game | What it does well | What it would mean here |
| --- | --- | --- |
| Manor Lords | Seasons you can see (autumn leaves, bare winter trees), villagers visibly carrying goods, paths that wear in | Wear is done; autumn colours and carried goods are not |
| Kingdoms and Castles | Clean readable low-poly look, walls that auto-join, archers on walls in a raid, autumn | Walls are done; archers firing from the walk in a raid would show the defence working |
| Stronghold | Wall walks manned by archers, burning oil, siege engines | Guards already walk the walls; give them a raid stance at the crenels |
| Tiny Glade / Townscaper | Every piece adapts to its neighbours, soft light, a photo mode, satisfying placement | Placement pop exists; a photo mode is mostly there (miniature blur, day cycle) |
| Anno 1800 | Busy streets, work animations at buildings, beautiful water, ambient sound by district | Sound is the biggest gap: today it is synthesised UI tones only |
| Farthest Frontier / Banished | Crops that grow in stages, livestock in pens, deep winter | Fields have textures; growth stages and animals in pens would add life |
| Against the Storm | Weather that changes the look (drizzle, storms) | Cloud shadows and mist are done; rain is not |

### Additions, best value for effort first

1. **Ambient sound (medium).** A soundscape that follows the camera: wind and birds in the open, the river near water, chatter and carts in the
   village, hammering at the smithy and building sites, crickets at night. `audio.ts` synthesises tones today; a few looped recordings (licensed
   CC0) mixed by distance would change how the game feels more than any visual change on this list.
2. **Autumn (small to medium).** The game has a winter (snow); give the forest and grass an autumn tint for the last part of the year (the crowns'
   colour is a uniform in `trees.ts`), and falling leaves near the camera.
3. **Archers on the walls in a raid (medium).** Guards already walk the wall walks (`WallWalk`); in a raid, send the soldiers to the crenels and
   let them loose arrows from there (the arrow effect exists in `fx.ts`).
4. **Photo mode (small).** Hide the interface, free camera, a time-of-day slider, miniature blur on and off, save a picture. The pieces exist.
5. **Rain (medium).** Showers under the darkest cloud patches: streaks near the camera, wet darker ground and roofs, puddles on roads.
6. **Carried goods and work animations (medium).** Villagers on their way back from a woodcutter carry a log, from a farm a sack; at a building,
   a short hammering or chopping motion.
7. **Crop growth and animals in pens (medium).** Fields that go from tilled to green to golden across the year; sheep and cows in pastures.

## Suggested order

1. S1 (river merge) and S6 (profiler layers): an afternoon, and a measurable gain.
2. L2 and L3 (sawmill, lollipop trees) and L1 (market square): small fixes for things that look broken.
3. S2 (building batches) and S5 (warm the shaders): the larger gains for smoothness.
4. Ambient sound and autumn: the biggest change in feel for the effort.
5. L4 to L6 (stone scale, thatch, water), then archers on the walls, photo mode, rain.
