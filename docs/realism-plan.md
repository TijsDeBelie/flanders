# Realism plan for the native game (Bevy 0.20): references, characters, grounding, birds

Status: **plan only, nothing implemented.** Written 2026-12-21, **extended the same day with section 11 (round 2: crash cause, stale-asset correction, hardware tiers, GTA 6 on a 5060 Ti, CC0 character bases, GitHub asset delivery, Walk as core mode)**. Read section 11.2 first: it corrects parts of sections 1–3. Written 2026-12-21 against `master` at `631416f`. It adds to `docs/VISUAL-QUALITY-PLAN.md`, it does not replace it:
that plan is the long list of everything the engine could do; this one is what to do **next**, in what order, at what cost on a mid/integrated GPU, and what
code and art cannot deliver. Where the older plan already decided something (real build time, assets as a release download, characters built in Blender),
this plan keeps the decision.

Contents: 0 summary · 1 what the evidence says · 2 reference pictures vs the game today · 3 the two bugs (first-person floating, bird altitude) ·
4 ranked list of changes · 5 characters · 6 assets: what code can do and what needs art · 7 budgets per quality tier · 8 keeping frame time flat ·
9 phased order of work and how to verify · 10 open questions

---

## 0. Summary

1. **Most of the engine side already exists.** The native viewer already has: physical sky, SSAO, contact shadows (Ultra), volumetric fog, auto exposure, PCSS,
   TAA/SMAA, BC7/BC5 texture compression, parallax mapping, clustered decals, skinned characters with 3 LODs, foot IK and a vertex-animation-texture path for
   far crowds, GPU particles (`bevy_hanabi`), physics debris, and optional meshlets/DLSS/ray tracing. The gap to the 12 reference pictures is **content and
   grounding**, not missing render features: low-poly leaf-card trees, box props, mannequin-like people, flat ground, buildings with no contact shading, and
   almost no small objects (crates, barrels, sacks, baskets, hedges, ivy, rocks, dry grass).
2. **GTA 6-level fidelity is not reachable** on this budget, by code or by a one-person asset pipeline, and certainly not on an integrated GPU at 22 ms per
   frame today. What *is* reachable, and what the pictures mostly show, is a **"stylised-realistic PBR" look**: pictures 1, 9, 10, 11 and 12 (props, smithy,
   bridge, wall kit, market stall) are Blender-quality assets of 5–50k triangles with hand-painted/PBR textures. That is reachable with Blender-headless
   generation plus CC0 libraries at all four tiers. Pictures 2–8 (Planet-Zoo-style photoreal courtyard, ruins and dry-grass enclosures) are reachable **in
   part, at close range on High/Ultra** (about two thirds of the look), through baked-normal masonry, layered weathering, dense planting and warm low-sun
   lighting; the last third is artist time (sculpted stone, hand-placed planting) that no script replaces.
3. **Rule for every step: pay for it.** Measured today (this machine, shared with other sessions, so noisy): Medium strategy view 18 ms, Medium close view
   33 ms, High close view 97–120 ms; the parent session measured Medium at about 22 ms on a Radeon 860M at 1920x1111. The forest (alpha-tested leaf cards, big
   overdraw) dominates close views. Every item in section 4 states what it costs and what pays for it; Phase 0 creates the shots and thresholds first.
4. **Item 3 (buildings float in first person): found.** It is not one bug but four small ones that add up at eye level (section 3.1): no buried footing under
   the kit buildings, a flat pad that is a circle sized by the *tier-0* radius, CPU relief displacement that ignores buildings, and no contact shading below
   High. The eye height also uses a different surface from the one drawn. Fixes are small and cost nothing at runtime.
5. **Item 4 (birds follow the terrain): found.** `birds.rs:244-246` adds the terrain height under the flock's centre to its flying height every frame. Fix:
   fly at a fixed altitude above a constant datum (section 3.2).
6. **Characters** (section 5): skinned characters, LODs and clips already exist; the weakness is the *base mesh and rig* (11 bones, no neck, hands, feet,
   face, 4.9k triangles, built from lathe primitives). The plan is a new authored base mesh with ~24 game bones, one merged mesh per outfit, 1K texture
   atlas with tint masks, and a strict budget of full-rig actors. A script cannot make a convincing human: this needs either a CC0 base to start from or
   an artist (open question 3).

---

## 1. What the evidence says

### 1.1 What I measured and looked at

| Capture (this machine, `target/fast/flanders-bevy.exe`, `--village 1 --live`) | p50 | Notes |
| --- | ---: | --- |
| Medium, strategy view (`--still`) | 18.0 ms (56 fps) | looks like a green/olive low-poly landscape; trees read as leaf-card mush |
| Medium, orbit zoom 22, pitch 8 | 33.4 ms | a longhouse behind leaf-card trees; flat-shaded leaf polygons, grass tufts |
| High, `--panel courtyard` | 97 ms | placeholder court: round lawn, flat paving, white benches, 4 lollipop trees, a rock fountain |
| High, orbit zoom 18, pitch 5 | 120 ms | camera inside foliage; trunks and cards fill the screen; people are capsule-like |

Caveats: the GPU was shared with other sessions, the machine is not the target one, and the `--panel ruined-arch` shot exited with an error (cause found in 11.1: stale assets, not a code bug). Treat these as an order of magnitude, not a baseline.
The parent session's Medium figure (22 ms at 1920x1111, 4x to 2x MSAA) is the better baseline. Screenshots are in the session scratchpad, not in the repo.

### 1.2 What the code does today (relevant facts)

* **Tiers** (`graphics.rs`, `renderer_options.rs`): four presets plus seven per-group overrides (textures, shadows, vegetation, water, effects, physics,
  people) and a render-scale slider. Low/Medium use the painted look and 1K shadows (Low: none); High/Ultra use the physical sky, SSAO (Medium quality on
  High, High quality on Ultra), SMAA/TAA, bloom, auto exposure; contact shadows and light shafts are Ultra only. Near-camera terrain subdivision: 1/2/4/8 at
  0/22/32/40 m. Grass budget 4k/9k/4.4k blades-groups/13k within 60/115/160/220 m. Forest detail multiplier 0.55/0.8/1.0/1.45.
* **Textures** (`pbr_textures.rs`, `texture_compression.rs`): photo sets (Poly Haven/ambientCG) at 512 px (Low/Medium), 2K (High), 4K (Ultra), compressed to
  BC7 (colour/data) and BC5 (normal) **on the user's machine on first use**, cached beside the source. The shipped `assets/textures` folder is 1.2 GB: the
  source JPG/PNG are 12–18 MB each per 4K map plus the cached `.bc` files (22.4 MB per 4K map, 5.6 MB per 2K, 1.4 MB per 1K). Relief (parallax) mapping is
  applied to every set when the group is on (`parallax_depth_scale 0.037`, `max_parallax_layer_count 12`); anisotropy on wood.
