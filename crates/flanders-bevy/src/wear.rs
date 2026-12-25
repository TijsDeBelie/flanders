//! Worn ground (tools/assets/src/render/wear.ts): where the villagers walk most the grass gives way to
//! trodden earth. A map round the hall counts the treading and lets it fade slowly, so a short cut
//! taken once leaves nothing, while the way between the houses and the well wears in over a few
//! minutes and grows back when it is not used. The ground shader reads it. Only a look: nothing here
//! is part of the game, and a loaded game starts with fresh grass.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    ground_material::GroundMaterial, scene::WorldScene, session::Session, simclock::SimClock,
    villagers::Village,
};

/// Cells per side and the size of one.
const SIDE: usize = 256;
const CELL: f32 = 2.5;
/// What a second of walking adds to a cell, and how much is left of the wear after a second.
const TREAD: f32 = 0.1;
const FADE: f32 = 0.998;

pub(crate) struct WearPlugin;

impl Plugin for WearPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, tread);
    }
}

struct Wear {
    corner: Vec2,
    worn: Vec<f32>,
    since: f32,
    image: Handle<Image>,
}

impl Wear {
    fn new(centre: Vec2, image: Handle<Image>) -> Self {
        Self {
            corner: (centre - CELL * SIDE as f32 * 0.5).round(),
            worn: vec![0.0; SIDE * SIDE],
            since: 0.0,
            image,
        }
    }

    /// Someone walks at this place on the map for `dt` seconds.
    fn tread(&mut self, at: Vec2, dt: f32) {
        let cell = ((at - self.corner) / CELL).floor();
        if cell.min_element() >= 0.0 && cell.max_element() < SIDE as f32 {
            let worn = &mut self.worn[cell.y as usize * SIDE + cell.x as usize];
            *worn = (*worn + TREAD * dt).min(1.5);
        }
    }

    /// Lets the wear fade; about once a second, while there is any, the map for the shader.
    fn update(&mut self, dt: f32) -> Option<Vec<u8>> {
        self.since += dt;
        if self.since < 1.0 {
            return None;
        }
        let fade = FADE.powf(std::mem::take(&mut self.since));
        if self.worn.iter().all(|&worn| worn == 0.0) {
            return None;
        }
        for worn in &mut self.worn {
            *worn = if *worn * fade < 0.002 { 0.0 } else { *worn * fade };
        }
        let bytes = self.worn.iter().map(|worn| (worn.min(1.0) * 255.0).round() as u8);
        Some(bytes.collect())
    }
}

fn tread(
    session: Option<NonSend<Session>>,
    village: Option<Res<Village>>,
    scene: Res<WorldScene>,
    clock: Res<SimClock>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    mut wear: Local<Option<Wear>>,
) {
    let (Some(_), Some(village)) = (session, village) else {
        return;
    };
    let centre = scene.ground().origin();
    let corner = (centre - CELL * SIDE as f32 * 0.5).round();
    if wear.as_ref().is_none_or(|wear| wear.corner != corner) {
        let mut image = Image::new_fill(
            Extent3d {
                width: SIDE as u32,
                height: SIDE as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            &[0],
            TextureFormat::R8Unorm,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::linear();
        let image = images.add(image);
        let grid = Vec4::new(corner.x, corner.y, 1.0 / (CELL * SIDE as f32), 1.0);
        for (_, ground) in grounds.iter_mut() {
            ground.extension.set_wear(image.clone(), grid);
        }
        *wear = Some(Wear::new(centre, image));
    }
    let Some(wear) = wear.as_mut() else { return };
    let dt = clock.delta_secs().min(0.25);
    if dt <= 0.0 {
        return;
    }
    for at in village.walkers() {
        wear.tread(at, dt);
    }
    if let Some(bytes) = wear.update(dt)
        && let Some(mut image) = images.get_mut(&wear.image)
    {
        image.data = Some(bytes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_way_wears_in_and_grows_back() {
        let mut wear = Wear::new(Vec2::new(100.0, -40.0), Handle::default());
        let (busy, once) = (Vec2::new(103.0, -38.0), Vec2::new(150.0, 20.0));
        let cell = |at: Vec2| {
            let cell = ((at - Vec2::new(-220.0, -360.0)) / CELL).floor();
            cell.y as usize * SIDE + cell.x as usize
        };
        wear.tread(once, 0.5);
        let mut last = Vec::new();
        for _ in 0..600 {
            for _ in 0..3 {
                wear.tread(busy, 0.1);
            }
            last = wear.update(0.1).unwrap_or(last);
        }
        assert!(last[cell(busy)] == 255 && last[cell(once)] < 20);
        // a step off the map does nothing
        wear.tread(Vec2::splat(1e5), 1.0);
        for _ in 0..4000 {
            last = wear.update(1.0).unwrap_or(last);
        }
        assert!(last.iter().all(|&worn| worn == 0));
        assert!(wear.update(1.0).is_none(), "fresh grass needs no new map");
    }
}
