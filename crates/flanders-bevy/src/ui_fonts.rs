use bevy::{asset::AssetId, prelude::*};

#[derive(Resource)]
pub(crate) struct UiFonts {
    pub roman: Handle<Font>,
    pub display: Handle<Font>,
    /// A few marks the text fonts lack (the ▸ ▾ of folding headers), from DejaVu Sans.
    pub symbols: Handle<Font>,
}

pub struct UiFontsPlugin;

impl Plugin for UiFontsPlugin {
    fn build(&self, app: &mut App) {
        let mut assets = app.world_mut().resource_mut::<Assets<Font>>();
        let load = |bytes: &[u8]| Font::from_bytes(bytes.to_vec());
        assets
            .insert(
                AssetId::default(),
                load(include_bytes!("../fonts/alegreya-sans-regular.ttf")),
            )
            .expect("default font asset id");
        let roman = assets.add(load(include_bytes!("../fonts/im-fell-english-regular.ttf")));
        let display = assets.add(load(include_bytes!(
            "../fonts/im-fell-english-sc-regular.ttf"
        )));
        let symbols = assets.add(load(include_bytes!("../fonts/dejavu-sans-symbols.ttf")));
        app.insert_resource(UiFonts {
            roman,
            display,
            symbols,
        });
    }
}
