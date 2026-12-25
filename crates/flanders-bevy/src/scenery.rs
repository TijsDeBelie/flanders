//! The found models of small things: crates, barrels, stones and plants.
//!
//! Their pictures are photos of a thousand pixels without smaller sizes. They get those on another thread, at half the
//! size (on a crate of a metre more cannot be seen), and only then go to the graphics card.

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState, RenderAssetUsages},
    gltf::{Gltf, GltfLoaderSettings, GltfMaterial},
    prelude::*,
    tasks::{Task, block_on, poll_once},
};

const LARGEST: u32 = 512;

struct Reading {
    file: Handle<Gltf>,
    /// Its pictures being made smaller, once it is read.
    pictures: Option<Vec<Task<(AssetId<Image>, Image)>>>,
}

#[derive(Resource, Default)]
pub(crate) struct Scenery(Vec<Reading>);

impl Scenery {
    pub(crate) fn read(&mut self, server: &AssetServer, path: String) -> Handle<Gltf> {
        let file = server
            .load_builder()
            .with_settings(|settings: &mut GltfLoaderSettings| settings.load_materials = RenderAssetUsages::MAIN_WORLD)
            .load(path);
        self.0.push(Reading { file: file.clone(), pictures: None });
        file
    }

    /// Whether this one is still on its way.
    pub(crate) fn reads(&self, file: &Handle<Gltf>) -> bool {
        self.0.iter().any(|reading| reading.file == *file)
    }
}

pub(crate) struct SceneryPlugin;

impl Plugin for SceneryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Scenery>().add_systems(PreUpdate, follow.run_if(|scenery: Res<Scenery>| !scenery.0.is_empty()));
    }
}

fn follow(
    server: Res<AssetServer>,
    files: Res<Assets<Gltf>>,
    materials: Res<Assets<GltfMaterial>>,
    mut shown: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut scenery: ResMut<Scenery>,
) {
    scenery.0.retain_mut(|Reading { file, pictures }| {
        let Some(tasks) = pictures else {
            match (server.load_state(&*file), server.recursive_dependency_load_state(&*file)) {
                (LoadState::Failed(_), _) | (_, RecursiveDependencyLoadState::Failed(_)) => return false,
                (LoadState::Loaded, RecursiveDependencyLoadState::Loaded) => {
                    let Some(read) = files.get(&*file) else { return true };
                    *pictures = Some(crate::building_textures::prepare_beside(read, &materials, &mut images, LARGEST));
                    // The scanned leaves are nearly black in the light of this game.
                    let path = file.path().map(ToString::to_string).unwrap_or_default();
                    for index in 0..read.materials.len() {
                        if let Some(material) = server.get_handle(format!("{path}#Material{index}/std"))
                            && let Some(mut material) = shown.get_mut(&material)
                            && matches!(material.alpha_mode, AlphaMode::Mask(_))
                        {
                            material.base_color = Color::linear_rgb(2.6, 2.6, 2.6);
                        }
                    }
                }
                _ => {}
            }
            return true;
        };
        tasks.retain_mut(|task| {
            let Some((id, picture)) = block_on(poll_once(task)) else { return true };
            if let Err(error) = images.insert(id, picture) {
                warn!("A picture of the scenery was lost: {error}");
            }
            false
        });
        !tasks.is_empty()
    });
}
