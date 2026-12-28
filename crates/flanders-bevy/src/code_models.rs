//! Buildings that came to the game after the models were drawn: they are made in code (prison.rs, cloth_hall.rs), of the
//! same stone, wood and tiles, and join the models when these are read. From then on they are buildings like the others.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    gltf::{Gltf, GltfMaterial},
    prelude::*,
    world_serialization::WorldAsset,
};

use crate::masonry::{Build, Of, SOLIDS};

/// A kind of building made in code.
pub(crate) struct Kit {
    pub kind: u8,
    pub tiers: usize,
    /// Makes one of its tiers, the front to z; the second one is for afar.
    pub raise: fn(usize, bool) -> Build,
    /// The painted textures that each part can have, the best first. (The two files of models do not hold the same ones.)
    pub names: fn(usize) -> &'static [&'static str],
    /// Where smoke rises from a chimney.
    pub smoke: fn(usize) -> Option<Vec3>,
}

/// What has no painted texture: metal and glass.
fn plain(part: usize) -> StandardMaterial {
    let (colour, metallic, perceptual_roughness) = match part {
        k if k == Of::Gold as usize => (Color::srgb(0.95, 0.72, 0.28), 0.85, 0.34),
        k if k == Of::Copper as usize => (Color::srgb(0.38, 0.59, 0.51), 0.1, 0.7),
        // (as that of the other models: by this the game knows a window, and lights it at night)
        k if k == Of::Glass as usize => (Color::srgb(0.13, 0.17, 0.2), 0.3, 0.2),
        _ => (Color::srgb(0.1, 0.1, 0.11), 0.5, 0.6),
    };
    StandardMaterial { base_color: colour, metallic, perceptual_roughness, ..default() }
}

/// Adds a kind of building to a file of models that was just read. `sources`: its materials by the name of their painted texture.
pub(crate) fn join(kit: &Kit, models: &mut Gltf, sources: &HashMap<String, Handle<GltfMaterial>>, known: &Assets<GltfMaterial>, native: bool, (scenes, meshes, materials): (&mut Assets<WorldAsset>, &mut Assets<Mesh>, &mut Assets<StandardMaterial>)) {
    let look: Vec<Handle<StandardMaterial>> = (0..=SOLIDS).map(|part| {
        let painted = (kit.names)(part).iter().find_map(|name| known.get(sources.get(*name)?));
        materials.add(painted.map_or_else(|| plain(part), bevy::pbr::gltf::standard_material_from_gltf_material))
    }).collect();
    let levels: &[(&str, bool)] = if native { &[("-kit-0", true), ("-kit-1", true)] } else { &[("", true), ("-lod", false)] };
    for tier in 0..kit.tiers {
        for &(level, fine) in levels {
            let mut world = World::new();
            let root = world.spawn((Transform::IDENTITY, Visibility::default())).id();
            for (part, shape) in (kit.raise)(tier, fine).parts.into_iter().enumerate() {
                let Some(material) = look.get(part).filter(|_| !shape.indices.is_empty()) else { continue };
                let mut mesh = shape.mesh();
                // (like the other models: it waits in ordinary memory until something shows it)
                mesh.asset_usage = if native { RenderAssetUsages::MAIN_WORLD } else { RenderAssetUsages::default() };
                world.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), Transform::IDENTITY, Visibility::default(), ChildOf(root)));
            }
            if let Some(chimney) = (kit.smoke)(tier) {
                world.spawn((Name::new("smoke"), Transform::from_translation(chimney), Visibility::default(), ChildOf(root)));
            }
            models.named_scenes.insert(format!("building-{}-{tier}-0-0-0{level}", kit.kind).into(), scenes.add(WorldAsset::new(world)));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_glass_is_lit_at_night() {
        let glass = super::plain(super::Of::Glass as usize);
        assert!(crate::building_surfaces::is_window(std::iter::empty(), &glass));
        assert!(!crate::building_surfaces::is_window(std::iter::empty(), &super::plain(super::Of::Copper as usize)));
    }
}
