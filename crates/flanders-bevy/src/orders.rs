use std::{fs, path::Path};

use game_core::World;
use serde::Deserialize;

use crate::session::WorldKind;

/// Decoded local orders retain the browser's field names so both clients can run fixture histories.
/// Signed backup import and peer message validation are handled separately from this local path.
#[derive(Deserialize)]
pub struct Entry {
    pub(crate) tick: u64,
    n: u32,
    #[serde(default)]
    e: u32,
    #[serde(flatten)]
    order: Order,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
enum Order {
    Place {
        kind: u8,
        x: i32,
        y: i32,
        #[serde(default)]
        rot: u8,
        h: Option<f32>,
    },
    Batch {
        units: Vec<i32>,
        h: Option<f32>,
    },
    Upgrade {
        idx: u32,
        kind: Option<u8>,
    },
    Demolish {
        idx: u32,
    },
    Repair {
        idx: u32,
    },
    Rebuild {
        idx: u32,
    },
    Road {
        units: Vec<i32>,
    },
    Gate {
        idx: u32,
        kind: Option<u8>,
    },
    Bridge {
        idx: u32,
        kind: Option<u8>,
    },
    Garrison {
        idx: u32,
        kind: Option<u32>,
    },
    Option {
        idx: Option<u32>,
        kind: Option<u8>,
        x: Option<u8>,
        y: Option<u8>,
    },
    Workers {
        idx: u32,
        kind: Option<i32>,
    },
    Field {
        idx: u32,
        kind: Option<u8>,
    },
    Reserve {
        x: i32,
        y: i32,
    },
    Level {
        x: i32,
        y: i32,
        kind: i32,
        h: Option<f32>,
    },
    Paint {
        kind: i32,
        x: i32,
        y: i32,
        units: [i32; 2],
        rot: Option<i32>,
    },
    Plant {
        x: i32,
        y: i32,
        kind: Option<i32>,
    },
    Zone {
        idx: u32,
        x: i32,
        y: i32,
    },
    Train {
        kind: u8,
        x: u32,
    },
    Untrain {
        kind: u8,
        x: u32,
    },
    Research {
        kind: u8,
    },
    Armybridge {
        kind: u8,
    },
    Form {
        units: Vec<u32>,
    },
    March {
        idx: u32,
        x: f32,
        y: f32,
        to: Option<String>,
        ax: Option<f32>,
        ay: Option<f32>,
    },
    Recall {
        idx: u32,
    },
    Halt {
        idx: u32,
    },
    Split {
        idx: u32,
        units: Vec<u32>,
    },
    Merge {
        idx: u32,
        kind: u32,
    },
    Rally {
        kind: u32,
        x: Option<f32>,
        y: Option<f32>,
    },
    Defend {
        idx: u32,
    },
    Battleorder {
        tag: Option<i32>,
        idx: u8,
        kind: u8,
        x: Option<f32>,
        y: Option<f32>,
        to: Option<String>,
    },
    Style {
        kind: Option<u32>,
    },
    Choose {
        kind: Option<u8>,
    },
    Bishop {
        kind: u8,
    },
    Fief {
        kind: u8,
        idx: u32,
    },
    /// The Church (game-core's `faith_act`): `idx` is the territory or the power, `x` whoever is struck or strikes.
    Church {
        kind: u8,
        idx: Option<i32>,
        x: Option<i32>,
    },
    /// The Great Harbour (game-core's `sea_act`): `idx` is the ship or her kind, `x` the voyage or how much.
    Sea {
        kind: u8,
        idx: i32,
        x: i32,
    },
    /// Thieves (game-core's `crime_act`): `idx` is the prisoner or the job, `x` the verdict or the village.
    Crime {
        kind: u8,
        idx: i32,
        x: i32,
    },
    /// The cloth town (game-core's `town_act`): `idx` is the freedom, the guild or a yes.
    Town {
        kind: u8,
        idx: i32,
    },
    /// The captains of the free companies (game-core's `captain_act`): `idx` is the captain, `x` how much a day.
    Captain {
        kind: u8,
        idx: i32,
        x: i32,
    },
    /// Siege gear (game-core's works.rs): 0 a tower, 1 a miner's set, 2 armies take it along, 3 they leave it.
    Gear {
        kind: u8,
    },
    /// Soldiers of the garrison go out (game-core's `sally`): `kind` who, `idx` at what.
    Sally {
        kind: u8,
        idx: u8,
    },
    /// The Great Fair (game-core's `fair_act`): `idx` is the lot, the stall or the contest, `x` the price, how much or the move.
    Fair {
        kind: u8,
        idx: i32,
        x: i32,
    },
    Realm {
        kind: Option<u8>,
        idx: Option<i32>,
    },
    Homage {
        idx: i32,
        kind: u8,
        x: i32,
        y: Option<f32>,
        rot: Option<i32>,
    },
    #[serde(rename = "homage_epoch")]
    HomageEpoch {
        idx: i32,
        x: i32,
    },
    #[serde(rename = "feudal_relatives")]
    FeudalRelatives {
        kind: u8,
        units: Vec<i32>,
    },
    Manor {
        kind: Option<u8>,
        idx: Option<i32>,
        x: Option<u32>,
    },
    Heard {
        kind: Option<u8>,
        idx: Option<i32>,
        x: Option<i32>,
    },
    Crown {
        kind: Option<u8>,
        idx: Option<u32>,
        x: Option<i32>,
        y: Option<u8>,
        rot: Option<i32>,
        ax: Option<u32>,
    },
    Treaty {
        idx: i32,
        kind: Option<u8>,
        x: Option<u32>,
        y: Option<i32>,
    },
    Journey {
        kind: Option<u8>,
        idx: Option<i32>,
        x: Option<i32>,
        y: Option<f32>,
    },
    Envoy {
        idx: i32,
    },
    Marriage {
        idx: i32,
    },
    War {
        idx: i32,
    },
    Caravan {
        kind: Option<u8>,
        x: Option<i32>,
        idx: Option<i32>,
        y: Option<f32>,
        ax: Option<u32>,
    },
    Buy {
        kind: Option<u8>,
        idx: Option<i32>,
    },
    Wild {
        kind: Option<u8>,
        idx: u32,
    },
    Visit {
        idx: u32,
    },
    /// Territories: 1 an army claims one, of whom `x` fall; 2 a village settles one, 3 gives one up, 4 calls its garrison
    /// home, 5 it gets one of a lord it brought down, 6 sends food and gold to the people in revolt there, 7 stops that.
    Shire {
        kind: u8,
        idx: u32,
        x: Option<u32>,
    },
    Clear {
        idx: u32,
    },
    Hero,
    Bribe,
    Attack {
        units: Option<Vec<u32>>,
    },
    Raid {
        angle: Option<f32>,
        units: Option<Vec<u32>>,
        tag: Option<i32>,
        tech: Option<u16>,
    },
    Coorder {
        tag: Option<i32>,
        idx: u16,
        kind: u8,
        x: Option<f32>,
        y: Option<f32>,
        angle: Option<f32>,
        rot: Option<u16>,
        to: Option<String>,
    },
    Accept {
        kind: Option<u8>,
        x: Option<i32>,
        idx: Option<i32>,
    },
    Carhome {
        kind: Option<u8>,
        x: Option<i32>,
        idx: Option<i32>,
    },
    Settle {
        kind: Option<u8>,
        x: Option<i32>,
        idx: Option<i32>,
        y: Option<i32>,
    },
    Sendatk {
        idx: u32,
        to: Option<String>,
    },
    Sendaid {
        idx: u32,
        to: Option<String>,
    },
    Host {
        tag: Option<i32>,
        units: Option<Vec<u32>>,
    },
    Unhost {
        tag: Option<i32>,
    },
    Retreat {
        tag: Option<i32>,
    },
    Reinforce {
        tag: Option<i32>,
        units: Option<Vec<u32>>,
        tech: Option<u16>,
    },
    Link {
        x: Option<f32>,
        y: Option<f32>,
    },
    Return {
        kind: Option<u8>,
        tag: Option<i32>,
        units: Option<Vec<u32>>,
        loot: Option<Vec<i32>>,
    },
    Restart {
        kind: Option<u8>,
    },
    Flatten {
        x: Option<u32>,
        y: Option<f32>,
    },
    ConstructionMode {
        enabled: bool,
    },
    Demo {
        kind: Option<u8>,
        x: Option<i32>,
        y: Option<i32>,
        idx: Option<i32>,
    },
    Cheat {
        kind: Option<u8>,
        x: Option<i32>,
        y: Option<i32>,
    },
    Goods,
    Turnback,
    Arrive,
    Recallaid,
    Ask,
    Refuse,
}

impl Order {
    /// Like the browser's replay, the rules decide whether each action takes effect.
    fn apply(self, world: &mut World) {
        match self {
            Self::Place {
                kind,
                x,
                y,
                rot,
                h: Some(h),
            } => {
                world.place_earthwork(kind, x, y, rot, h);
            }
            Self::Place {
                kind,
                x,
                y,
                rot,
                h: None,
            } => {
                world.place(kind, x, y, rot);
            }
            Self::Batch { units, h: Some(h) } => {
                world.place_batch_height(&units, h);
            }
            Self::Batch { units, h: None } => {
                world.place_batch(&units);
            }
            Self::Upgrade { idx, kind: Some(2) } => {
                world.upgrade_all_roads(idx as u8);
            }
            Self::Upgrade { idx, kind: Some(1) } => {
                world.upgrade_road(idx);
            }
            Self::Upgrade { idx, .. } => {
                world.upgrade(idx);
            }
            Self::Demolish { idx } => {
                world.demolish(idx);
            }
            Self::Repair { idx } => {
                world.repair(idx);
            }
            Self::Rebuild { idx } => {
                world.rebuild(idx);
            }
            Self::Road { units } => {
                world.lay_road(&units);
            }
            Self::Gate { idx, kind } => {
                world.gate_set(idx, kind == Some(1));
            }
            Self::Bridge { idx, kind } => {
                world.drawbridge_set(idx, kind == Some(1));
            }
            Self::Garrison { idx, kind } => {
                world.garrison_set(idx, kind.unwrap_or_default());
            }
            Self::Option {
                kind,
                x,
                y: Some(2),
                ..
            } => {
                world.set_all_road_options(kind.unwrap_or_default(), x.unwrap_or(1) == 1);
            }
            Self::Option {
                idx,
                kind,
                x,
                y: Some(1),
            } => {
                world.set_road_option(
                    idx.unwrap_or_default(),
                    kind.unwrap_or_default(),
                    x.unwrap_or(1) == 1,
                );
            }
            Self::Option { idx, kind, x, .. } => {
                world.set_option(
                    idx.unwrap_or_default(),
                    kind.unwrap_or_default(),
                    x.unwrap_or(1) == 1,
                );
            }
            Self::Workers { idx, kind } => {
                world.set_workers(idx, kind.unwrap_or(-1));
            }
            Self::Field { idx, kind } => {
                world.set_field_mode(idx, kind.unwrap_or_default());
            }
            Self::Reserve { x, y } => {
                world.set_reserves(x, y);
            }
            Self::Level { x, y, kind, h } => {
                world.level_ground(x, y, kind, h.unwrap_or(-1.0));
            }
            Self::Paint {
                kind,
                x,
                y,
                units: [width, height],
                rot,
            } => {
                world.paint_ground(kind, x, y, width, height, rot.unwrap_or_default());
            }
            Self::Plant { x, y, kind } => {
                world.plant_trees(x, y, kind.unwrap_or(4));
            }
            Self::Zone { idx, x, y } => {
                world.set_plant_zone(idx, x, y);
            }
            Self::Train { kind, x } => {
                world.train(kind, x);
            }
            Self::Untrain { kind, x } => {
                world.train_cancel(kind, x);
            }
            Self::Research { kind } => {
                world.military_research(kind);
            }
            Self::Armybridge { kind } => world.army_set_bridge_shortcuts(kind == 1),
            Self::Form { units } => {
                world.det_form(&units);
            }
            Self::March {
                idx,
                x,
                y,
                to,
                ax,
                ay,
            } => {
                world.det_march(
                    idx,
                    x,
                    y,
                    to.is_some_and(|target| !target.is_empty()),
                    ax.unwrap_or_default(),
                    ay.unwrap_or_default(),
                );
            }
            Self::Recall { idx } => {
                world.det_recall(idx);
            }
            Self::Halt { idx } => world.det_halt(idx),
            Self::Split { idx, units } => {
                world.det_split(idx, &units);
            }
            Self::Merge { idx, kind } => {
                world.det_merge(idx, kind);
            }
            Self::Rally { kind, x, y } => {
                world.set_rally(
                    kind & 1,
                    x.unwrap_or_default(),
                    y.unwrap_or_default(),
                    kind >= 2,
                );
            }
            Self::Defend { idx } => {
                world.det_defend(idx);
            }
            Self::Battleorder {
                tag,
                idx,
                kind,
                x,
                y,
                to,
            } => {
                if to.is_none_or(|target| target.is_empty()) {
                    world.battle_order(
                        tag.unwrap_or_default(),
                        idx,
                        kind,
                        x.unwrap_or_default(),
                        y.unwrap_or_default(),
                    );
                }
            }
            Self::Style { kind } => {
                world.set_style(kind.unwrap_or_default());
            }
            Self::Choose { kind } => {
                world.choose(kind.unwrap_or_default());
            }
            Self::Bishop { kind } => {
                world.bishop_act(kind);
            }
            Self::Church { kind, idx, x } => {
                world.faith_act(kind, idx.unwrap_or_default(), x.unwrap_or_default());
            }
            Self::Sea { kind, idx, x } => {
                world.sea_act(kind, idx, x);
            }
            Self::Crime { kind, idx, x } => {
                world.crime_act(kind, idx, x);
            }
            Self::Town { kind, idx } => {
                world.town_act(kind, idx);
            }
            Self::Captain { kind, idx, x } => {
                world.captain_act(kind, idx, x);
            }
            Self::Gear { kind } => {
                match kind {
                    0 | 1 => {
                        world.gear_build(kind);
                    }
                    _ => world.gear_goes(kind == 2),
                }
            }
            Self::Sally { kind, idx } => {
                world.sally(kind, idx);
            }
            Self::Fair { kind, idx, x } => {
                world.fair_act(kind, idx, x);
            }
            Self::Fief { kind, idx } => {
                world.fief_act(kind, idx);
            }
            Self::Realm { kind, idx } => {
                world.realm_act(kind.unwrap_or_default(), idx.unwrap_or_default());
            }
            Self::Homage {
                idx,
                kind,
                x,
                rot: Some(id),
                ..
            } => {
                world.homage_receive(idx, id, kind, x);
            }
            Self::Homage {
                idx, kind, x, y, ..
            } => {
                world.homage_send(idx, kind, x, y.unwrap_or_default());
            }
            Self::HomageEpoch { idx, x } => {
                world.homage_epoch(idx, x);
            }
            Self::FeudalRelatives { kind, units } => {
                world.feudal_relatives(kind, &units);
            }
            Self::Manor { kind, idx, x } => {
                let town = idx.unwrap_or_default();
                let count = x.unwrap_or_default();
                match kind {
                    Some(1) => {
                        world.manor_flee(town, count);
                    }
                    Some(2) => {
                        world.manor_harbour(town, count);
                    }
                    Some(3) => {
                        world.manor_give_back(town, count);
                    }
                    Some(4) => {
                        world.manor_got_back(town, count);
                    }
                    Some(5) => {
                        world.manor_keep(town, count);
                    }
                    _ => {}
                }
            }
            Self::Heard { kind, idx, x } => {
                world.hear(
                    kind.unwrap_or_default(),
                    idx.unwrap_or_default(),
                    x == Some(1),
                );
            }
            Self::Crown {
                kind,
                idx,
                x,
                y,
                rot,
                ax,
            } => match kind {
                Some(2) => {
                    world.buy_licence();
                }
                Some(3) => {
                    world.crown_assault(idx.unwrap_or_default());
                }
                Some(4) => {
                    world.crown_siege_end(x.unwrap_or_default() as u8);
                }
                Some(5) => {
                    world.crown_turn_back();
                }
                Some(6) => {
                    world.feudal_claim_crown();
                }
                _ => {
                    world.crown_trade(
                        idx.unwrap_or_default() as u8,
                        x.unwrap_or_default(),
                        y.unwrap_or(8),
                        rot.unwrap_or_default(),
                        ax.unwrap_or_default(),
                    );
                }
            },
            Self::Treaty {
                idx,
                kind,
                y: Some(0),
                ..
            } => world.treaty_end(idx, kind.unwrap_or_default()),
            Self::Treaty { idx, kind, x, .. } => {
                world.treaty_set(idx, kind.unwrap_or_default(), x.unwrap_or(10));
            }
            Self::Journey { kind, idx, x, y } => {
                world.journey_start(
                    kind.unwrap_or_default(),
                    idx.unwrap_or_default(),
                    x.unwrap_or_default(),
                    y.unwrap_or_default(),
                );
            }
            Self::Envoy { idx } => {
                world.envoy(idx);
            }
            Self::Marriage { idx } => {
                world.marriage(idx);
            }
            Self::War { idx } => world.declare_war(idx),
            Self::Caravan {
                kind,
                x,
                idx,
                y,
                ax,
            } => {
                world.caravan_send(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    idx.unwrap_or_default(),
                    y.unwrap_or_default(),
                    ax.unwrap_or_default(),
                );
            }
            Self::Buy { kind, idx } => {
                world.buy(kind.unwrap_or_default(), idx.unwrap_or_default());
            }
            Self::Wild { kind, idx } => {
                world.wild_act(kind.unwrap_or_default(), idx);
            }
            Self::Visit { idx } => {
                world.visit_neutral(idx);
            }
            Self::Shire { kind, idx, x } => {
                match kind {
                    1 => world.claim_shire(idx, x.unwrap_or_default()),
                    2 => world.settle_shire(idx as usize),
                    5 => world.conquer_shire(idx as usize),
                    6 | 7 => world.supply_shire(idx as usize, kind == 6),
                    _ => world.leave_shire(idx as usize, kind == 4),
                };
            }
            Self::Clear { idx } => {
                world.clear_deposit(idx);
            }
            Self::Hero => {
                world.hero_hire();
            }
            Self::Bribe => {
                world.bribe();
            }
            Self::Attack { units } => {
                world.send_army(units.as_deref().unwrap_or_default());
            }
            Self::Raid {
                angle,
                units,
                tag,
                tech,
            } => {
                world.start_raid_equipped(
                    angle.unwrap_or_default(),
                    units.as_deref().unwrap_or_default(),
                    tag.unwrap_or(1),
                    tech.unwrap_or_default(),
                );
            }
            Self::Coorder {
                tag,
                idx,
                kind,
                x,
                y,
                angle,
                rot,
                to,
            } => {
                if to.is_none_or(|target| target.is_empty()) {
                    let formation = rot.unwrap_or_default();
                    world.co_order(
                        tag.unwrap_or_default(),
                        idx,
                        kind,
                        x.unwrap_or_default(),
                        y.unwrap_or_default(),
                        angle.unwrap_or_default(),
                        formation as u8,
                        (formation >> 8) as u8,
                    );
                }
            }
            Self::Accept { kind, x, idx } => {
                world.receive_goods_from(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    idx.unwrap_or_default(),
                );
            }
            Self::Carhome { kind, x, idx } => {
                world.caravan_returned(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    idx.unwrap_or_default(),
                );
            }
            Self::Settle { kind, x, idx, y } => {
                world.settle(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    idx.unwrap_or_default(),
                    y.unwrap_or_default(),
                );
            }
            Self::Sendatk { idx, to } => {
                if let Some(tag) = to
                    .as_deref()
                    .filter(|target| !target.is_empty())
                    .map(tag_of)
                {
                    world.det_attack_to(idx, tag);
                } else {
                    world.det_send(idx);
                }
            }
            Self::Sendaid { idx, to } => {
                if let Some(tag) = to
                    .as_deref()
                    .filter(|target| !target.is_empty())
                    .map(tag_of)
                {
                    world.det_send_to(idx, tag);
                } else {
                    world.det_send(idx);
                }
            }
            Self::Host { tag, units } => {
                world.host_guests(
                    tag.unwrap_or_default(),
                    units.as_deref().unwrap_or_default(),
                );
            }
            Self::Unhost { tag } => {
                world.release_guests(tag.unwrap_or_default());
            }
            Self::Retreat { tag } => {
                if let Some(tag) = tag.filter(|&tag| tag != 0) {
                    world.battle_retreat(tag);
                }
            }
            Self::Reinforce { tag, units, tech } => {
                if let Some(tag) = tag.filter(|&tag| tag != 0) {
                    world.battle_reinforce_equipped(
                        tag,
                        units.as_deref().unwrap_or_default(),
                        tech.unwrap_or_default(),
                    );
                }
            }
            Self::Link { x, y } => {
                world.link_village(x.unwrap_or_default(), y.unwrap_or_default());
            }
            Self::Return {
                kind: Some(1),
                tag,
                units,
                ..
            } => {
                world.return_refused_army_from(
                    tag.unwrap_or_default(),
                    units.as_deref().unwrap_or_default(),
                );
            }
            Self::Return {
                tag, units, loot, ..
            } => {
                world.return_army_from(
                    tag.unwrap_or_default(),
                    units.as_deref().unwrap_or_default(),
                    loot.as_deref().unwrap_or_default(),
                );
            }
            Self::Restart { kind } => {
                world.restart();
                if kind == Some(1) {
                    world.set_reserves(0, 0);
                }
            }
            Self::Flatten { x, y } => {
                world.flatten(x.unwrap_or(60), y.map_or(-1.0, |y| y / 10.0));
            }
            Self::ConstructionMode { enabled } => world.set_build_time(enabled),
            Self::Demo { kind, x, y, idx } => {
                world.demo(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    y.unwrap_or_default(),
                    idx.unwrap_or_default(),
                );
            }
            Self::Cheat { kind, x, y } => {
                world.cheat(
                    kind.unwrap_or_default(),
                    x.unwrap_or_default(),
                    y.unwrap_or_default(),
                );
            }
            // These notices are handled by the addressed player, not replayed in the issuing village.
            Self::Goods
            | Self::Turnback
            | Self::Arrive
            | Self::Recallaid
            | Self::Ask
            | Self::Refuse => {}
        }
    }
}

/// Applies one recorded order to a world, as a replay would (for tests of what records them).
#[cfg(test)]
pub(crate) fn apply_value(world: &mut World, value: serde_json::Value) -> Result<(), String> {
    let order: Order = serde_json::from_value(value).map_err(|error| error.to_string())?;
    order.apply(world);
    Ok(())
}

pub fn read(path: &Path) -> Result<Vec<Entry>, String> {
    let bytes = fs::read(path).map_err(|error| format!("{}: {error}", path.display()))?;
    read_raw(&bytes)?
        .into_iter()
        .map(|value| {
            serde_json::from_value(value).map_err(|error| format!("{}: {error}", path.display()))
        })
        .collect()
}

pub(crate) fn read_raw(bytes: &[u8]) -> Result<Vec<serde_json::Value>, String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| error.to_string())?
        .trim();
    if text.starts_with('[') {
        return serde_json::from_str(text).map_err(|error| error.to_string());
    }
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| format!("order journal line {}: {error}", index + 1))
        })
        .collect()
}

