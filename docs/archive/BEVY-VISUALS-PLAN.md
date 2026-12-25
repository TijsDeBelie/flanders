# Native visuals plan (Bevy 0.20)

> Superseded by [VISUAL-QUALITY-PLAN.md](../VISUAL-QUALITY-PLAN.md). Note: Poly Haven and ambientCG are now reachable from the cloud environment.

This is what Bevy 0.20 offers for a sharper, more realistic look, where the native client stands now, and the order to adopt it in.

## Where we stand

- Bevy 0.20.1 (current). There are four presets: Low and Medium match the browser, High and Ultra go further.
- The art comes from the browser's glb library. It has 58 PNG textures, all small: 37 at 512², 19 at 256² and 2 at 128². Of its 826 materials, only 98 have a normal map.
- `building_textures.rs` adds mipmaps and anisotropic filtering, but it does not raise the resolution.
- The ground's detail texture is procedural noise at 512².
- None of these are used yet: Atmosphere, environment-map lighting, screen-space reflections, volumetric fog, TAA, auto exposure and Solari.

The images on the Bevy 0.20 release page look crisp for three reasons: high-resolution PBR textures, physically based lighting (atmosphere, image-based light, reflections), and temporal anti-aliasing. Copying the browser art does not give any of the three.

## Lighting: no new assets needed

These work with the art we already have. Each goes behind High or Ultra.

1. **Atmosphere** (0.17 and later; PBR shading since 0.18) with the procedural sun disk. It gives a real sky, aerial perspective over distance, and sun colour that changes with the day/night cycle.
2. **EnvironmentMapLight**, generated in real time from the atmosphere. Image-based ambient light and specular, in place of the flat ambient term.
3. **Screen-space reflections** (physically based since 0.19) on the river and moats.
4. **Volumetric fog** with the sun as a volumetric light: morning haze and god rays.
5. **TAA**, plus contact shadows (0.19). DLSS when the GPU is NVIDIA.
6. **Auto exposure**, so that dusk and noon keep a balanced brightness.

## Textures: real resolution

1. Replace the 256–512 px atlases with **2K (High) and 4K (Ultra) PBR sets**: albedo, normal, roughness/metallic and AO, for each surface family (thatch, timber, wattle and daub, stone, roof tile, soil, grass, mud, water).
2. Compress them at build time with Bevy's **`compressed_image_saver`** feature (0.20). It writes BC7 for colour, BC4/BC5 for single- and two-channel maps and BC6H for HDR, with mipmaps. `BEVY_COMPRESSED_IMAGE_SAVER_ASTC` makes ASTC versions for Apple and mobile. This keeps 4K sets small in memory and on disk.
3. The ground: tile a 4K soil/grass/mud set and blend it with the existing splat map, keeping the procedural noise only for detail at a distance.
4. Low and Medium keep today's textures, so they still match the browser.

Sources: CC0 libraries (Poly Haven, ambientCG) or our own bakes. This cloud session cannot reach those hosts, so the sets have to be fetched or baked on a normal machine and committed, using Git LFS or a release asset.

## Solari (path-traced lighting)

Solari can be an optional **"Path traced"** preset above Ultra. It cannot be the default, for these reasons:

- It needs a GPU with hardware ray tracing. The wgpu features it requires include `EXPERIMENTAL_RAY_QUERY` and binding arrays. On other GPUs the preset has to be hidden.
- Only DLSS Ray Reconstruction denoises it, which is NVIDIA only and needs the DLSS SDK. Without that the image is noisy, including on macOS.
- Every lit mesh needs a `RaytracingMesh3d`, `Mesh::enable_raytracing` and exactly POSITION, NORMAL, UV_0 and TANGENT, with u32 indices. It must use `StandardMaterial`. Our custom ground, building, forest, grass and water materials would each need a StandardMaterial fallback while this preset is on.

The plan: do the lighting and textures first, because everyone sees those. Then add `bevy_solari` behind a cargo feature, with a fallback conversion pass that runs only when the preset is selected and the adapter reports ray query support.

## UI and plugins

- **App Settings** (0.19): `SettingsPlugin` together with `#[derive(SettingsGroup)]` resources can replace our hand-rolled `native-graphics.json` and `native-audio.json`.
- **bevy_ui_widgets / Feathers** (0.20): headless buttons, tabs, sliders, dropdowns and list views, plus contextual theming and `Val::Em`/`Val::Rem`. These should replace the deprecated `Interaction`/`Button` UI we use now, in the construction, realm, neighbours and menu panels. They add keyboard focus and accessibility, and a volume slider would replace the current key bindings.
- **Plugins**: each feature is already its own `Plugin` (audio, goals, menu, graphics…). A `FlandersPlugins` `PluginGroup` would make it easy to switch features off for headless tests and benchmarks.
