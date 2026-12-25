//! The small pictures of the buildings on the upgrade page and in the list of upgrades: one sheet
//! per kind, its tiers side by side. They were taken in the game itself (`portraits.rs`, cut by
//! `tools/portraits.py`) and are read only when a page first shows them.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::SystemParam,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    prelude::*,
};

/// One picture's size on a sheet.
pub(crate) const SIZE: Vec2 = Vec2::new(288.0, 192.0);

/// One of the small pictures, and how many stand in a row (`tools/portraits.py`).
const SMALL_SIZE: Vec2 = Vec2::new(120.0, 80.0);
const ACROSS: usize = 8;

include!("building_pictures_list.rs");

/// The sheet with a small picture of every kind, for the build list.
pub(crate) fn small_sheet(images: &mut Assets<Image>) -> Option<Handle<Image>> {
    decode(SMALL).map(|sheet| images.add(sheet))
}

/// The small picture of a kind; none for what was never photographed.
pub(crate) fn small(sheet: &Handle<Image>, kind: u8) -> Option<ImageNode> {
    let place = SHEETS.iter().position(|(of, _)| *of == kind)?;
    let min = Vec2::new((place % ACROSS) as f32, (place / ACROSS) as f32) * SMALL_SIZE;
    Some(ImageNode {
        image: sheet.clone(),
        rect: Some(Rect { min, max: min + SMALL_SIZE }),
        ..default()
    })
}

#[derive(Resource, Default)]
pub(crate) struct Sheets(HashMap<u8, Option<Handle<Image>>>);

#[derive(SystemParam)]
pub(crate) struct Pictures<'w> {
    sheets: ResMut<'w, Sheets>,
    pub(crate) images: ResMut<'w, Assets<Image>>,
}

impl Pictures<'_> {
    /// The picture of a building at a tier; none for what was never photographed.
    pub(crate) fn of(&mut self, kind: u8, tier: u8) -> Option<ImageNode> {
        let images = &mut self.images;
        let sheet = self.sheets.0.entry(kind).or_insert_with(|| {
            let (_, bytes) = SHEETS.iter().find(|(of, _)| *of == kind)?;
            decode(bytes).map(|sheet| images.add(sheet))
        });
        let min = Vec2::new(f32::from(tier) * SIZE.x, 0.0);
        Some(ImageNode {
            image: sheet.clone()?,
            rect: Some(Rect { min, max: min + SIZE }),
            ..default()
        })
    }
}

fn decode(bytes: &[u8]) -> Option<Image> {
    Image::from_buffer(
        bytes,
        ImageType::Extension("jpg"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::linear(),
        RenderAssetUsages::RENDER_WORLD,
    )
    .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_small_pictures_are_all_on_their_sheet() {
        let sheet = decode(SMALL).expect("the small pictures cannot be read");
        let rows = SHEETS.len().div_ceil(ACROSS) as f32;
        assert_eq!(sheet.size_f32(), SMALL_SIZE * Vec2::new(ACROSS as f32, rows));
    }

    #[test]
    fn every_building_that_grows_has_a_picture_of_every_tier() {
        for (kind, tiers) in crate::showcase::portrait_kinds() {
            let (_, bytes) = SHEETS.iter().find(|(of, _)| *of == kind).unwrap_or_else(|| panic!("no pictures of {kind}"));
            let sheet = decode(bytes).unwrap_or_else(|| panic!("the pictures of {kind} cannot be read"));
            let size = sheet.size_f32();
            assert_eq!(size, Vec2::new(SIZE.x * f32::from(tiers + 1), SIZE.y), "{kind}");
        }
    }
}
