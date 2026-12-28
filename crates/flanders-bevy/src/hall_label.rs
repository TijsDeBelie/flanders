//! The titles over the town halls, as the browser's `.lbl.hall`: whose village it is and how grand its hall has grown,
//! shown once the camera has drawn back a little. The neighbours and the royal city have theirs as well.

use bevy::prelude::*;

use crate::afloat::Afloat;
use crate::camera::OnScreen as _;
use crate::{
    camera::Orbit, scene::WorldScene, session::Session, settings::Prefs, title::clean_name, ui_fonts::UiFonts,
};

const HALL: u8 = 15;
/// What stands in the place of the hall in the city of the Church.
const CATHEDRAL: u8 = u8::MAX;
/// And at the Great Harbour.
const SEAPORT: u8 = u8::MAX - 1;
/// And at the den of the thieves.
const TOWER: u8 = u8::MAX - 2;
/// And in the mercenaries' fortress.
const FORTRESS: u8 = u8::MAX - 3;
/// The player, the neighbours (nine at most, in a room), the royal city, that of the Church, the Great Harbour, the thieves' den and the
/// mercenaries' fortress.
const TITLES: usize = 15;
/// How often the halls are looked up, in seconds.
const LOOK: f64 = 0.5;

#[derive(Component)]
#[require(Afloat)]
struct HallLabel(usize);

#[derive(Component)]
struct HallName(usize);

#[derive(Component)]
struct HallTier(usize);

/// A hall and what stands over it.
#[derive(Clone, PartialEq, Debug)]
struct Title {
    /// Where the hall stands on the map.
    at: Vec2,
    tier: u8,
    name: String,
}

pub(crate) struct HallLabelPlugin;

impl Plugin for HallLabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, layout).add_systems(Update, hall_label);
    }
}

fn layout(mut commands: Commands, fonts: Res<UiFonts>) {
    let shadow = |down| TextShadow {
        offset: Vec2::new(0.0, down),
        color: Color::srgba(0.0, 0.0, 0.0, 0.85),
    };
    // Under every panel, as the browser's labels.
    for index in 0..TITLES {
        commands
            .spawn((
                HallLabel(index),
                GlobalZIndex(-1),
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    ..default()
                },
            ))
            .with_children(|label| {
                label.spawn((
                    HallName(index),
                    crate::dutch::Verbatim,
                    Text::new(""),
                    TextFont::from_font_size(14.0).with_font(fonts.roman.clone()),
                    TextColor(Color::WHITE),
                    shadow(1.5),
                ));
                label.spawn((
                    HallTier(index),
                    Text::new(""),
                    TextFont::from_font_size(11.0),
                    TextColor(Color::WHITE),
                    shadow(1.0),
                ));
            });
    }
}

fn title(world: &game_core::World, name: String) -> Option<Title> {
    world
        .buildings_flat()
        .chunks_exact(10)
        .find(|building| building[0] as u8 == HALL)
        .map(|building| Title {
            at: Vec2::new(building[2], building[3]),
            tier: building[1] as u8,
            name,
        })
}

