# The look: towards a painted, toy-village style

The target is the soft, saturated, hand-painted look of a stylised village builder: chunky shapes, every stone and roof tile drawn as its own piece, warm light
with soft shade where things meet. Everything in Flanders is still made in code (no image files), so the work is in how materials are painted and lit.

Rule for every phase: **building tiers must stay as distinct as they are.** Tiers pick different materials (wood → half-timber → stone walls, thatch → tile → slate
roofs) and add geometry; the phases repaint those materials and soften shapes, but never change which material a tier uses. The village roof palettes
(`ROOFS` in `src/flag.ts`) tint the tile texture, so it must keep its terracotta average colour.

## Checking a change

`web/tools/lookshots.mjs` takes the same screenshots every time: the village from three angles, five rows of the building test hall (tiers left to right) and six
close-ups. Run it against two dev servers (the old code and the new) and compare.

```
cd web && npx vite --port 5173          # (npm run wasm first if the wasm is not built)
node tools/lookshots.mjs /tmp/shots-after http://localhost:5173/
node tools/lookshots.mjs /tmp/shots-nofx http://localhost:5173/ --fx=off
```

## Done

**Phase 1: colour and light.**
- `src/render/look.ts`: the colour grade, inside the tone mapping step every material already runs (no extra pass). The neutral tone curve (Khronos PBR Neutral)
  replaces ACES, which greyed every colour. Mid-tones get a little more saturation, pale surfaces ease back towards white (the materials were painted for ACES;
  without this, plaster went cream), highlights lean warm and shadows slightly cool. `GRADE` holds the numbers; `tests/look.test.mjs` checks them.
- `src/render/sky.ts`: exposure for the new curve (`EXPOSURE`), whiter sunlight.
- `src/render/post.ts`: optional image effects, reusing the scene pass's depth (no second drawing of the scene). *Soft contact shadows* (ambient occlusion at
  half resolution) and *Glow* (bloom on light far past white: lit windows, fires, sun on snow). Both are under Settings → Display → Image. On at High and Ultra,
  off at Low and Medium, so phones, tablets and integrated graphics keep today's cost. With both off, the scene is drawn straight to the screen as before.

**Phase 2: hand-painted building textures.** `src/render/painted.ts` paints the stone, dark stone, brick, Flemish brick, cobble, wood, dark wood, thatch, tile,
slate, plaster, daub and half-timber textures piece by piece at 512 px. Each piece has a lit upper edge, a shaded lower edge, a dark gap and its own hue drift.
A height picture drawn from the same shapes makes the normal map, so the bump follows the real pieces. The textures are seeded (the same on every load) and keep
the old layouts and average colours. Painting all of them takes about 0.7 s in a headless browser that draws on the CPU, less on a real graphics card.

**Phase 3: softer shapes.** `src/render/chamfer.ts`: a box with bevelled edges (the same 24 vertices as a plain box, 44 triangles instead of 12; the light blends
across the bevel, which reads as a rounded edge). `b.box` in `buildings.ts` uses it for every box big enough to show one (`bevelFor`: walls get up to 0.24 units,
beams a slight edge); small trim (quoins, joists, shutters, rafter tails) stays a plain box. Roof eaves are thicker (0.24, thatch 0.42) and the ridge beam is
bevelled. Across all building models this adds about 37% triangles (houses 54%); draw calls are unchanged, and distant houses still give way to the 18-triangle
proxies. `tests/chamfer.test.mjs` checks the shape is closed, wound outwards, the right size and textured like a plain box.

**Phase 4: ground, roads and fields.**
- Grass (`patchGround` in `src/render/groundtex.ts`): broad swathes of warmer and cooler green at every distance; close up, clumps with lit tops and shaded
  hollows, and now and then a small white, yellow or pink flower.
- Roads (`src/render/paths.ts`): a bump from the surface's own brightness, so cobbles, flagstones and gravel catch the sun close up. The textures themselves
  were already painted stone by stone and are pinned down by `tests/roadlook.test.mjs`, so they are unchanged.
- Fields (`painted.ts`, `farm` in `buildings.ts`): painted crops in place of flat colour: young shoots on the first field, ripe wheat, leafy greens and ploughed
  furrows on the fields a bigger farm adds. Painting the four adds about 0.25 s at load (CPU-drawn headless browser).
- Lawns and pastures inside building models (castle lawn and gravel, park, embassy garden, graveyard, pasture, charcoal turf) use `groundMaterial` from
  `groundtex.ts`: the terrain's grass shader (`patchGround`) on the model's own colour, sharing one detail texture, so they match the ground round them.

