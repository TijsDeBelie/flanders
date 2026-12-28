//! Worn ground (tools/assets/src/render/wear.ts): where the villagers walk most the grass gives way to
//! trodden earth. A map round the hall counts the treading and lets it fade slowly, so a short cut
//! taken once leaves nothing, while the way between the houses and the well wears in over a few
//! minutes and grows back when it is not used. The ground shader reads it. Only a look: nothing here
//! is part of the game, and a loaded game starts with fresh grass.
//! Far from the village there is a second map, laid where the camera looks at a camp or a fair.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use crate::{
    camp_layout::Camp, field::Camps, ground_material::GroundMaterial, scene::WorldScene, session::Session, simclock::SimClock,
    villagers::Village,
};

/// Cells per side and the size of one.
const SIDE: usize = 256;
const CELL: f32 = 2.5;
/// What a second of walking adds to a cell, and how much is left of the wear after a second.
const TREAD: f32 = 0.1;
const FADE: f32 = 0.998;
/// Half of the side of the map.
const HALF: f32 = CELL * SIDE as f32 * 0.5;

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

    /// Whether all of a camp lies on this map.
    fn holds(&self, camp: &Camp) -> bool {
        (camp.middle - self.corner - HALF).abs().max_element() + camp.radius < HALF
    }

    /// Someone walks at this place on the map for `dt` seconds.
    fn tread(&mut self, at: Vec2, dt: f32) {
        let cell = ((at - self.corner) / CELL).floor();
        if cell.min_element() >= 0.0 && cell.max_element() < SIDE as f32 {
            let worn = &mut self.worn[cell.y as usize * SIDE + cell.x as usize];
            *worn = (*worn + TREAD * dt).min(1.5);
        }
    }

    /// Soldiers have their camp here: they tread down all of its ground.
    fn camp(&mut self, camp: &Camp, dt: f32) {
        let last = SIDE as f32 - 1.0;
        let cell = |at: Vec2| ((at - self.corner) / CELL).floor().clamp(Vec2::ZERO, Vec2::splat(last)).as_uvec2();
        let (low, high) = (cell(camp.middle - camp.radius), cell(camp.middle + camp.radius));
        if low.cmpge(high).any() {
            return;
        }
        for y in low.y..=high.y {
            for x in low.x..=high.x {
                let at = self.corner + (UVec2::new(x, y).as_vec2() + 0.5) * CELL;
                // (some spots more than others)
                let most = camp.trodden(at) * (0.72 + 0.28 * ((x * 7 + y * 13) % 5) as f32 / 4.0);
                let worn = &mut self.worn[y as usize * SIDE + x as usize];
                *worn = worn.max((*worn + 0.2 * dt).min(most));
            }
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
    camps: Res<Camps>,
    mut images: ResMut<Assets<Image>>,
    mut grounds: ResMut<Assets<GroundMaterial>>,
    eyes: Single<&Transform, With<crate::camera::Orbit>>,
    mut maps: Local<Maps>,
) {
    let (Some(_), Some(village)) = (session, village) else {
        return;
    };
    let centre = scene.ground().origin();
    let corner = (centre - HALF).round();
    let mut lay = |centre: Vec2| {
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
        Wear::new(centre, images.add(image))
    };
    if maps.home.as_ref().is_none_or(|home| home.corner != corner) {
        *maps = Maps { home: Some(lay(centre)), ..default() };
    }
    let eyes = eyes.translation.xz() + centre;
    let seen = far_camp(&camps.grounds, eyes, centre);
    if let Some(camp) = seen.filter(|camp| maps.away.as_ref().is_none_or(|away| !away.holds(camp))) {
        let mut away = lay(camp.middle);
        // (they have been there for a while)
        for camp in &camps.grounds {
            away.camp(camp, 10.0);
        }
        away.since = 1.0;
        if let Some(bytes) = away.update(0.0)
            && let Some(mut image) = images.get_mut(&away.image)
        {
            image.data = Some(bytes);
        }
        (maps.away, maps.shown) = (Some(away), None);
    }
    let shows = seen.is_some();
    let Maps { home, away, shown } = &mut *maps;
    if *shown != Some(shows)
        && let Some(map) = if shows { away.as_ref() } else { home.as_ref() }
    {
        let grid = Vec4::new(map.corner.x, map.corner.y, 0.5 / HALF, 1.0);
        for (_, ground) in grounds.iter_mut() {
            ground.extension.set_wear(map.image.clone(), grid);
        }
        *shown = Some(shows);
    }
    let Some(wear) = home.as_mut() else { return };
    let dt = clock.delta_secs().min(0.25);
    if dt <= 0.0 {
        return;
    }
    for at in village.walkers() {
        wear.tread(at, dt);
    }
    for wear in [Some(wear), away.as_mut().filter(|_| shows)].into_iter().flatten() {
        for camp in &camps.grounds {
            wear.camp(camp, dt);
        }
        if let Some(bytes) = wear.update(dt)
            && let Some(mut image) = images.get_mut(&wear.image)
        {
            image.data = Some(bytes);
        }
    }
}

/// The maps, and which of them the ground shows: that of the village, or the one far off.
#[derive(Default)]
struct Maps {
    home: Option<Wear>,
    away: Option<Wear>,
    shown: Option<bool>,
}

/// The trodden ground nearest to the camera, if that is far from the village and the ground is not on its map.
fn far_camp(grounds: &[Camp], eyes: Vec2, centre: Vec2) -> Option<&Camp> {
    let near = grounds.iter().min_by(|a, b| a.middle.distance(eyes).total_cmp(&b.middle.distance(eyes)))?;
    let off = (near.middle - centre).abs().max_element() + near.radius;
    (off > HALF && near.middle.distance(eyes) < 400.0).then_some(near)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camp_treads_down_its_yard_and_no_more() {
        let mut wear = Wear::new(Vec2::ZERO, Handle::default());
        let camp = Camp::lay(Vec2::new(40.0, -25.0), 0.6, 40, 4, 0).unwrap();
        for _ in 0..200 {
            wear.camp(&camp, 0.05);
        }
        let worn = |at: Vec2| {
            let cell = ((at - wear.corner) / CELL).floor();
            wear.worn[cell.y as usize * SIDE + cell.x as usize]
        };
        assert!(worn(camp.middle) > 0.6);
        assert!(camp.tents.iter().all(|tent| worn(tent.at) > 0.4));
        assert_eq!(worn(camp.middle + Vec2::splat(camp.radius)), 0.0);
        // one that lies outside the map leaves it alone
        let before = wear.worn.clone();
        wear.camp(&Camp::lay(Vec2::new(4000.0, 0.0), 0.0, 40, 0, 0).unwrap(), 1.0);
        assert_eq!(before, wear.worn);
    }

    #[test]
    fn far_from_the_village_the_ground_of_a_camp_has_a_map_of_its_own() {
        let yard = |x: f32, z: f32| Camp::trampled([[-30.0, -4.0], [30.0, -4.0], [30.0, 4.0], [-30.0, 4.0]].map(|at| Vec2::from(at) + Vec2::new(x, z)));
        let grounds = [yard(50.0, 0.0), yard(-800.0, 300.0), yard(-790.0, 330.0)];
        let seen = |x: f32, z: f32| far_camp(&grounds, Vec2::new(x, z), Vec2::ZERO).map(|camp| camp.middle);
        assert_eq!((seen(0.0, 0.0), seen(-800.0, 290.0)), (None, Some(Vec2::new(-800.0, 300.0))));
        assert_eq!(seen(-2000.0, 290.0), None, "it is too far off to be seen");
        let mut away = Wear::new(grounds[1].middle, Handle::default());
        assert!(away.holds(&grounds[2]) && !away.holds(&grounds[0]));
        away.camp(&grounds[1], 10.0);
        assert!(away.worn.iter().any(|&worn| worn > 0.6));
    }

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