pub fn parse_signed(text: &str, position: usize, epoch: u32) -> Result<Entry, String> {
    let order: Entry = serde_json::from_str(text)
        .map_err(|error| format!("invalid order {}: {error}", position + 1))?;
    if order.e != epoch
        || epoch > 100_000
        || matches!(&order.order, Order::Restart { .. }) != (position == 0 && epoch > 0)
        || order.tick > i32::MAX as u64
        || order.n > i32::MAX as u32
    {
        return Err(format!(
            "invalid history epoch or sequence at order {}",
            position + 1
        ));
    }
    Ok(order)
}

/// Accept the order subset that the native controls can emit.
pub(crate) fn parse_peer(text: &str, position: usize) -> Result<Entry, String> {
    let order = parse_signed(text, position, 0)?;
    let index = |idx| idx < 100_000;
    let coordinate = |n: f32| n.is_finite() && n.abs() <= 3000.0;
    // A height goes with raised and lowered ground only.
    let height = |kind: i32, h: Option<f32>| {
        h.is_none_or(|h| {
            matches!(kind, 33 | 34) && (game_core::FLAT_MIN_H..=game_core::FLAT_MAX_H).contains(&h)
        })
    };
    let valid = match &order.order {
        Order::Place { kind, x, y, rot, h } => {
            (*kind != game_core::SITE && usize::from(*kind) < game_core::KINDS)
                && x.unsigned_abs() <= 3000
                && y.unsigned_abs() <= 3000
                && *rot < 8
                && height(i32::from(*kind), *h)
        }
        Order::Batch { units, h } => {
            (4..=1600).contains(&units.len())
                && units.len() % 4 == 0
                && units.chunks_exact(4).all(|piece| {
                    matches!(piece, [kind @ 0..52, x, y, 0..=7]
                        if crate::pen::spacing(*kind as u8).is_some()
                            && height(*kind, *h)
                            && x.unsigned_abs() <= 3000
                            && y.unsigned_abs() <= 3000)
                })
        }
        Order::Upgrade { idx, kind } => match kind {
            None | Some(1) => index(*idx),
            Some(2) => (1..=3).contains(idx),
            _ => false,
        },
        Order::Option {
            idx: Some(idx),
            kind: Some(bit),
            x: Some(0 | 1),
            y: Some(scope),
        } => *bit < 4 && match scope {
            1 => index(*idx),
            2 => *idx == 0,
            _ => false,
        },
        Order::Option {
            idx: Some(idx),
            kind: Some(0..=7),
            x: Some(0 | 1),
            y: None,
        } => index(*idx),
        Order::Garrison { idx, kind: Some(0..=100) } => index(*idx),
        Order::Repair { idx } | Order::Recall { idx } | Order::Halt { idx } => index(*idx),
        Order::Workers { idx, kind } => {
            index(*idx) && kind.is_some_and(|count| (-1..=1000).contains(&count))
        }
        Order::Field { idx, kind } => index(*idx) && matches!(kind, Some(0..=2)),
        Order::Gate { idx, kind } | Order::Bridge { idx, kind } => {
            index(*idx) && matches!(kind, Some(0 | 1))
        }
        Order::Bribe => true,
        Order::Paint {
            kind,
            x,
            y,
            units: [wide, deep],
            rot,
        } => {
            // a disc of the brush, or a turned rectangle by its half sides
            let longest = crate::ground_tools::LONGEST;
            let size = match deep {
                0 => (1..=16).contains(wide) && rot.unwrap_or(0) == 0,
                deep => {
                    (1..=longest).contains(wide)
                        && (1..=longest).contains(deep)
                        && rot.is_some_and(|turn| (0..360).contains(&turn))
                }
            };
            (0..=8).contains(kind) && x.unsigned_abs() <= 2000 && y.unsigned_abs() <= 2000 && size
        }
        Order::Plant { x, y, kind } => {
            x.unsigned_abs() <= 2000
                && y.unsigned_abs() <= 2000
                && kind.is_some_and(|radius| (1..=game_core::PLANT_BRUSH_MAX).contains(&radius))
        }
        Order::Level { x, y, kind, h } => {
            x.unsigned_abs() <= 2000
                && y.unsigned_abs() <= 2000
                && (game_core::FLAT_MIN_R..=game_core::FLAT_MAX_R).contains(kind)
                && h.is_some_and(|height| {
                    height == -1.0
                        || (game_core::FLAT_MIN_H..=game_core::FLAT_MAX_H).contains(&height)
                })
        }
        Order::Train { kind, x } | Order::Untrain { kind, x } => *kind < 6 && (1..=100).contains(x),
        Order::Form { units } => units.len() == 6 && units.iter().all(|count| *count <= 100_000),
        Order::March {
            idx,
            x,
            y,
            to,
            ax,
            ay,
        } => {
            index(*idx)
                && coordinate(*x)
                && coordinate(*y)
                && to.is_none()
                && ax.is_none()
                && ay.is_none()
        }
        Order::Realm {
            kind: Some(kind),
            idx,
        } => match kind {
            6 => idx.is_some_and(|value| (0..=3).contains(&value)),
            7 => idx.is_some_and(|value| (0..=15).contains(&value)),
            8 => *idx == Some(1),
            9 => *idx == Some(0),
            _ => false,
        },
        Order::Bishop { kind } => *kind <= 6,
        Order::Church { kind, idx, .. } => (1..=6).contains(kind) && idx.is_none_or(|idx| (0..10_000).contains(&idx)),
        Order::Sea { kind, idx, x } => (1..=6).contains(kind) && (0..1_000_000).contains(idx) && *x >= 0,
        Order::Fief { idx, kind } => index(*idx) && (1..=3).contains(kind),
        Order::Choose { kind } => matches!(kind, Some(0..=4)),
        Order::Battleorder {
            tag,
            idx,
            kind,
            x,
            y,
            to,
        } => {
            tag.is_none_or(|tag| tag == 0)
                && *idx <= 4
                && *kind <= 6
                && to.is_none()
                && (!(1..=4).contains(kind)
                    || x.is_some_and(coordinate) && y.is_some_and(coordinate))
        }
        Order::Crown {
            kind: Some(1),
            idx: Some(6 | 8 | 10),
            x: Some(amount),
            y: Some(8),
            rot: Some(0),
            ax: Some(0),
        } => (1..=500).contains(amount),
        Order::Crown {
            kind: Some(2),
            idx: None,
            x: None,
            y: None,
            rot: None,
            ax: None,
        } => true,
        _ => false,
    };
    if order.n as usize != position || !valid {
        return Err(format!("invalid native peer order {}", position + 1));
    }
    Ok(order)
}