**Phase 5: snow on the village in winter.** `src/render/snow.ts`: one shader patch, added after any patch a material already has, whitens what faces up
(roofs up to about 55 degrees, the ground, tops of walls, beams, hay, fields, tree crowns) with a ragged, noisy edge; walls and steep faces stay bare, and the
baked shade of eaves and corners shows through. One shared uniform says how much (`snowCover(tick)`): it settles over the first day and a half of winter and
melts over the last two days and the first day of spring. Added to every opaque, non-glowing building material (in `B.add` and the shared set), the terrain and
the near tree crowns. Clones of a snowy material (colour variants, roof palettes, merged batches) keep the patch (`keepSnow`). `tests/snow.test.mjs` checks the
timing; `node tools/lookshots.mjs <dir> --winter` shoots full snow (`__game.setSnow`). Since Phase 8 the walls, fences and gates (the Walls mesh copies the
patches onto its double-sided clones), the scenery (benches, stalls, carts, crates: `props.ts`), bridges and spans, planted trees, rocks and clay hills, the
camps and army camps and the tunnel mouths take snow too, and the distant tree crowns get a cheap per-vertex version (the upper side of the crown whitens,
patchy from tree to tree). The test hall's floor is grass and takes snow like the rest.

**Phase 6: villagers.** In `src/render/crowd.ts`: a head 1.38 times bigger (raised a little off the collar), hats and helmets grown to fit, a torso 12%
rounder, and the same for the distant two-part figures. Only the part shapes changed: joints, gait, poses and the hats, tools and shields hung on them are as
before (`HEAD_SCALE`, `HEAD_LIFT`, `TORSO_ROUND`).

**Phase 7: painted ground, tall grass, eye-level camera.**
- Paint Ground (`src/painttool.ts`, core `paint.rs`, op `paint`): strokes `[x, y, half_w, half_h, rot, kind]` (half_h 0: a disc), eight ground kinds and Wipe. A Brush
  lays discs along a drag; Area drags a rectangle square to the view. A stroke that wholly covers an older one drops it, so the list stays short (at most 6,000).
  The strokes are part of the state hash only once a village has painted (a village that never painted hashes as before) and travel in snapshot layout I.