/// (The names are not translated where they are shown, as most are what somebody chose: only these are, here.)
fn titles(session: &Session, prefs: &Prefs) -> Vec<Title> {
    use crate::dutch::say;
    let mut titles: Vec<_> = title(session.world(), clean_name(&prefs.name)).into_iter().collect();
    titles.extend(
        session
            .rivals()
            .iter()
            .filter_map(|rival| {
                let name = if rival.is_ruin() {
                    say("Ruins of {}").replace("{}", &rival.name)
                } else if rival.is_away() {
                    say("{} (away)").replace("{}", &rival.name)
                } else {
                    rival.name.to_string()
                };
                title(&rival.world, name)
            }),
    );
    titles.extend(
        session
            .royal_city()
            .and_then(|city| title(city, say("the Royal City").into())),
    );
    titles.extend(session.holy_city().and_then(|city| title(city, say("the Holy City").into())).map(|title| Title { tier: CATHEDRAL, ..title }));
    titles.extend(session.harbour_city().and_then(|city| title(city, say("the Great Harbour").into())).map(|title| Title { tier: SEAPORT, ..title }));
    titles.extend(session.thieves_den().and_then(|den| title(den, say("the Thieves' Den").into())).map(|title| Title { tier: TOWER, ..title }));
    titles.extend(session.fortress().and_then(|fort| title(fort, say("the Free Companies").into())).map(|title| Title { tier: FORTRESS, ..title }));
    titles
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn hall_label(
    session: Option<NonSend<Session>>,
    prefs: Res<Prefs>,
    scene: Res<WorldScene>,
    ui_scale: Res<UiScale>,
    time: Res<Time<Real>>,
    orbit: Single<&Orbit>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut labels: Query<(Entity, &HallLabel, &mut Afloat, &mut Visibility)>,
    mut names: Query<(&HallName, &mut Text), Without<HallTier>>,
    mut tiers: Query<(&HallTier, &mut Text), Without<HallName>>,
    (mut commands, atlas, mut icons): (
        Commands,
        Option<Res<crate::construction::ledger::IconAtlas>>,
        Local<bool>,
    ),
    mut seen: Local<(f64, Vec<Title>)>,
) {
    // The town hall's own icon heads the label (the atlas is made with the ledger).
    if !*icons && let Some(atlas) = atlas {
        *icons = true;
        for (entity, ..) in &labels {
            let badge = commands
                .spawn(crate::construction::icon_node(&atlas.0, usize::from(HALL), 22.0))
                .id();
            commands.entity(entity).insert_children(0, &[badge]);
        }
    }
    let now = time.elapsed_secs_f64();
    if now >= seen.0 {
        let halls = session
            .as_ref()
            .filter(|session| session.is_village())
            .map(|session| titles(session, &prefs))
            .unwrap_or_default();
        *seen = (now + LOOK, halls);
        for (index, hall) in seen.1.iter().enumerate() {
            for (_, mut text) in names.iter_mut().filter(|(label, _)| label.0 == index) {
                text.set_if_neq(Text::new(hall.name.clone()));
            }
            let grade = match hall.tier {
                CATHEDRAL => "CATHEDRAL".into(),
                SEAPORT => "SEAPORT".into(),
                TOWER => "HIDEOUT".into(),
                FORTRESS => "FORTRESS".into(),
                tier => crate::village_report::tier_name(HALL, tier).to_uppercase(),
            };
            for (_, mut text) in tiers.iter_mut().filter(|(label, _)| label.0 == index) {
                text.set_if_neq(Text::new(grade.clone()));
            }
        }
    }
    let (camera, transform) = camera.into_inner();
    for (_, label, mut place, mut visibility) in &mut labels {
        let screen = seen
            .1
            .get(label.0)
            .filter(|_| orbit.distance() > 28.0)
            .and_then(|hall| {
                let ground = scene.ground();
                let local = hall.at - ground.origin();
                let high = match hall.tier {
                    CATHEDRAL => 62.0,
                    SEAPORT => 34.0,
                    TOWER => 36.0,
                    FORTRESS => 46.0,
                    tier => 7.0 + f32::from(tier) * 3.5,
                };
                let y = ground.height_afar(local).unwrap_or(0.0) + high;
                camera.on_screen(transform, Vec3::new(local.x, y, local.y))
            })
            .map(|screen| screen / ui_scale.0);
        let Some(screen) = screen else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // Centred over the hall, standing on the point.
        place.set_if_neq(Afloat::over(screen));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_royal_city_has_a_title_over_its_hall() {
        let city = game_core::World::new_royal_city(1337);
        let title = title(&city, "the Royal City".into()).expect("the city has a hall");
        assert!(title.at.distance(Vec2::new(2300.0, 0.0)) < 60.0, "{title:?}");
        assert!(title.tier >= 2);
    }

    #[test]
    fn the_places_have_a_dutch_name() {
        for (english, dutch) in [
            ("the Royal City", "de koninklijke stad"),
            ("the Holy City", "de Heilige Stad"),
            ("the Great Harbour", "de Grote Haven"),
            ("the Thieves' Den", "het Dievenhol"),
            // (the name is filled in afterwards, as it is not to be translated)
            ("Ruins of {}", "Ruïnes van {}"),
            ("{} (away)", "{} (weg)"),
        ] {
            assert_eq!(crate::dutch::of(english).as_deref(), Some(dutch));
        }
    }
}