fn tag_of(public_key: &str) -> i32 {
    let tag = public_key.encode_utf16().fold(7i64, |tag, char| {
        (tag * 31 + i64::from(char)) % 2_147_483_000
    });
    (tag + 1) as i32
}

pub fn replay(
    world: &mut World,
    kind: WorldKind,
    end: u64,
    entries: Vec<Entry>,
    trace: bool,
) -> Result<(), String> {
    replay_observed(world, kind, end, entries, |world| {
        if trace {
            crate::session::print_hashes(world);
        }
        Ok(())
    })
}

pub(crate) fn replay_observed(
    world: &mut World,
    kind: WorldKind,
    end: u64,
    entries: Vec<Entry>,
    mut after_orders: impl FnMut(&World) -> Result<(), String>,
) -> Result<(), String> {
    let first = world.tick();
    if entries
        .iter()
        .any(|entry| !(first..=end).contains(&entry.tick))
    {
        return Err(format!("orders must fall between ticks {first} and {end}"));
    }
    if entries
        .windows(2)
        .any(|p| p[1].tick < p[0].tick || p[1].n <= p[0].n)
    {
        return Err(
            "orders need nondecreasing ticks and strictly increasing sequence numbers".into(),
        );
    }
    if entries.iter().enumerate().any(|(index, entry)| {
        matches!(&entry.order, Order::Restart { .. })
            && (index != 0
                || entry.tick != 0
                || entry.n != 0
                || matches!(kind, WorldKind::RoyalCity))
    }) {
        return Err("restart must be the first order of a new village at tick 0".into());
    }
    let mut entries = entries.into_iter().peekable();
    loop {
        while let Some(entry) = entries.next_if(|entry| entry.tick == world.tick()) {
            entry.order.apply(world);
        }
        after_orders(world)?;
        if world.tick() == end {
            return Ok(());
        }
        kind.step(world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defence_actions_from_native_players_can_be_replayed() {
        let bridge = r#"{"tick":0,"n":0,"op":"bridge","idx":1,"kind":1}"#;
        assert!(parse_peer(bridge, 0).is_ok());
        assert!(parse_peer(&bridge.replace("\"kind\":1", "\"kind\":2"), 0).is_err());

        let pay = r#"{"tick":0,"n":0,"op":"bribe"}"#;
        let mut world = World::new(1337, 0, 0);
        assert!(world.cheat(3, 0, 0));
        assert!(world.cheat(4, 90, 200));
        let price = world.bribe_price();
        assert!(price > 0);
        let before = world.stocks()[8];
        let order = parse_peer(pay, 0).unwrap();
        replay(&mut world, WorldKind::Village, 0, vec![order], false).unwrap();
        assert_eq!(world.stocks()[8], before - price);
        assert!(world.bribe_greed() > 0);
    }

    #[test]
    fn ground_work_from_native_players_can_be_replayed() {
        let order = |rest: &str| format!(r#"{{"tick":0,"n":0,{rest}}}"#);
        let area = order(r#""op":"paint","kind":4,"x":10,"y":12,"units":[12,7],"rot":35"#);
        let raise = order(r#""op":"place","kind":33,"x":10,"y":12,"rot":0,"h":7.5"#);
        let rampart = order(r#""op":"batch","units":[34,10,12,0,34,14,12,0],"h":4.0"#);
        let houses = order(r#""op":"batch","units":[0,10,12,0,0,17,12,0]"#);
        let disc = order(r#""op":"paint","kind":0,"x":10,"y":12,"units":[16,0],"rot":0"#);
        for good in [&area, &raise, &rampart, &houses, &disc] {
            assert!(parse_peer(good, 0).is_ok(), "{good}");
        }
        for bad in [
            area.replace("[12,7]", "[12,61]"),
            area.replace("[12,7]", "[0,7]"),
            area.replace("35", "360"),
            disc.replace("[16,0]", "[17,0]"),
            raise.replace("7.5", "24.5"),
            raise.replace("7.5", "0.0"),
            raise.replace("\"kind\":33", "\"kind\":2"),
            rampart.replace("[34,10", "[2,10"),
            houses.replace("[0,10", "[19,10"),
        ] {
            assert!(parse_peer(&bad, 0).is_err(), "{bad}");
        }
        let mut world = World::new(24_718_116_680_949, 0, -300);
        let entry = parse_peer(&area, 0).unwrap();
        replay(&mut world, WorldKind::Village, 0, vec![entry], false).unwrap();
        assert_eq!(world.paints_flat()[2..], [12.0, 7.0, 35.0, 4.0]);
    }

    #[test]
    fn replay_applies_orders_at_each_boundary_and_rejects_repeated_sequences() {
        let mut world = World::new(1337, 0, 0);
        let invalid = serde_json::from_str(
            r#"[
                {"tick":0,"n":0,"op":"reserve","x":20,"y":0},
                {"tick":1,"n":0,"op":"armybridge","kind":1}
            ]"#,
        )
        .unwrap();
        let start = world.state_hash();
        assert!(replay(&mut world, WorldKind::Village, 1, invalid, false).is_err());
        assert_eq!(world.state_hash(), start);

        let orders = serde_json::from_str(
            r#"[
                {"tick":0,"n":0,"op":"reserve","x":20,"y":0},
                {"tick":1,"n":1,"op":"reserve","x":30,"y":12}
            ]"#,
        )
        .unwrap();
        let mut expected = World::new(1337, 0, 0);
        assert!(expected.set_reserves(20, 0));
        expected.step();
        assert!(expected.set_reserves(30, 12));
        replay(&mut world, WorldKind::Village, 1, orders, false).unwrap();
        assert_eq!(world.state_hash(), expected.state_hash());
    }
}