* **Buildings**: `assets/flanders-buildings.glb` (304 MB, 640 scenes, `-kit-0` dense / `-kit-1` medium / `-kit-far` impostor) built by
  `tools/assets/native-building-kit.ts` and `bake-building-kit.py`, plus `flanders-models.glb` (the browser's procedural models, 51 MB) as fallback.
  Per-instance finish (moss, door wear) via `BuildingMaterial` and `ClusteredDecal` in `building_surfaces.rs`.
* **Forest** (`forest.rs`): per-60 m-tile LOD with four levels (full tree, 4k, 1k triangles, camera-facing impostor), custom vertex shader for wind. Oak/beech
  (types 0 and 1) are 13,000 / 4,000 / 1,050 triangles; the other four species are 2,120 / 872 / 312. Largest GPU cost, as the parent measured.
* **People** (`figure.rs`, `character_art.rs`, `tools/assets/bake-people.py`): `people/people.glb` has `person-lod-0/1/2` = **4,940 / 1,856 / 692** triangles,
  a **11-joint** rig (pelvis, torso, head, thigh/shin/arm/forearm per side), 6 materials, no embedded images, 30 clips (idle, walk, run, carry, hammer, sow,
  reap, fish, chop, saw, smith, churn, sit, talk, wave, thrust, slash, block, shoot, reload, die, plus horse/ox/sheep). A vertex-animation texture
  (`people/motion.png`) and `motion_level` serve the distance crowd; two-bone foot IK fits feet. Animals are in the same file (2.3–2.7k triangles at LOD0)
  and are fine.
* **Props**: there is no prop library. `building_work::stores` stacks boxes by stock level. `assets/scenery` holds four Poly Haven models (boulder, moss rocks,
  fern, stump).

---

## 2. Reference pictures vs the game today

Scale: **Gap** is how far today's game is from the picture (1 small, 5 very large). **Reach** is what this plan can deliver with code plus a Blender/CC0 pipeline.

| # | Picture | What it shows | Game today | Gap | Reach (section) |
| --- | --- | --- | --- | :-: | --- |
| 1 | Prop set on dirt base | Crates with metal straps, hooped barrels, sacks with folds, baskets with fruit, lantern, planks; mid-poly, smooth bevels, soft AO under each object | Stacked unit boxes in `stores`; no barrels, sacks, baskets, lanterns | 5 | **Full** (D1): procedural Blender props + Poly Haven; one 2K atlas |
| 2–3 | Aerial arcade courtyard | Shingled roof with real thickness and eaves, stone columns, fountain, clipped hedge beds, gravel, dense varied trees, soft sun | Placeholder `courtyard` panel; roofs are thin; no hedges, gravel, fountain art, understory; leaf-card trees | 5 | **Partial** (C, D2): hedge/fountain/column kit, gravel ground, planting; roofs via kit |
| 4–7 | Ruined stone walls, arches, nets, dry grass, pond, dead trees (near ground level) | Irregular stone with deep mortar joints and voussoir arches, moss/ivy in joints, dry tufted grass, fallen logs, pond with stone rim, long soft shadows | `ruins.rs` piles; flat textures; no deadwood, no dry grass variants, no ivy; water rim hard | 5 | **Partial** (D2, B, C): baked-normal masonry + layered weathering + scatter gives ~60–70%; hand-sculpted stones do not |
| 8 | Courtyard with people | Clothed people with faces, proportions and layered clothing, walking in a group in warm light | 4.9k-triangle 11-bone figures, flat tints, no faces/hands | 4 | **Partial** (5): authored base + outfits; faces stay stylised |
| 9 | Smithy on cobbled base | Timber frame, tile roof with thick shingle rows, stone infill, lanterns, ivy, steps, porch, barrels | Kit houses are box walls with 1.0 m eaves, no ivy, no porch, no lantern props | 3 | **Full** at kit LOD0 on High/Ultra (D2) |
| 10 | Arch bridge | Individually modelled stones, arched underside, capped piers | `Bridge` kit: capped parapets, masonry arches per the phase-12 notes | 2 | **Full** |
| 11 | Wall/gate/fence kit | Castle wall variants, gate, palisade, fence, signpost, lantern post | `walls.rs` generates walls/gates; no signposts/lantern posts; fences are palisade only | 3 | **Full** (D1/D2) |
| 12 | Market stall | Cloth awning with folds, wooden frame, jars/baskets/crates/sacks, hanging lantern | `Market` kit: sagging canvas, stalls, crates (per phase 12) but no jars/baskets/fruit | 3 | **Full** (D1) |

Per category, what is missing (all pictures combined):

* **Terrain:** 2.5 m grid (relief-displaced only within 22–40 m), splat of painted/photo layers; missing height-blended splat (pebbles through thin grass),
  triplanar rock on slopes, gravel/compacted-earth paths with wear, leaf litter, mud, puddles, tufted dry-grass patches, soil darkening at building feet.
* **Vegetation:** missing understory (ferns, shrubs, hedges, flowers, brambles), dead trees/logs, dry tufts, ivy; trees are faceted leaf-card blobs with
  flat shading (visible even at Medium strategy zoom); no per-species colour/seasonal variation beyond tint.
* **Buildings:** geometry is a box kit with thin roofs; missing porches, steps, lanterns, ivy, chimney pots, window shutters at kit LOD1, buried footing and
  contact dirt, per-building weathering gradient (wet band at the base, soot above openings).
* **Props:** essentially absent (see D1).
* **Walls/bridge:** present, but stone is textured boxes, not masonry with deep joints.
* **Characters:** section 5.
* **Lighting/atmosphere:** the physical sky and fog exist; Low/Medium have no AO at all, so nothing ties objects to the ground; Medium has no aerial haze;
  default sun elevation gives short shadows in the captures; the pictures use a warm low sun (long soft shadows), strong sky fill, and haze.

---

## 3. The two bugs

### 3.1 First-person: buildings seem to float

**What I could and could not verify (see 11.2: the installed glb is older than the Phase 11/12 building work, so the kit numbers below must be re-measured on the current assets).** The viewer has no flag to start in Walk view, so I could not capture first person (a flag would be a Phase 0 step).
The findings below come from reading `close_camera.rs`, `terrain.rs`, `scene.rs`, `game-core/src/lib.rs` and from measuring the kit glb
(`assets/flanders-buildings.glb`, kit-0 scenes: node AABBs from the glTF accessors). They are quantitative but unproven in a picture; each has a cheap
automated check in section 9 (Phase 0).

How a building is placed: a building's world position is `(x, pad_h, y)` (`scene.rs:276`, `b[5]` = `pad_h`, set to the natural height at its centre when
placed). The terrain gets a flat **pad**: `height_layers` (`game-core/src/lib.rs:1601-1628`) blends the ground to `pad_h` inside a circle of radius
`r0 = pad_inner(def) = def.r * 1.15 + 0.5`, with a `smoothstep` shoulder of 3.5 m. The ground mesh samples this on a **2.5 m grid** with linear triangles.
The model's origin is its lowest plane, y = 0.

Causes, most to least important at eye level:

1. **No buried footing in the kit.** Kit-0 scenes have their lowest vertex at y = 0.00 … −0.30 for ~80% of kinds (house −0.00 t0, −0.10 t3; farm 0.00; bakery
   0.00; smithy −0.02; market −0.05 …). Only kinds 2, 29, 35 and the castle go 1–3 m below. The browser models had a 3 m buried foundation box on houses
   (`tools/assets/src/render/buildings.ts:1095`), the native kit dropped that. So any millimetre gap between the mesh and the wall bottom shows as a dark slit or a
   sliver of sky, and at 1.7 m eye height the wall base is seen at a grazing angle, where a 5 cm gap is a visible line.
2. **The pad is a circle sized for tier 0, and the shoulder is steep.** `pad_inner` uses `d.r`, not `footprint(kind, tier)` (which grows 10–25% per tier for
   farm, barracks, chapel, courthouse, market, storehouse, infirmary, graveyard, embassy, keep), and ignores the real extents of the L-shaped or elongated
   models. Comparing each kit-0 model's maximum radial extent from its origin with `r0` (`web/tools`-independent script in the scratchpad) the overhang past the
   flat disc is: Graveyard t3 **+6.0 m**, Infirmary t3 **+3.5 m**, Plaza **+2.8 m**, Graveyard t0 +2.5 m, Fishing hut +2.2 m, Garden +2.0 m, Park +1.7–1.9 m,
   Courthouse t3 +0.7 m, Library t3 +0.9 m, Market +0.8 m. Houses, farms, bakeries and smokehouses fit within `r0`. Where such a model overhangs and the natural
   land falls away, the ground starts to drop (up to 1.4 m over the shoulder on a 0.35 slope, the allowed maximum) while the wall bottom stays at `pad_h`: a
   real gap. (Some of these radii are driven by low parts such as garden beds or fences; the check in Phase 0 measures the footprint edge height properly.)
3. **CPU relief displacement ignores buildings.** `update_lod` in `terrain.rs:914-1000` displaces near-tile vertices by `offset * strength` (amplitude 0.055 m
   on grass, 0.16 m on bare ground, ±half, so about ±0.03 / ±0.08 m) within 22/32/40 m at Medium/High/Ultra (exactly where first person looks). It is not masked
   under buildings, paths or pads, so the flat pad becomes slightly bumpy and parts of it sit up to 8 cm *below* the wall bottom: a thin gap exactly at the
   foot of every wall, and it appears only in near tiles, which is why strategy zoom never shows it.
4. **The near-tile mesh adds vertices, not accuracy.** `near_tile` subdivides each 2.5 m cell but interpolates the same 4 corner heights
   (`triangle_weights`), so the 3.5 m shoulder and the road/path grading are still sampled at 2.5 m. The *true* surface is `World::height_at`, which the
   camera uses (`walk_ground`), so the eye height and the drawn ground differ by up to the interpolation error (centimetres to a few decimetres on shoulders and
   road edges). The player floats or sinks slightly relative to the ground, and the building relative to what is drawn.
5. **Nothing darkens the contact line.** SSAO exists only on High/Ultra, contact shadows only on Ultra, and the kit materials have no ground-contact gradient.
   At Low/Medium (the tiers where first person looks worst) there is no ambient occlusion and no dirt/moss band where wall meets ground, so even a perfectly
   fitted wall reads as "set on top of" the ground, which is exactly the floating impression. The ground shader also does not tint the soil under pads
   (`Palette::color` receives the levelled amount but it is only used for a colour tweak).

The camera height (eye `ground + 1.66 m`, near plane 0.065 m) is **not** a cause.

**Fix, in order, all runtime-free or nearly so:**

| # | Change | Where | Cost |
| --- | --- | --- | --- |
| F1 | Bury a footing in the kit: extend the lowest ring of every pad building down to y = −0.8 m with a stone/earth plinth following the footprint (bake step); keep existing deeper footings. Optional runtime fallback: a tiny prism per building to the lowest ground sample under its footprint, cached by `(kind, tier, depth bucket)`. | `tools/assets/native-building-kit.ts`, `bake-building-kit.py`; fallback in `scene.rs::BuildingArt::spawn` | 0 GPU; +24–100 triangles per building; +0 draw calls (same material) |
| F2 | Make the pad match the building: compute `r0` from `footprint(kind, tier)` (and a per-kind extents table from the kit bake, written next to the glb), not `d.r`; widen the shoulder to ~5.5 m for sizeable buildings. **This changes `game-core` terrain, so it affects saves, replays and multiplayer hashes**: put it behind the world-level versioning flag the build-time work already uses, or limit it to the render side (F1 covers the gap visually without touching the simulation). | `game-core/src/lib.rs` `pad_inner`, `height_layers` | 0 GPU; terrain regeneration cost unchanged |
| F3 | Mask the displacement: in `near_tile`, compute weight 0 inside each pad's `r0 + 1` and along roads (data is already available through `Ground` + `world`), fade to 1 over 2 m. | `terrain.rs::near_tile`, `update_lod` | 0 GPU; small CPU at tile creation |
| F4 | Resample the near tile from the true surface: fill near-tile heights with `World::terrain_region` at `STEP/subdivisions` on the background thread (the same call already used for the 2.5 m grid) instead of interpolating corners. Alternatively, keep the mesh and switch the eye/walk height to `Ground::height` (the drawn surface) plus bridges/walls (one-line change in `close_camera.rs::travel` and `safe_start`). Do the cheap one first. | `terrain.rs`, `close_camera.rs:349,384` | F4-eye: 0. F4-resample: Medium 4x vertices in 22 m radius ≈ +20 k vertices, ~0 ms GPU; CPU a few ms once per tile |
| F5 | Grounding at Low/Medium: (a) bake ambient occlusion into kit vertex colours / the existing ARM texture channel R and darken the lowest 0.4 m (dirt/splash band, ground-contact gradient) in `building_surface.wesl`; (b) a batched "contact blob" quad ring under each building and large prop (one mesh, one material, multiplied, no shadows); (c) auto dirt/gravel tint under pads in `Palette::color`. | `building_surface.wesl`, `terrain.rs::Palette`, kit bake | ~0.05–0.15 ms at Medium (est.); 1 draw call for blobs |