- `src/render/groundpaint.ts`: your village's strokes are drawn into a 1024² byte map (0.625 units a cell, 640 units round the hall) that the ground shader reads
  (four cells blended, edges roughened by the detail noise, a darker worn rim where bare ground meets other ground). Painted grass gets the grass treatment,
  painted bare ground the grit; flower meadow grows the flower dots thickly. Strokes outside the map (another village's) tint the vertex colours instead.
- `src/render/grasstufts.ts`: clumps of single-triangle blades within 70 units of the camera target (42 on Medium, none on Low), swaying in a vertex-shader wind,
  lit as if facing up so they read as part of the ground. They keep off what keeps the forest off (buildings, roads, fields), off non-green ground, water,
  steep slopes, snow and painted bare ground.
- `src/render/camera.ts`: the tilt goes down to 0.03 (was 0.18); at a low tilt the camera may come to 4 units and looks at a point lifted above the ground
  (`lookLift`), so the horizon is in the picture, and it keeps about eye height off the ground.
- Striped canvas (`canvasRed/Blue/Green/Gold` in `painted.ts`: billowed bands, stitched seams, weave, faded streaks and grime) on the market awnings and the
  generic awning; the produce under them is flat colour. Copper verdigris (`copper`: teal sheets, standing-seam ribs, bronze patches, pale streaks) is in the
  shared set (`m.copper`) ready for Phase 8. Colour variants of a patched material now keep the patch (`variantOf` copies `onBeforeCompile`). Tall grass is
  off while the building test hall is open (it grew through the platform).

**Phase 8: the concept-sheet items.**
- Weigh house (the market's design option, `case 28` in `buildings.ts`), one look per market tier: a wooden frame in the open with the scale hung from its
  beam; a covered stone yard on four pillars under tile; and a stone merchant's house under a copper roof with a copper-capped turret and the public scale
  in front under a copper pent roof. The copper is the verdigris painter, muted to a grey-teal so it does not out-shout the roofs round it. Burlap sacks
  (`SACK`) wait by the scale.
- Peddlers and goods (`props.ts`): a mule (`mule`), a two-wheeled peddler's cart under a hooped canvas cover with the mule in the shafts (`peddlerCart`) and
  goods piles of sacks, crates, a barrel and a basket of apples (`goodsPile`). A goods pile stands by every market and a peddler's cart by a grown one; the
  square in front of a hall of the third tier or better gets one of each. Signposts were already there (`signpost`, by the square).
- Miniature blur (`post.ts`, Settings → Display → Image → Miniature blur): a tilt-shift pass, sharp across the middle and softer to the top and bottom edge,
  as in a photo of a model village. Off by default and on no preset; it turns the image chain on by itself.
- Night light: window glass glows candle-orange (`WINDOW_LIGHT`, `WINDOW_GLOW` in `buildings.ts`) instead of cream, and the glow's threshold drops after
  dark (`PostChain.setNight`: from 3.2 by day, where only sun on snow passes, to 1.1 at night), so lit windows and lanterns get a soft halo.
- Copper as the top tier's mark: the palace's corner pavilions wear copper cupolas (the slate roofs stay slate).
- Fix: the bump on grass-shaded lawns in building models could give a NaN normal on a pixel seen edge-on (three's `perturbNormalArb` divides by a zero
  determinant there), and the glow smeared that pixel into a white cloud over the castle. `patchGround` now keeps the surface's own normal in that case.

### Phase 9: sky, clouds and the meadow in the village

- Copper on the other top tiers (`buildings.ts`): the cathedral's second tower, the hunting manor's turret, the citadel's central spire and the
  university's dome are copper, so the top tier reads at a glance across the village.
- Miniature blur at half size (`render/miniature.ts`, `MiniaturePass`): the picture is blurred across and down at half resolution (two 9-tap passes on a
  quarter of the pixels), then one full-size pass mixes it with the sharp picture by height on screen. It costs about a third of three's two full-size
  tilt-shift passes, so it suits phones.
- Night sky (`render/stars.ts`, `NightSky`): 2,600 stars that thin out towards the horizon and twinkle, a moon where the night light comes from
  (`Atmosphere.lightDirection`), and a dark blue glow behind them that matches the night fog at the horizon. All of it is drawn on the far plane and fades in
  once the sky has darkened (`Atmosphere.animateSky`, each frame).
- Cloud shadows (`patchGround`, `cloudShadows` in `groundtex.ts`): soft patches of shade a hundred-odd units across drift over the ground with the wind. They
  dim only the sunlight, so shaded ground stays green, and they are off at night. The noise is offset from the origin, where the hash is nearly flat and the
  first village stands.
- Meadow in the village: grass tufts now grow between the houses. Only the buildings' own clear discs (`Village.clearBase`) mask them, shrunk a little
  (`grassClear`), and not the felled-forest disc round the hall, which had kept a 150-unit circle bare. The levelled ground under buildings only turns to
  earth where the cut is deep (`terrain.ts`), so a lightly levelled village stays green instead of khaki.

### Phase 10: tower batteries and the showcase's streets

- Tower batteries (`case 3` options 4 and 5 in `buildings.ts`): the platform with the heavy crossbow or the cannon used to hang beside the tower on two short
  posts that stopped in mid-air. It is now built out from the top of the tower: its floor level with the walkway, its inner edge set into the wall,
  carried on three rows of stepped stone corbels (stone tiers) or on diagonal timber struts whose feet sit on the tower (wooden tiers), with a breastwork
  and merlons round it. The weapon stands on the platform and its barrel or bow reaches out over the breastwork.
- The showcase village has streets (`ModelApi.road`, `upgradeRoad`, laid with the road tool's own `lay_road`): a cobbled high street from the gate to the
  castle, a cobbled street round the castle, lanes out to the east and west towers, and outside a road from the gate over the drawbridge that forks round
  the moat towards the farms. Its towers are turned so their batteries face out.

### Phase 11: weather and life

- Cloud shadows on everything (`render/clouds.ts`): the noise moved into one module and is applied by the snow patch (so every building, wall, prop and near
  tree), the roads (`paths.ts`), the distant crowns (per vertex, `trees.ts`) and the grass tufts (one shade per clump), as well as the ground. Most of the
  daylight here is the sky's (the sun alone is a few percent of the picture), so a cloud takes the full amount from the sun and half of it from the sky.
  Smaller, sparser patches than in phase 9 (about a third of the land in shade).
- Wind (`WIND` in `clouds.ts`): the clouds drift with it, and chimney smoke and the smoke of fires lean with it.
- Worn ground (`render/wear.ts`): a 256 x 256 map of 2.5-unit cells round your hall counts where your villagers walk (`People.forWalkers`) and fades slowly
  (half in about six minutes); `patchGround` turns grass to trodden earth where it builds up, with a ragged edge, and thins the blades and flowers there.
  Cosmetic only: a loaded game starts with fresh grass.
- Birds (`render/birds.ts`): four flocks in loose V's cross the sky round the camera by day, dark birds over land and white gulls when a flock starts over
  water; wings beat and glide in the vertex shader. They roost at night and hide with the crowds setting.
- Morning mist (`render/mist.ts`): three faint layers of drifting noise just above the rivers' natural level, wrapping the low land round the rivers at dawn
  (`mistAt`: gathers before sunrise, gone by mid-morning; a new game starts on a misty morning).
- Grass tufts toned down: dimmer tips and a little less saturation, so they no longer read neon from eye level.
- Curtain walls (`towerPosts` in `wallgraph.ts`): stone walls no longer raise a tall post at every piece. Towers stand at ends, junctions, steps down to a
  lower tier or off a rampart (on the higher side only), and sharp corners (more than about 57 degrees, the sharpest first, kept two pieces clear of other
  towers, three for a gentler corner), so a corner rounded over several pieces or a round bastion is one sweep of wall. The rest are spread evenly, no more
  than five pieces apart; stair heads and pieces beside a gate stay plain. Between towers the walk and its battlements run on over a low buttress; where a
  plain joint bends, the runs are mitred (`segment`'s `mA`/`mB`: the outer face carried on, the inner cut short) so the wall turns as one piece. Posts
  are squared to the wall. A wooden palisade keeps a post at each piece.
- Wall batteries: a rampart's crossbow or cannon faces out of what the walls enclose (`insideSide` in `wallgraph.ts`: rays from the wall count crossings),
  not away from the town hall, so a bastion's flanks fire out of the bastion. It stands in the middle of the clearest stretch of walk on either of its
  piece's runs (clear of tower posts and gates), fires through an embrasure cut in the outer parapet, and its iron and bronze are drawn in a plain metal
  material (the wood texture was showing through the barrel). Stairs and hoardings use the same inside test.
- New battery models (`render/battery.ts`), on rampart walks and tower platforms alike: a bronze cannon turned on a lathe (cascabel, base and reinforce
  rings, chase, muzzle swell and a dark bore) on a garrison carriage (stepped cheeks with iron bolts, a bed and quoin, four trucks with iron tyres and
  hubs, cap-squares over the trunnions), with a pile of shot and a rammer; and a springald on a splayed trestle (iron pivot, grooved stock, an iron-bound
  bow head with tapering limbs swept back, the string drawn to the nut, a windlass, and a bolt with an iron head and three vanes). Their iron and bronze
  use a new painted `castmetal` texture (turning marks, hammer dents, casting pits, tarnish and bright scuffs; grey, tinted per part) with some
  metalness; wall pieces now carry their own normals so these smooth parts shade round.

### Phase 12: review fixes (`docs/archive/REVIEW-2026-12-04-look-and-speed.md`)

- The sawmill's saw is a round blade (`castmetal`, 18 teeth on its upper half, a wooden hub) half sunk in the bench through a slotted lip, with a log
  half sawn; the stacked boards beside it are `wood`, a little uneven, not white plaster boxes.
- Yard trees are the forest's own models (`render/treemodels.ts`, shared with `trees.ts`; `B.tree(type, scale, ...)`): the forester's saplings (scaled
  to about a metre), the park's oaks and birch, the graveyard's yews (conifers), orchard trees on farms, the plaza's corner trees and the castle's
  garden. No more ball-on-a-stick trees. They draw with one white vertex-coloured material (`foliage`), so they fold into the batches.
- The plaza is no longer a helipad: cobbles inside the kerb, a cross of flagstones between the road nodes, trodden earth round the kerb and wider where
  the roads come in, and a market cross on three octagonal steps in the middle (the fountain option takes the steps into its basin and the cross rises
  from it).
- Fewer draws (S2): the building batches fold surfaces whose shader patches do the same even when each material got its own copy of the patch (the
  snow patch and the plain ground patch name themselves, `PatchFn` in `snow.ts`; before, every material made in a model counted as its own surface),
  and the batch squares are 72 units instead of 36. The showcase's wide view went from about 1,093 draws to 770 (batched buildings 382 + 272 in the
  shadow pass to 180 + 145).
- The warm-up behind the loading screen (S5, `warmUp` in `main.ts`) also compiles a speck of every shared building material
  (`warmBuildingMaterials`), so a kind of building that is not on the map yet does not stall a frame the first time it is built.
- Autumn (`autumnCover` and `AUTUMN_GLSL` in `snow.ts`, one shared `uAutumn`): over the first half of autumn the broad-leaved crowns turn gold, orange
  and rust, each tree its own mix (picked by its position, the same near and far); conifers stay green (told apart by colour: their greens are bluer,
  blue/green above about a half). Materials of crowns say so with `userData.leaves` (the forest's near crowns, the yard trees' `foliage`); the distant
  crowns tint per vertex. The grass dries towards straw (ground patch and tufts). The leaves fall in the first days of winter.
- Falling leaves (`render/leaves.ts`): 120 small leaves round what the camera looks at, tumbling and drifting with the wind, all in the vertex shader on a
  lattice that repeats every 40 units (they stay put in the world and wrap round the camera). As many show as the autumn is deep; none from high up.
  Muted colours: bright ones against the sky read as confetti.
- A soundscape round the camera (`soundscape.ts` listens, `Sound` in `audio.ts` plays, four times a second): running water near rivers and the sea (a
  hiss with gurgles), the hum of a village with muffled voices and the odd cart, hammer on anvil at a working smithy, smelter or mint, axe and saw at
  the woodcutter, sawmill, forester and builders, a chisel at quarries, brickworks and mines, birdsong in open country by day, crickets and an owl at
  night, and a wind that grows as the camera rises (when the near sounds fade). All synthesised: no audio files.
- Stone on round towers (L4): `B.cyl` ran the texture round 3 r instead of the circumference, so a round tower's stones were twice as wide as the
  curtain wall's; it now runs round the circumference, a whole number of times where the cylinder is wide enough (so the seam matches).
- Thatch (L5): a weathered grey-brown straw instead of strong yellow, with more mottling.
- Water (L6): rivers and dug channels read their depth as about 2.4 times deeper for their colour (they are shallow, so they were the light shore
  colour from bank to bank: now a darker body), with a soft wet band at the bank, ragged with the ripple texture; all water takes the sky's colour at
  grazing angles (Fresnel).
- Photo mode (F9, `photo.ts`) gains a light slider (any hour from dawn to night; the game's clock takes the light back when photo mode ends) and a
  miniature blur switch, beside Save picture.
- Rain (`rainAt` in `snow.ts`, from the game clock like the snow: on some days a shower of a few hours, most often in spring and autumn, never in
  winter): the sun all but goes, a grey haze closes in (denser fog) and an overcast dome of the haze's colour hides the blue sky (`Atmosphere.rain`);
  streaks fall round the camera (`render/rain.ts`, lines on a repeating lattice like the leaves); surfaces get wet (`uWet` in the snow patch: darker,
  and glossier where they face up) in a few seconds and dry over a minute or so; and the soundscape gets a hiss and drops, and the birds go quiet.
- Archers on the walls in a raid (`defendWalls` in `render/army.ts`): the wall-walk guards take bows; each walks along its walkway to the point
  nearest the closest raider within 48 units (the second guard of a stretch a few points along), turns to it and looses an arrow every two seconds or
  so (`fx.arrowAt`). Only a picture, like the guards themselves: the core's battle does the fighting.
- Grime and moss at the foot of walls (`GRIME` in `snow.ts`, L4's remainder): the shared building materials say how they weather (`userData.grime`
  in `buildings.ts`: moss on stone and brick, grime on wood, timber and plaster), and each pixel measures its height above the real ground from the
  terrain's height texture (`setGround`, the same texture the water reads), so the band follows slopes and wraps round towers. A dark splash-back band
  up to about a metre, ragged at its top; on stone, moss in patches near the ground, more on the shady side, and faint vertical rain streaks on the
  faces. Snow and wetness lie over it. Curtain walls, towers, houses and the castle all take it.
- Ivy as a design option on stone walls (bit 7) and towers (bit 6), for two wood and purely for looks (`ivy.ts`): small leaves laid on the faces in
  ragged tongues climbing from the ground, thicker low down, lighter at the reaching tips, with bare stone between. Each wall piece grows it over its own
  half of the runs it joins, on both faces, and over the buttresses; a round tower all round but over the door. The leaves are drawn with the foliage
  material, so they turn gold and rust in autumn with the trees.
- Wall stairs (wall option bit 0) no longer use the wall's own masonry: a body of darker dressed stone (`stairMat`), an oak plank tread on each step
  and a timber railing on the open side, posts every few steps with a sloped handrail and a lower rail (`stairs` and `beam` in `walls.ts`).
  The flight ends in a landing level with the wall walk, from the post's footing to the end of the open stretch of the inner parapet (`STAIR_GAP`) and
  reaching back to the wall's face, with the railing running level along it; the guards' route comes up onto the landing (`top`) and turns onto the walk.

## Next

Ideas still open:

- Soft edges where the mist sheets meet rising ground (a depth fade, which needs the scene depth in the mist shader).
- Wear for rival villages too (one map per village, or a coarser shared one).
- Rain or a passing shower under the darkest clouds.