Expected result: walls visibly bite into the ground at every tier, with F1 + F5 alone (no sim change). Order: F1, F3, F5, then F4-eye, then F2.

**Verification:** (1) a `cargo test` in `flanders-bevy` that, for every kind/tier, samples the ring of the kit footprint (from the bake's extents table) at 0.25 m
and asserts `pad_h − Ground::height(sample) ≤ 0.05 m` (before F2 it should list Graveyard, Infirmary, Plaza, Fishing hut, Garden, Park; after, nothing) and
`|height_at − Ground::height| ≤ 0.03 m` inside pads and on road edges; (2) a `--walk` capture flag placing the camera in Walk view at a given building
(add it in Phase 0) with a fixed shot per kind; (3) before/after screenshots at Low, Medium, High.

### 3.2 Birds fly lower when the terrain is lower

**Root cause** (`crates/flanders-bevy/src/birds.rs:244-246`):

```rust
let floor = ground.height(flock.at).unwrap_or(0.0).max(0.0);
let y = floor + flock.height + (w * 1.3).sin() * 0.6 + ...;
```

Each frame the flock's height is `terrain height under the flock's centre + a fixed 30–60 m`. The flock therefore follows the terrain profile: it dips in
valleys, rises over hills and ridges (up to +50 m on mountain ridges), and over water `floor` is clamped to 0. Two secondary effects: `Ground::height` returns
`None` outside the 385x385 grid (about ±480 m), where `unwrap_or(0.0)` drops the flock to sea level at the edges of the area it flies over; and the whole
flock shares one `floor`, so it rises and falls as a block.

**Fix:** fly at a fixed altitude above a constant datum, and only ever lift (smoothly) to clear high ground.

```rust
// Sky resource: add `datum: f32`, set once from `scene.centre_height()` (the village ground), or 0.0 for "sea level"
// Flock: add `altitude: f32` initialised to datum + flock.height in spawn().
let target = (sky.datum + flock.height)
    .max(ground.height(flock.at).unwrap_or(sky.datum) + CLEARANCE); // CLEARANCE ~ 20.0, only matters over mountains
flock.altitude += (target - flock.altitude) * (1.0 - (-dt / 5.0).exp()); // slow easing: no bobbing with the terrain
let y = flock.altitude + (w * 1.3).sin() * 0.6 + if flock.gull { 0.0 } else { row * 0.3 };
```

Choice of datum: the village ground (`WorldScene::centre_height()`, constant per village) keeps "30–60 m above the village" whatever the surrounding terrain does;
sea level (0) is also constant but makes birds low over a village on a 20 m hill. Recommend the village datum. Gulls over water keep the same datum (they were
already 30–60 m above sea level).
Cost: nothing. Verify: a unit test of the pure function (flat flock altitude over terrain heights −5…+50) and a 60 s capture sequence over a hilly seed
showing constant altitude, and a flock crossing a ridge lifting smoothly.

---

## 4. Ranked list of changes

Estimates marked *(est.)* are not measured; budget baseline is Medium at ~22 ms on a Radeon 860M, 1080p. Gain: 1–5 perceived realism per cost. Risk: L/M/H.
"Pays for itself" says what recovers the cost; the performance session owns the recovery items (coordinate).

### Tier A: free or nearly free (do first)

| ID | Change | Visual gain | GPU / CPU / memory / download | Risk |
| --- | --- | :-: | --- | :-: |
| A1 | Floating fix F1–F5 (section 3.1) | 4 (first person) | ≈0 / ≈0 / +small / +kit size ~0 | L (F2: M) |
| A2 | Bird altitude fix (3.2) | 2 | 0 / 0 / 0 / 0 | L |
| A3 | Light grade matching the pictures: lower default sun for the day shots (35–45°), warm sun colour (~4500–5500 K), cooler sky fill, stronger shadow softness, aerial haze/fog tint from the sun on Medium (`DistanceFog` with directional inscatter) | 4 | Medium +0.05–0.15 ms *(est.)* / 0 / 0 / 0 | L |
| A4 | Baked AO everywhere (kit vertex AO, ARM.r, contact blobs) so Low/Medium get the "grounded" look that SSAO gives High | 4 | ≈0.1 ms *(est.)* / 0 / 0 / +10% kit size | L |
| A5 | Fix the `ruined-arch` panel exit and add `--walk` / reference-matched shots to the harness (section 9, Phase 0) | enabler | 0 | L |

### Tier B: surfaces (baked detail instead of geometry)

| ID | Change | Visual gain | Cost | Risk |
| --- | --- | :-: | --- | :-: |
| B1 | High-poly to low-poly **bake** for masonry: generate irregular-stone walls/arches/voussoirs in Blender (geometry nodes or script, 0.5–2 M triangles), bake normal + AO + curvature + height onto the kit's low-poly walls (2K atlas per material family). Same technique that makes pictures 4–7, 10 look deep. | 5 | Runtime: textures only (2K: 3 maps x 5.6 MB BC7/BC5 = 17 MB VRAM per family); GPU +0.2–0.4 ms *(est.)*; download +50–150 MB total; build time is the cost | M (art tuning) |
| B2 | Weathering layer in `building_surface.wesl`: moss/ivy-stain/soot/wet-band driven by vertex-colour masks and world-space noise, per-instance seed (extends the existing `SurfaceFinish`) | 4 | +0.2–0.35 ms *(est.)* (2 extra samples) / 0 / 0.5 MB / 0 | L |
| B3 | Parallax fade: keep Relief only < 15 m (distance-faded in the extension shader; today it applies to every sample on High/Ultra) and on stone/cobble/roof only; Medium gets none | 3 | **saves** ~0.5–1.5 ms on High *(est.)* | M (needs a shader extension; engine parallax has no distance fade) |
| B4 | Decal budget: door wear, cart ruts, crate shadows, scorch (`ClusteredDecal`) capped at 64 visible; cost grows with overlap, not count | 2 | +0.1–0.3 ms High *(est.)* | L |
| B5 | Ivy: instanced meshes of ~120 triangles on walls (placement by kit "ivy slots"), < 40 m only | 4 | +0.05–0.1 ms; +1 MB | L |

### Tier C: ground and vegetation (the second biggest gap, and the biggest cost)

| ID | Change | Visual gain | Cost | Risk |
| --- | --- | :-: | --- | :-: |
| C0 | **Pay-for step first:** cut forest overdraw. Leaf cards dominate close-view cost (the 97–120 ms captures). Ideas in order: cast shadows only from LOD ≥ 1 meshes; lower LOD0 distance on Medium; fewer, larger cards at LOD0/1; stop drawing LOD0 inside the shadow pass; alpha-hash→alpha-test with a depth prepass for trunks. Needs a profile (the other session) | 0 now, buys headroom | target −2…−4 ms at Medium close views *(est.)* | M |
| C1 | Terrain shader: height-blended splat (pebbles show through thin grass), triplanar on slopes > 35°, gravel/compacted-earth path material, leaf-litter and mud layers, soil darkening around pads | 4 | +0.3–0.6 ms Medium *(est.)* (use early-out on weights; the terrain arrays at 512 px already exist) / 0 / +15–60 MB by tier | M |
| C2 | Scatter: pebbles, sticks, dry tufts, leaf litter, small flowers, fern clumps, dead logs (pictures 4–7); GPU-instanced per 60 m tile, built on a background thread, density by tier | 4 | +0.3–0.8 ms *(est.)* for 20–40 k instances in view; CPU ≈ 0 after build; +10 MB | L |
| C3 | Understory and garden plants: hedges (clipped boxwood beds as in 2–3), shrubs, flower beds, ferns, bramble, reeds; 8–15 species at 150–1500 triangles with 3 LODs | 4 | instanced: +0.2–0.4 ms *(est.)*; +20 MB | L |
| C4 | Tree quality at close range (not LOD0 triangle count): per-species normal/translucency, shaded-from-inside leaf-card normals (spherical normals), colour variation, dead and dry-leaf variants | 3 | ≈0 (normals) | L |
| C5 | Water details for ponds/fountains (shallow depth tint, rim wetness, ripples) | 2 | 0.05 ms | L |

### Tier D: props and structures (largest content item)

| ID | Change | Visual gain | Cost | Risk |
| --- | --- | :-: | --- | :-: |
| D1 | **Prop library** (picture 1, 11, 12): crates, barrels, sacks, baskets, jars, planks, lanterns, signposts, fence/gate pieces, stall cloth, benches, buckets, handcarts; ~60 props at 150–1500 triangles, 2 LODs, one shared 2K atlas (albedo+normal+ARM). Generate in Blender with bevel/lathe/array/cloth-bake scripts; supplement with CC0 (Poly Haven). Placed by rules from the stock the core already knows (`stores`) and around buildings/markets | 5 | one atlas ≈ 17 MB VRAM (2K BC7/BC5); GPU +0.2–0.5 ms *(est.)* for ~3–5 k props in view with per-tile static merging; CPU +0.3 ms once (placement) | L |
| D2 | Modular stone/timber kit rework: porches, steps, lanterns, thick roofs, hedged courts, fountains, arcade columns, arches (pictures 2–3, 9); LOD0 20–60 k, LOD1 5 k, LOD2 0.8 k, impostor (the pipeline exists; phase 12 already lists per-building detail) | 4 | Medium draws LOD1 (≤ 5 k per building); High LOD0 only < 40 m; download +100–300 MB | M |
| D3 | Cobble/gravel ground bases and road materials with parallax in the first 12 m only | 3 | +0.1 ms | L |

### Tier E: people (section 5), Tier F: lighting extras

| ID | Change | Gain | Cost | Risk |
| --- | --- | :-: | --- | :-: |
| E1 | New authored base mesh, 24-bone rig, outfits, atlas, LOD0 11–14 k / LOD1 4.5 k / LOD2 1.5 k / LOD3 450 | 5 | see 5.4 | H (art) |
| F1 | Night lights, lit windows, torches: exist (`night.rs`); polish only | 2 | — | L |
| F2 | Reflection probe at courts/markets, irradiance volume per village tier (Bevy `LightProbe` already used in `night.rs`) | 2 | +0.1–0.3 ms High | M |
| F3 | Optional: baked lightmaps for static kit on Ultra only (Bevy 0.20 has lightmaps and mixed lighting) | 3 | memory +100 MB | H |

---

## 5. Characters

### 5.1 Where they stand

| Item | Today | Gap vs picture 8 |
| --- | --- | --- |
| Mesh | 4,940 / 1,856 / 692 triangles, lathe-style limbs | no neck, shoulders, hands, feet shapes; blocky read |
| Rig | 11 joints | cannot bend spine/neck, no hands (props are parented to an entity `hand`), no toes |
| Surfaces | 6 vertex-coloured fabrics, photo cloth overlay on High/Ultra | flat colour, no faces, no hair cards, no fabric detail |
| Clothing | baked into the body (tunic as a lathe), hats as separate meshes | no layering (hood, belt, apron, hose, boots), no drape |
| Animation | 30 clips, graph blending, foot IK, VAT for far crowds | good; will need retargeting to the new rig |
| Cost knobs | 3 LODs, `Actor.distant`, people group in `RendererOptions` | fine |

### 5.2 Target

* **Rig:** ~24 game bones: root, pelvis, 2 spine, neck, head, 2 clavicles, upper/lower arms, 1 hand bone each (thumb optional), thigh/shin/foot/toe. No face
  bones and no blendshapes in crowds (cost); four head variants per sex instead. Keep the existing clip names so `character_art.rs` retargets by bone name.
* **Mesh:** an authored base body (men, women, child, elder) and **merged outfit meshes**: tunic + hose + boots + belt + hood combined with the body into
  one skinned mesh per role (peasant, craftsman, merchant, noble, monk, soldier types: ~20 roles x 2 sexes), body surface under clothes removed. One draw per
  actor, no runtime layering. Hair as 2–3 alpha-test card meshes (≈300 triangles), hats stay separate.
* **Textures:** one 1K atlas set per role family: albedo with tint-mask in alpha (the tint palette selects cloth colours without creating materials, so
  actors batch), normal map with weave and stitching, ARM. Skin: 1K per 4 skin tones. Memory ≈ 6 atlas sets x 4.2 MB ≈ 25 MB.
* **LODs and distances:** LOD0 11–14 k triangles within 8 m (street and first person), LOD1 4.5 k to 25 m, LOD2 1.5 k to 60 m, LOD3 450 to 90 m, then the
  existing VAT path beyond 80–90 m. Shadow casters use LOD ≥ 1 and stop casting past 40 m.
* **Animation cost:** a Bevy animation player drives one entity per bone, so CPU grows with bones x actors: 11 → 24 bones is ~2.2x per actor. Keep the
  full-rig set small: ≤ 60 actors at full rate within 25 m, 30 Hz tick for 25–60 m (staggered by actor index), nothing beyond (VAT, 0 CPU). Budget
  ≈ 0.4–0.8 ms CPU for the full set *(est.)*; measure with the existing benchmark.
* **Draw cost:** each skinned actor is its own draw with its own joint matrices, so draw calls scale with visible actors, not with triangles. Triangles:
  60 x 12 k worst case = 0.7 M at LOD0 is acceptable on High, too much for an iGPU: tiers below.

### 5.3 Where the base mesh comes from (honest)

A script that assembles limbs from profiles (what `bake-people.py` does) tops out at a "good stylised mannequin": it cannot produce believable hands, faces or
cloth folds. Options, in order of recommendation:

1. **A CC0 base plus our own clothing.** Candidates to check (licence must be re-read at the time; I did not verify): Quaternius human base characters (CC0),
   Kenney characters (CC0), MakeHuman output (CC0 export licence). Use the base's mesh and skin weights, retopologise to the LOD budget, author medieval outfits
   in Blender (modelling is scriptable for tunics and hose; hoods and drapes need hand work), bake normal maps from a high-poly sculpt. About 3–5 weeks of
   focused work for the base roles; each added role is ~1–2 days.
2. **An artist** for the base mesh, faces and 5–6 hero outfits (soldier, noble, monk, merchant, peasant man/woman). Faster and better; costs money.
3. **Procedural only** (the current route): cheap, keeps the repository self-contained, but will not close the gap to picture 8. Not recommended as the end state;
   fine as a stop-gap (Phase 5.0 below: proportions, neck and hands, 8 k triangles).

### 5.4 Budgets per tier (people group)

| | Low | Medium | High | Ultra |
| --- | --- | --- | --- | --- |
| Model | existing rigid/low LODs | new LOD1/2 only (LOD0 never) | LOD0 < 8 m | LOD0 < 14 m |
| Full-rig actors | 20 | 30 | 60 | 120 |
| VAT beyond | 30 m | 45 m | 80 m | 100 m |
| Texture | 512 | 512 | 1K | 1K + detail normal |
| Hair cards / faces | none | cards LOD1 | cards + 4 faces | cards + 4 faces + eye shader |
| Casting shadows | none | < 20 m | < 40 m | < 60 m |
| Foot IK | off | off | on < 25 m | on < 40 m |

---

## 6. Assets: what code can do and what needs art

| Need | Code / generated in this repo | Needs sourced or hand-made art |
| --- | --- | --- |
| Terrain materials, ground layering, triplanar, height blend, scatter rules | yes (shader + Rust) | texture sets (Poly Haven / ambientCG CC0) |
| Stone masonry depth (pictures 4–7, 10) | procedural high-poly in Blender, normal bake, kit LODs | final hand tuning of arches/ruins |
| Props (picture 1, 12) | Blender scripts for crates, barrels (lathe + hoops), baskets (weave), sacks (cloth-bake), jars, signposts | optional CC0 additions |
| Trees, shrubs, hedges | leaf-card trees exist; hedges and shrubs generated; dead trees generated | species-accurate sculpt for hero trees |
| Weathering (moss, ivy, soot) | shader masks and instanced ivy | ivy cards textures (CC0) |
| People | rig retarget, outfit assembly scripts, LODs, VAT | base mesh, faces, hero outfits (CC0 base or artist) |
| Lighting grade, haze, AO | yes | none |
| Hand-sculpted ruin silhouettes (pictures 4–7) | no | artist time |

Honest ceiling: with code and generation alone, pictures 1, 9, 10, 11, 12 are attainable; pictures 2–8 reach a believable "close-up stylised
photoreal" on High/Ultra, not the pictures. GTA 6 needs photogrammetry or sculpting by teams, mesh-shader virtual geometry and ray-traced GI on a
discrete GPU; on a Radeon 860M at 22 ms this is outside what any plan can promise.

Download size: the shipped textures are 1.2 GB, mostly because uncompressed 4K sources and multiple sizes are shipped and compressed on the user's machine
on first use. Recommended: ship pre-compressed BC7/BC5 KTX2 with zstd (4K albedo ≈ 22 MB, 2K ≈ 5.6 MB, 1K ≈ 1.4 MB) per tier, download only the user's tier,
and stream 4K per hero family only on Ultra. Budget VRAM (shared memory on an iGPU): 1K textures across ~14 families x 3 maps ≈ 60 MB (Medium), 2K ≈ 235 MB
(High), 4K for all would be ~940 MB (too much; Ultra uses 4K for ~6 hero families, ≈ 400 MB).

---

## 7. Budgets per quality tier

Targets on the reference hardware; Low/Medium numbers are targets for the Radeon 860M at 1080p (today ~22 ms at Medium, so Phase 0 must find ~5 ms before new
content lands). Ultra has no budget by design.

| Knob | Low | Medium | High | Ultra |
| --- | --- | --- | --- | --- |
| Frame-time target (860M, 1080p) | ≤ 12 ms | ≤ 16.6 ms | ≤ 16.6 ms on a mainstream dGPU | uncapped |
| Texture size (kit/ground) | 512 | 1K | 2K | 4K (hero families), 2K rest |
| Kit LOD (dense / medium / impostor) | LOD1/2 only | LOD1 < 80 m | LOD0 < 40 m | LOD0 < 80 m, meshlets optional |
| Baked AO / contact blobs | on | on | on (+SSAO) | on (+SSAO High + contact shadows) |
| Parallax | off | off | stone/cobble < 15 m, 8 steps | < 25 m, 24 steps |
| Weathering layer | baked into textures | shader (2 samples) | shader | shader + decals |
| Decals (visible cap) | 0 | 16 | 64 | 128 |
| Props in view (draw budget) | 1 k merged | 2 k | 4 k | 8 k |
| Scatter instances in view | 5 k | 15 k | 40 k | 90 k |
| Grass | 4 k / 60 m | 9 k / 115 m | 40 k blades / 160 m | 120 k / 220 m |
| Trees (forest detail multiplier) | 0.55 | 0.8 | 1.0 | 1.45 |
| Understory (hedges, shrubs) | none | < 40 m | < 70 m | < 110 m |
| Shadows | none (blob) | 1K, 3 cascades | 2K, 4 cascades | 4K PCSS |
| AO | baked | baked | SSAO medium | SSAO high + contact shadows |
| Haze | distance fog | + sun inscatter | physical atmosphere | + volumetric light |
| People | section 5.4 | | | |
| Particles | 25% | 50% | 100% | 200% |
| Texture/geometry VRAM (est.) | 300 MB | 600 MB | 1.3 GB | 2.5 GB |

---

## 8. Keeping frame time flat

1. **Gate every step in numbers.** Same shots, same seed, three runs, report median p50 and p95 with `--benchmark 120 --warmup 60`. Medium may not regress by
   more than 0.5 ms per step, High by 1.0 ms; anything more must be paid for in the same PR. Because this machine is shared, compare A/B runs back to back and
   rerun when the GPU is busy; use the parent's Radeon 860M for the recorded numbers.
2. **LODs and distance rules everywhere.** Props, scatter, ivy, hedges, decals and parallax each get a hard distance and a per-tile cap. Hysteresis on every
   switch (the forest already does it: 58/43, 111/92 …). Use `VisibilityRange` (Bevy's HLOD with dither cross-fade) for props and kit pieces to avoid popping.
3. **Instancing and merging.** Bevy batches identical mesh + material automatically, so every prop uses one shared mesh handle and one atlas material. Static
   clutter inside a 60 m tile is merged into one mesh at tile build (props and scatter share the forest's background-thread tile builder); only
   interactive props stay separate entities.
4. **Baked detail, not geometry.** Stone and roof depth come from normal/height/AO bakes; geometry only where the silhouette needs it (arch openings, eaves,
   columns, steps). Vertex AO and curvature stored in the existing channels.
5. **Texture discipline.** Pre-compressed BC7/BC5 (+KTX2/zstd) only; one atlas per family; mip bias on low tiers; trim sheets and tiling detail normals for the
   rest; no unique 4K per building. Memory ceilings per tier in section 7.
6. **Overdraw first.** Alpha-tested foliage is the largest cost: shrink and cull cards, use depth prepass for trunks, avoid translucent particles over big
   areas, keep decals clustered.
7. **Shadows are the hidden multiplier.** Each new mesh class is drawn again in the shadow cascades. Props and scatter cast shadows only within 25 m (Medium) or
   40 m (High); people only LOD ≥ 1; grass never.
8. **Animation CPU.** Full-rig actor cap per tier; staggered ticks; VAT beyond; skip animation updates for actors outside the frustum.
9. **Render scale as the safety valve.** The slider exists (`render_scale.wesl`); document 0.85 + CAS as the Medium fallback if a step lands over budget.

---

## 9. Phased order of work and how to verify

Each step is small enough to review alone. "Gate" is the performance rule in section 8.

### Phase 0: ground truth and the two bugs (about 1 week of sessions)

| Step | What | Verify |
| --- | --- | --- |
| 0.1 | Bird altitude fix (3.2) | unit test of the altitude function; 60 s hilly-seed capture; no gate cost |
| 0.2 | `--walk X Z [kind]` capture flag, plus reference-matched shots: *aerial courtyard* (2–3), *eye-level ruin* (4–7), *prop yard* (1), *smithy 3/4* (9), *stall* (12), *street people* (8) at all four tiers; `--panel ruined-arch` exit fixed | the shots exist and run in CI-style script; p50/p95 table committed for Medium/High on the 860M |
| 0.3 | The footprint/pad and mesh-vs-exact tests from 3.1 (they fail before F1–F3) | tests list the failing kinds today |
| 0.4 | Floating fixes F1, F3, F5, F4-eye | first-person shots before/after at Low/Medium/High; zero ms gate |
| 0.5 | F2 (pad from footprint) behind the world version flag | game-core tests, replay hashes of existing replays unchanged with the flag off |
| 0.6 | Free the budget: forest overdraw (C0) coordinated with the performance session | Medium p50 −2…−4 ms on the close shot; recorded |

### Phase 1: grading, haze and baked AO (about 1 week)
A3 grade (sun angle/colour, fill, haze) at all tiers; A4 baked AO for the existing kit and the contact blobs. Verify: shots 2–3, 9 at each tier, side by side
with the references; ≤ 0.3 ms at Medium.

### Phase 2: props (2–3 weeks)
Blender prop generator + atlas (D1), loader, placement rules around `stores`, markets, farms, smithy; merge-per-tile; distance and shadow rules. Order: crates,
barrels, sacks, baskets (picture 1 first, the visible win), then lanterns, signposts, benches, stall clutter, then fences/gates. Verify: the prop-yard shot vs
picture 1, draw-call and frame numbers; ≤ 0.5 ms Medium.

### Phase 3: masonry and weathering (3–4 weeks)
B1 bake pipeline for one family (stone wall + arch) end to end, then roll to walls, bridge, chapel, courthouse and the court kit (arcade, fountain, hedged beds);
B2 weathering shader and B5 ivy; B3 parallax fade. Verify: the eye-level ruin shot vs 4–7; memory and download deltas recorded.

### Phase 4: ground and plants (3 weeks)
C1 terrain shader; C2 scatter (pebbles, sticks, dry tufts, litter); C3 understory and hedges; C4 tree shading; C5 pond rim. Verify: the aerial courtyard and
ruin shots; scatter caps tested at the budgets in section 7.

### Phase 5: people (5–8 weeks, depends on question 3)
5.0 stop-gap on the procedural route (proportions, neck, hands; 8 k triangles, 16–18 bones) if art is delayed. 5.1 authored base + rig + retarget of the 30 clips
(test: every clip plays on the new rig, foot IK still plants feet). 5.2 outfits and atlas with tint masks; 5.3 LOD3, VAT bake for the new rig; 5.4 faces and
hair cards. Verify: the street-people shot vs 8; actor-cap benchmark (60 actors, CPU ms, GPU ms) at each tier.

### Phase 6: Ultra extras (optional)
Probes, lightmaps for static kit, meshlets for the densest stone, detail normals. Only after Phases 0–5 meet their gates.

---

## 11. Round 2 (answers to your follow-up)

### 11.1 The crash: found, not a code bug

`--panel ruined-arch` (and the other Phase 11 landmark panels) needs scenes named `landmark-stone-ruin-N`, `landmark-fountain-*` etc. in
`flanders-buildings.glb` (`landmarks.rs:33,221`). The installed `assets/flanders-buildings.glb` is dated **2026-12-14** and contains **zero** `landmark-*`
scenes, because Phase 11 landed afterwards. The viewer prints `Missing scene landmark-stone-ruin-0 in flanders-buildings.glb; update the native assets` and then
exits through the generic `the native viewer exited with an error` (`main.rs:850`). The `courtyard` panel I captured ran with the same stale file and showed the
fallback placeholder, so it is **not** what Phase 11 now builds.
* **Fix for the machine:** refresh the assets (the rolling `assets` release was republished on 2026-12-17: `flanders-assets.tar.gz`, 629 MB) or bake the kit
  (`node tools/assets/bevy-assets.mjs --landmarks --kit PARTS.glb`, needs Blender; not installed here).
* **Fix for the code (small):** print the missing-asset message as the final error and a one-line "run the asset update" hint; better, have `ensure()` in
  `asset_pack.rs` compare an asset-pack version stamp (see 11.6) instead of only checking that the library file exists, so a stale pack is refreshed
  automatically.

### 11.2 Re-measured on the current assets (2026-12-21, round 3)

I downloaded the rolling `assets` release (`flanders-assets.tar.gz`, 628,806,546 bytes, SHA-256 `c68363…f1707` matches the published digest) into a separate scratch
folder and re-ran everything against it (`FLANDERS_ASSETS` pointed there; the installed assets and the shared `target` were untouched). The old installed glb was
from 2026-12-14 and predates Phase 11/12, so round 1 judged outdated art. Current pack: `flanders-buildings.glb` 582 MB (642 scenes, now including
`landmark-stone-ruin-0/1`), `people.glb` 4.8 MB, textures 439 MB (sources only; BC7/BC5 are made on first run), `fx`, `scenery`, `vegetation`.
* **The crash is gone** with the current pack (all four Phase 11 panels render: `courtyard`, `ruined-arch`, `shaded-lane`, `figures`).
* **What the new shots show** (High, shared GPU, so 54–114 ms p50 is noise-dominated; do not read them as a baseline):
  * `courtyard`: a slate-roofed arcade with carved stone columns, a stone fountain, raised planted beds, a gravel apron. Clearly better than the placeholder, but
    the roof edge and the benches are **blown out to pure white** (bloom/exposure on bright trim), the ground outside the apron is a flat green sheet with
    stamp-like grass tufts, the surrounding trees are faceted leaf-card blobs, the sun is high with short soft shadows, and the two people are peg-like mannequins.
  * `ruined-arch`: a real voussoir arch, stacked rough blocks, a stone-rimmed pond, logs, dry-grass tufts. Masonry reads well at this distance; it lacks
    deep mortar relief and moss/ivy in the joints, and again the people are the weakest element (cylindrical torso, blocky hands, no neck, spherical heads).
  * Overall versus the references: the **kit art is now within reach of pictures 9–12 and about half-way to 4–7**; the biggest remaining gaps are
    trees/ground/planting density, lighting/grade (flat, high sun, white clipping) and the people.
* **Kit footings, re-measured:** lowest vertex of kit-0 scenes (tier 0) is still only **−0.03 … −0.20 m for about 85% of kinds** (house −0.10, farm −0.16, bakery −0.09,
  market −0.08, plaza −0.05, graveyard −0.07 …). Deep footings exist only for farm-yard kind 2 (−2.9 m), gold mine 22 (−0.6), watermill 29 (−1.0), port 35 (−2.1),
  fishing hut 41 (−2.0), 23 (−0.47), 38 (−0.65). So F1 (bury a footing) is still needed.
* **Pad overhang, re-measured** (model radial extent past the flat disc `r0 = 1.15 r + 0.5`): Graveyard t3 **+5.4 m**, Plaza +2.7, Fishing hut +2.2–2.3, Graveyard t0
  +2.1, Smokehouse +1.3 (new), Bakery +1.2 (new), Library t3 +0.8, Fire station +0.6. The finding stands; Phase 12 slightly widened some buildings.
* Everything else in sections 1–3 stands. The `Missing scene` crash was only ever a stale install, which is why section 11.10 adds an asset freshness check.

### 11.3 Hardware tiers (updated: High is no longer pinned to the 1050 Ti)

| Tier | Target hardware | Reality check |
| --- | --- | --- |
| Low, Medium | this laptop, Radeon 860M iGPU: 8 CU RDNA 3.5, 512 shaders, about 3–6 TFLOPS depending on source, shared system RAM | no sourced bandwidth figure; depends on LPDDR5X vs DDR5; graphics share RAM with the CPU |
| High | **a mainstream discrete GPU with 6–8 GB** (class of GTX 1660 / RTX 2060 / RTX 3050 / RX 6600, roughly 5–9 TFLOPS); the plan no longer assumes the 1050 Ti | a real mid card justifies SSAO, 2K textures, 4 cascades and render scale 1.0 at 1080p |
| Ultra | RTX 5060 Ti 16 GB: GDDR7, 128-bit, 448 GB/s, about 23.7 TFLOPS FP32 (one source says 29), RT cores, DLSS | everything Bevy 0.20 offers fits |
| Minimum supported | GTX 1050 Ti 4 GB (about 2.1 TFLOPS, Pascal) | runs Low/Medium with the 1.5 GB cap; not a promise for High |

Budgets: Low/Medium ≤ 16.6 ms at 1080p on the laptop, graphics memory ≤ 1.5 GB; High ≤ 16.6 ms at 1080p on the mid card, VRAM ≤ 5 GB; Ultra 12 of 16 GB VRAM and a
60 fps floor at 1440p with DLSS Quality. I cannot run on the other cards from here, so every number is verified on the real hardware at the end of each phase.
Keep the per-group overrides, and add an **automatic first-run benchmark** (30 s fixed shot) that proposes tier and render scale per GPU/VRAM.

### 11.4 Is GTA 6 fidelity reachable on the 5060 Ti? No, but a lot is

**What caps it is not the GPU**, it is content and engine-level systems:
* GTA 6 is hand-authored by hundreds of artists over years: photogrammetry-grade materials, sculpted high-poly assets baked per object, thousands of unique
  props, motion-captured and facially animated characters, bespoke lighting per area. No generator, script or CC0 library reproduces that volume or consistency.
* A real-time open-world title at that level uses virtual geometry everywhere, GPU-driven culling, ray-traced or probe-based GI, a streaming system and a large
  engine team. Bevy 0.20 offers pieces (meshlet/virtual geometry, occlusion culling, Solari ray-traced GI with DLSS Ray Reconstruction, volumetrics, PCSS, SSR,
  clustered decals) but **meshlets and Solari are experimental**, need the NVIDIA SDK/feature builds (the repo already has `nvidia` and `ray-tracing` features),
  and Solari currently needs StandardMaterial equivalents of our custom materials.
* A 5060 Ti at 1440p has ample compute for a *stylised-realistic* look: path-traced-style GI on the static village, 4K hero textures, millions of triangles of
  kit LOD0 through meshlets, dense scatter, 40k-triangle hero characters with hair cards. What it cannot do is fill the world with that quality of content by itself.

**What "the utmost" looks like on Ultra (plan, in order of visual return per effort):**
1. Everything in section 4, at the top of each ladder (4K hero families, parallax 24 steps within 25 m, 128 decals, 90k scatter instances).
2. **Meshlets** for kit LOD0 and stone/roof pieces (feature `meshlets`, already wired in `ultra_render.rs`): lets the bake keep 150–500k-triangle masonry
   without LOD authoring on the hero buildings.
3. **Ray-traced lighting** (`ray-tracing` feature, Solari + DLSS-RR) for static GI and soft contact lighting: removes the need for baked AO/probes on Ultra and
   gives the long soft bounce light in the references. Risk: experimental, NVIDIA-only; keep SSAO/probes as the fallback path.
4. Hero characters: 30–40k-triangle LOD0 with hair cards, 2K body maps and eye shader inside 6 m (Walk mode and photo mode).
5. Photo-mode extras (already planned): depth of field, motion blur, DLSS, high-resolution capture.
Honest ceiling: this reaches "very high-end stylised photoreal at eye level in curated spots" (pictures 1–12 quality), not GTA 6 as a whole.
Per-tier budgets for Ultra: no frame budget by definition, but set a floor of 60 fps at 1440p+DLSS Quality on the 5060 Ti as the acceptance test.

### 11.5 CC0 character bases (decision: Quaternius base approved)

Decision 2026-12-21: **build the characters on the Quaternius Universal Base Characters** (CC0), with our own Flemish outfits on top. Re-check the licence text at download
time and keep a `SOURCES.txt` beside the pack.

| Source | What | Licence found | Use |
| --- | --- | --- | --- |
| [Quaternius Universal Base Characters](https://quaternius.com/packs/universalbasecharacters.html) ([itch.io](https://quaternius.itch.io/universal-base-characters)) | 6 rigged game-ready bodies (male/female, 3 proportions), glTF and rigged .blend, about 13k triangles, humanoid rig | CC0 | **LOD0 body and rig** |
| [Quaternius Modular Character Outfits: Fantasy](https://quaternius.com/packs/modularcharacteroutfitsfantasy.html) | outfits for the base above (knight, peasant tags) | CC0 | starting point for clothing; re-skinned for medieval Flemish |
| [Quaternius Universal Animation Library](https://quaternius.com/packs/universalanimationlibrary.html) | animations on the same universal rig | CC0 | locomotion, idle, melee; work clips (hammer, saw, sow …) we keep authoring |
| [Blender Studio Human Base Meshes](https://wiki.blender.org/features/asset_system/asset_bundles/human_base_meshes/) (v1.4.1) | sculpt-grade stylised male/female, heads, hands, feet, eyes | CC0 | reference/sculpt source for hands, heads and normal-map bakes |
| [MakeHuman](https://static.makehumancommunity.org/about/license.html) / MPFB | parametric realistic bodies | base mesh CC0 since 2020; plugin code GPL; some community packs CC-BY | fallback for body variety (children, elders) if Quaternius lacks them |
| Poly Haven | 522 models, **no humans** (only busts/statues) | CC0 | statues and fountains only |
| Paid marketplaces | not CC0 | excluded | |

Pipeline: import the base into Blender, author outfit meshes (tunic, hose, hood, apron, boots, mail, tabard) and merge each role into one skinned mesh, sculpt and bake
normals, decimate to LOD1–3, retarget our 30 clip names to the universal rig, rebuild the VAT atlas. The first step (Phase 5.1) is to download the zip and inspect its
real file layout, bone names and clip names, which I could not do from search results alone. Children and elders are not confirmed in the base pack: check, otherwise scale
proportions with morph-free mesh variants or take them from MakeHuman.

### 11.6 Delivering the assets through GitHub (what exists, what to change)

What exists: `assets.yml` bakes everything on a GitHub runner (Blender, Playwright, Poly Haven downloads) and uploads `flanders-assets.tar.gz` plus its
SHA-256 to the rolling `assets` release (currently 629 MB, published Dec 14, refreshed Dec 17); `asset_pack.rs` downloads it only **when the model library file is
missing** (digest checked, 4 GiB cap, staged install). The native release workflow reuses the same bake.

Gaps for a much bigger, tiered, on-the-fly library:
1. **Single archive, all tiers.** Everything is one tarball and nothing re-downloads when it changes. GitHub documents a **2 GiB limit per release asset** and no
   limit on total release size or bandwidth (verify on the day), so the 4 GiB cap in the code cannot be reached by one asset anyway: split into packs.
2. **No version check** (the cause of the stale-glb crash).
3. **No per-tier download.**
Proposed design (small, testable steps; no binary files are ever committed to git):
* **Packs** as separate release assets, each < 1.5 GiB and independently versioned and hashed: `core` (kit LOD1/far, trees, textures 1K, audio, UI: needed to run),
  `kit-lod0` (dense geometry), `textures-2k`, `textures-4k-hero`, `characters`, `props`, `scatter`, `fx`, `ultra-meshlets`. Pre-compressed BC7/BC5 in KTX2 with
  zstd so nothing is compressed on the player's machine (cuts first-run time and removes the 1.2 GB uncompressed sources from the download).
* **Signed manifest** `assets.json` (pack name, version, size, SHA-256, tier needed, minimum game version), signed with the existing Ed25519 update key
  (`bevy-release-manifest.mjs` already does this for updates). The game fetches the manifest at start (few KB), compares with a local stamp and downloads only
  the missing or changed packs for the chosen tier.
* **On the fly:** download `core` first (game starts), then packs for the active tier in the background with HTTP Range resume, a progress bar in the menu, and
  a graceful fallback (the lower pack keeps drawing until the higher one is ready; the ladder in section 7 already falls back by texture size). Switching to
  Ultra triggers its packs only then.
* **Rolling vs immutable:** keep the rolling `assets` tag for development; each game release pins an immutable `assets-vN` tag so an old game never loads
  newer-format packs (the manifest carries `min_game`/`max_game`).
* **CI:** the bake already runs on a hosted runner without a GPU; normal/AO/curvature bakes in Blender run on CPU, slower but fine, and each pack is its own job so a
  failure in one does not block the rest. Cache Poly Haven downloads by hash. Keep source `.blend`/high-poly masters out of the repo (a private release or
  workflow artifact if you want them kept).
* **Cost to the player:** estimate (to confirm after the first bake) core ≈ 400–600 MB, 2K textures ≈ 250 MB, 4K hero ≈ 400 MB, characters/props/scatter
  ≈ 150–300 MB, meshlet geometry ≈ 300–800 MB: Medium ≈ 0.7 GB, High ≈ 1.1 GB, Ultra ≈ 2.5–3 GB total, each downloaded only when chosen.

### 11.7 "General feel everywhere": a dressing system, not hero scenes

You want the quality everywhere, with more detail, rather than three landmark scenes. That changes the method: do not hand-finish 52 buildings; build **systems that
dress every building and every patch of ground** so the detail scales with the village:
* **Material families** (stone, brick, plaster, timber, thatch, tile, slate, cobble, gravel, soil, grass, moss) each with a baked-masonry normal/height/AO set
  (B1) and the shared weathering shader (B2). Every building, wall, bridge and ruin draws from these, so one improvement lifts all 52 kinds and their tiers.
* **A data table of "dressing rules" per building kind**: props (D1) near the door and in the yard, planting (C3), ground patch under and around it (gravel,
  worn earth, litter), ivy/moss amount by age, wet band, lanterns, stock piles driven by the core's stock (already available). One table, one placement system,
  seeded by position (deterministic, presentation-only).
* **Settlement-wide dressing:** roads get edge wear, puddles in ruts, litter; fields get stage-correct crops and edges; forest edges get understory and dead wood.
* **Ruins and walls** use the same stone families so they match the villages.
* Hero scenes (Phase 11 courtyards, ruins) stay as acceptance shots, not as the target scope.
This also makes the performance budgets simple: everything is instanced, tile-merged and distance-capped by the same rules (section 8).

### 11.8 Walk (first person) is a core mode: what moves up

Because players will stand at 1.7 m eye height, eye-level quality is no longer a stretch goal; it becomes a gate for every phase.
* **Phase 0 additions (first):** `--walk` capture flag, walk-mode benchmark shot (street, farm edge, forest edge, shore), and the grounding fixes F1–F5.
* **Per-tier eye-level budget:** the forest is the dominant cost at eye level (the browser review measured 1.9 M triangles looking at the horizon); LOD must
  switch on projected screen size, not world distance, so the 69° eye-level camera at 1080p does not pay Strategy-view distances; keep the impostor band early.
* **Shadows tuned for eye level:** a tight first cascade (0–8 m) at full resolution, contact shadows or baked AO on Medium too, no re-draw of distant tiny props.
* **Terrain near the player:** 0.6 m resampled from the true surface (F4), no pad bumps (F3), scatter and grass within 25 m, footprints/dust decals.
* **Props and doors:** the player collides with props (cheap capsule against tile-merged static boxes), doors open, thresholds/steps are modelled, hanging signs and
  lanterns have correct lighting (point lights are expensive on High: use emissive plus baked probes).
* **People at 2 m** are seen close: this raises the priority of the character work and justifies LOD0 at 8 m (14 m on Ultra) with faces and hair.
* **Audio and animation:** footstep sounds by surface, head bob (exists), walk speed clamp, no popping at LOD borders (use `VisibilityRange` dither fades).
* **Acceptance:** every phase must include its Walk shots at Low, Medium, High, Ultra.

### 11.9 Updated phase order (replaces section 9's ordering where different)

0. Asset and game freshness checks (11.10); fix `ensure()` to compare versions; `--walk` flag and shots; re-measure kit footing; birds; grounding fixes (code part).
1. Asset delivery rework (11.6: packs, manifest, KTX2 pre-compression), because every later phase ships through it.
2. Grade, haze, baked AO, forest overdraw (pays for what follows).
3. Material families and the weathering shader (11.7), masonry bakes.
4. Prop library and dressing rules, ground and plants.
5. Characters on the Quaternius base (11.5).
6. Ultra: meshlets, Solari, hero characters, 4K hero textures.
First-run benchmark and tier proposal land with phase 1.

---

### 11.10 Keeping assets and the game up to date (requested)

**What exists today**
* *Game:* `update.rs` follows `releases/latest/download/latest.json`, verifies the Ed25519 signature, downloads the package for the platform in the background and
  installs it at the next start. `check_at_start` runs when "automatic" is on; the settings page has a manual button; a `news` line says when it is downloaded.
  It only works for **packaged** builds (an `install.json` beside the exe); a dev or portable build shows "Unavailable". It checks once per launch: a game left open for
  days never rechecks. `latest` excludes the tester prereleases (`--prerelease --latest=false` in `windows-prerelease.yml`).
* *Assets:* `asset_pack.rs::ensure` downloads the pack only if `flanders-buildings.glb` is **missing**. It never asks whether the installed pack is the latest. That
  is why an install from 14 December silently lacked the Phase 11/12 art and crashed a panel. A pack refresh is a 629 MB full download.

**Plan (each step small and testable)**
1. **Asset manifest `assets.json`** published next to the packs on the `assets` release (and pinned per game release, see 11.6): `pack_version`, `min_game`, and for each pack
   `file, version, size, sha256`. Signed with the existing update key (`SIGNED_PREFIX`, `verify_manifest`), so a hijacked release cannot push assets.
2. **Local stamp** `assets/.pack.json` written after a verified install (pack versions and hashes).
3. **Freshness check at start, on a background thread, never blocking the menu**: fetch the manifest (a few KB, via `releases/download/...`, not the rate-limited REST
   API), compare with the stamp, and show a status line next to the game update ("Assets up to date" / "Assets update available (84 MB)" / "Downloading … 37%").
   Offline or failing checks are silent and keep the installed pack. Optional re-check every 6 h while the game is open.
4. **Staged update:** download changed packs only, with Range resume, into `assets.next/`, verify digests, then swap in **before assets load on the next start**
   (the same trick as `install_staged()`); never replace files a running game has loaded. Keep the old pack until the new one verifies.
5. **Guard against stale installs:** the game declares `required_pack`; if the installed pack is older, `ensure` refreshes it at start (blocking with a progress
   screen) instead of drawing placeholders or crashing; the missing-scene error names the fix.
6. **Game updates, gaps to close:** (a) let non-packaged builds at least *report* "a newer version exists" (read `latest.json`, skip the install); (b) re-check every
   6 h and on returning to the main menu; (c) a Settings "channel" choice: Stable / Tester (prereleases); (d) show "Flanders X is available" in the main menu before it is
   downloaded, not only after; (e) tie the two: `latest.json` carries `min_assets`, the asset manifest carries `min_game`, so a new game never runs on an old pack and the
   reverse.
7. **Tests:** version comparison and manifest signature tests exist for the game; add the same for the asset manifest, a stale-stamp case, an interrupted download that
   resumes, and a hash mismatch that keeps the old pack.

### 11.11 Ray tracing as an experimental setting

Already in the code: Settings has a **Ray lighting** switch (`ray_lighting` in `renderer_options.rs`, `settings.rs:582,894`) that appears only when the viewer detects
support (`caps.ray_lighting`), is off by default, only takes effect on Ultra (`settings.rs:1243`), and turns meshlets off (`ultra_render.rs:131`). It exists only in a
build compiled with `--features ray-tracing` (Solari + DLSS Ray Reconstruction), which needs the NVIDIA SDK. Plan:
* Keep it **opt-in and labelled "Experimental"** with a one-line warning (NVIDIA RTX only, may glitch, needs restart), never on by default, never chosen by the tier benchmark.
* **Delivery:** because it is a compile-time feature, publish a second Windows build (`flanders-bevy-rt`, same assets) and let the settings switch say "restart into the
  ray-tracing build" (or detect and offer it). Check the DLSS SDK redistribution terms before shipping its DLLs; this is the open licensing point.
* **Safety:** if the previous start with ray lighting did not reach the menu, turn it off automatically and say so; fall back to SSAO/probes on any device-lost error.
* **Content cost:** Solari needs StandardMaterial equivalents of our custom materials (building, ground, forest); budget that as its own Phase 6 item, after the
  rasterised Ultra is done. Ultra's acceptance is measured with it off.

## 12. Decisions and remaining questions (2026-12-21, round 4)

**Decided by you:** tiers (laptop = Low/Medium, High = a mainstream dGPU, 1050 Ti not required, 5060 Ti = Ultra); general feel everywhere; no purchased packs; bigger
downloads accepted (Medium ≈ 0.7 GB, High ≈ 1.1 GB, Ultra ≈ 2.5–3 GB); GitHub delivery; Walk is a core mode; Quaternius base approved; **ray tracing is a low-priority
experimental task (last item, after everything else)**; Stable/Tester update channel is welcome; **default look is warm summer**; **touching the simulation is allowed**
(pad from footprint, F2, behind the world-version flag); game and asset freshness checks wanted.

**Coordination (checked with the performance session, PR 179, branch `claude/installer-performance-controls`):** it does **not** own forest overdraw, parallax fade or
shadow-caster LODs; those are this plan's. It edits `close_camera.rs`, `scene.rs` (`live_troop_poses`), `graphics.rs` (two lines), `settings.rs`, `main.rs`, `walls.rs` and the
installer; it does not touch `asset_pack.rs`, `update.rs`, `assets.yml`, `terrain.rs`, `birds.rs`, `pbr_textures.rs` or `forest.rs`. So: the eye-height fix in `close_camera.rs`
and any `graphics.rs` change wait until PR 179 merges, then rebase. Its Medium measurements on the 860M (1920x1111) change this plan's forest item:
* the forest fragment shader is not the cost (flat colour: 22.1 vs 22.4 ms); the cost is **geometry and overdraw**;
* halving Medium detail distances ≈ −2 ms, a 400 m draw limit ≈ −1 ms (both near noise), lowering render scale made things *slower* (upscale and sharpen cost what they save);
* untested idea with the most potential: a **depth prepass that matches the wind-bent tree vertex shader** (`enable_prepass` is false in `forest.rs`);
* the 16-bit HDR camera makes every full-screen pass (grade, upscale, UI) cost about 3 ms on this GPU: consider fewer full-screen passes at Medium.
So item C0 becomes: (1) forest depth prepass, (2) merge full-screen passes at Medium, (3) geometry/overdraw reduction, (4) only then render-scale tricks (which measured badly).
The perf session also reports the local assets folder is stale (`bevy-package.mjs` rejects it): the asset freshness check below addresses exactly that.

**Status after round 4 (commits on `claude/busy-feistel-3dac54`):** done: bird altitude (unit-tested), ground relief masked under buildings, a buried stone plinth under
every solid building (render-side F1; the baked footing in the kit is still better), asset freshness check, signed asset manifest (`assets.json` signed by
`tools/release/bevy-assets-manifest.mjs` in `assets.yml`, verified in `asset_pack.rs` with its own prefix; since rc.8 every build replaces an older pack at the start, and tester builds have the key too; needs the
`FLANDERS_UPDATE_KEY` secret on the Assets workflow), 6-hour game re-check. Not done, with reasons: **F2 (pad from footprint)** needs per-kind data for the overhangs, not a
formula, and game-core golden hashes must be re-baselined with the web port; **forest depth prepass**: the perf session found cost is geometry, and a prepass runs the vertex
work twice, so I expect it to *lose* at Medium: measure on the 860M with a throw-away before building it; **white clipping on trim**: bloom is already mild (0.06), the inputs
are above 1.0 under the Khronos neutral curve, so this belongs with the warm-summer grade pass, tuned by A/B captures, not guessed.

**Order of work now (replaces 11.9; ray tracing last):**
0. Done or in progress in this branch (see the commit list in the final report): bird altitude, relief masked under buildings, asset freshness check, 6-hour game re-check.
0b. Waiting for PR 179: eye height from the drawn ground (`close_camera.rs`), `--walk` flag.
1. F1 footing, F5 contact AO, F2 pad from footprint (flagged), forest depth prepass and pass merging (C0).
2. Asset delivery rework: packs, signed manifest, KTX2, tester channel switch.
3. Grade (warm summer low sun), haze, baked AO, bloom/exposure clipping fix (white roof edges and benches seen in the courtyard shot).
4. Material families, weathering shader, masonry bakes; props and dressing rules; ground and plants.
5. Characters on the Quaternius base.
6. Ultra: meshlets, hero characters, 4K hero textures.
7. **Last, low priority: experimental ray tracing** (11.11).

**Still open (small):**
1. Which card should be named as the High target (assumed 6–8 GB mainstream: GTX 1660 / RTX 2060 / RTX 3050 / RX 6600 class)?
2. Children and elders: if the Quaternius pack has none, OK to take them from MakeHuman (CC0 base) or scale proportions?
3. Ray-tracing build later: OK to ship a second `-rt` build once the DLSS SDK redistribution terms (not read yet) allow it?

*Method notes.* `graphify-out` is not in this worktree; queries ran against the main checkout's graph. Round 1 kit numbers used the stale 14 December glb; 11.2 replaces them
with the current pack. Web facts in 11.3 and 11.5 come from search results and must be re-read at adoption time (GPU compute figures differ between sources). Measurement
scripts (`bounds.py`, `overhang.py`, `overhang2.py`) and the screenshots are in the session scratchpad, not in the repository. Poly Haven counts come from
`api.polyhaven.com/assets?t=models` (522 models, none human). The downloaded pack lives in the scratchpad (`pack/x/assets`), outside the repository.

## Status log (autumn build)

- **Phase 5 (people), done with the free pack.** `tools/assets/people_base.py` dresses the free Quaternius
  "Superhero Male" body (CC0, 12.5k triangles, 65 joints) in hair, belt, tunic, hose and boots, merges its
  skeleton into our 11 joints, and `bake-people.py` still builds the clips and the VAT atlas. LOD1/LOD2 are
  decimated. The old hand-lofted body remains the fallback if the base is missing. Limits of the free pack:
  one male and one female body, five hairstyles, no children. Still open: the female body, children (scaled
  male), per-role outfits, close-up animation review, hat and prop socket alignment.
- **Phase 2 (props), first pass.** `props.rs` places crates, barrels, baskets and buckets (Poly Haven CC0)
  round finished stores, markets, bakeries, smithies, wells, fishing huts and builders' yards, Medium and up.
  Not yet checked in a framed capture.
- **Phase 4 (ground), first pass.** Scatter adds dry branches, dandelions, shrubs and loose stones.
- **Phase 1 (grade, haze, contact), done.** Lower sun peak and warmer daylight, sun-lit haze, soft contact skirts
  under solid buildings (`contact.rs`), albedo cap in the building shader.
- **Phase 3 (masonry), first pass.** Moss on sky-facing surfaces and rain streaks on walls (`building_surface.wesl`),
  parallax layers 12 to 8. Open: the Blender masonry bake, ivy, a real parallax distance fade.
- **Trim glare, fixed.** White blown-out edges on roof trim, planter boards and wall tops came from the wood
  anisotropy (strength 0.26) in `pbr_textures.rs`: with tangents derived on thin faces it gave overbright specular.
  Found by painting overbright pixels magenta in the building shader; albedo and metallic were not the cause.
  Anisotropy is now off; bring it back only with real tangents on the meshes.
- **Props, fixed and extended.** `props.rs` skipped every building whose status was not 0 (working), but houses are
  passive and idle stores report other values, so no prop ever spawned; crates now show. Homes and gardens also get
  clipped hedge rows (squashed shrubs). Hedges are placed (counted in a diagnostic) but not yet seen next to a house
  in a capture. The ground shader darkens a mud band at the waterline; not yet seen either.
- **Building lineup (dev world).** Settings, development: every building kind in a row of its own, one per tier,
  no enemies and no castle, with a river for the waterwheel, port and fishing hut. Cheat 16 lifts the border limit
  for it. Houses now reach tier 3: upgrades run in a second pass once everything else stands.
- **Polygon budget.** `tools/assets/bevy-kit-budget.mjs` reads triangle counts from `flanders-buildings.glb` and holds
  level 0 to 60k, level 1 to 30k and (once level 0 has 10k) 70% of level 0, the far card to 1.5k. 45 scenes are over
  today (the castle at 72k is the worst); `kit-budget.json` lists them as a ratchet: lighter is fine, heavier or new is a failure. CI runs it
  after the kit bake.
- **Profiling.** `--profile-gpu` with `--benchmark` prints GPU/CPU time per render pass. Overview of the lineup runs at
  about 7 fps (147 ms p50) with a 2 s hitch at p95; per-pass cost still to read.
- **Wall teeth and clouds, unverified.** The chunky cubes on wall tops are the kit's merlons (cubes 0.7 x 0.5 x 0.6),
  the same on High and Ultra. `buildings.ts` now makes them 1.0 x 0.9 x 0.5; needs a kit rebake (Blender, CI) to show.
  The cloud silver lining toward the sun is capped in `sky.wesl`; not seen in a capture. Bevy's error handler now warns
  instead of panicking (a despawned-entity command in the showcase walk view; cause not found).
- **Where the frame goes (lineup overview, High, ~140 ms).** `--profile-gpu`: `main_opaque_pass_3d` is the slowest pass
  (36 ms High, 50 Ultra, vs 14.5 on Medium), but it is not what limits the frame: relief steps, building texture size and
  anisotropy each changed nothing, and switching sun shadows off alone cut the frame to ~105 ms, shadows and the
  atmosphere env light both off to ~74 ms. So the frame is CPU/submission bound; shadow casters are drawn once per
  cascade. High now uses 3 cascades with a shorter reach (Ultra keeps 4); gain not separable from run-to-run noise
  (+-20%). Next: batch or cull casters per cascade, and look at what the env light costs on the CPU.
- **Frame cost, second look (village overview, High, fresh asset pack).** The env light's cost is GPU, not CPU: the
  atmosphere dispatch is 0.09 ms, but filtering the sky map into irradiance/radiance probes took ~10 ms a frame at 128².
  High and Medium now use 64² (Ultra keeps 128): irradiance 7.9 -> 2.5 ms, radiance 1.2 -> 0.6, downsampling 1.1 -> 0.5,
  lighting looks the same. On this view the frame is GPU bound after all: `main_opaque_pass_3d` is 75-105 ms of 130-165,
  and it did not move when the building level-of-detail distance was scaled by 0.25, 0.5 or 1, so it is not building
  triangles; terrain, forest, grass and figures are the suspects. Timings on this laptop vary +-20% run to run.
- **Wall teeth and cloud glare, checked.** CI rebaked the kit after PR 190 and the rolling `assets` pack carries it: the
  gate wall's teeth are slabs along the wall now. A sun-facing Ultra capture shows no blown-out cloud shapes.
- **Panel crash, fixed.** `--panel showcase`/`building-lineup` (and any start) panicked in bevy_ui `BorderRadius::resolve`
  about two runs in three. Cause: the window reports 0x0 for a frame at start-up (or when minimised), percent-sized
  panels with padding then get a negative size. UI layout now waits for a window with area (`window_size.rs`); six runs
  in a row without a panic afterwards.
- **Not started:** Phase 6, ray tracing.
