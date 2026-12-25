//! Where each soldier of a marching army stands (tools/assets/src/marchfile.ts and the `slot` of
//! render/field.ts). The core records the track the army's head has walked and each
//! soldier's own way onto it, so the column follows the roads round buildings and narrows
//! where there is no room to walk abreast.

use std::{cell::RefCell, collections::HashMap};

use bevy::prelude::*;
use game_core::World;

/// Room across one soldier marching abreast.
const LANE: f32 = 0.9;
/// The army states of the core that matter here.
pub(crate) const IDLE: u8 = 0;
pub(crate) const ARRIVED: u8 = 5;
pub(crate) const FORMING: u8 = 10;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Spot {
    pub at: Vec2,
    /// The core's movement mode: 0 walking, 2 on the water.
    pub mode: u8,
    /// The way they face (the angle round the vertical axis), when the track gives one.
    pub yaw: Option<f32>,
}

/// A point on a track packed as [x, z, mode, distance] per waypoint.
fn march_point(points: &[f32], distance: f32) -> Option<Spot> {
    let count = points.len() / 4;
    if count == 0 {
        return None;
    }
    let (mut low, mut high) = (0, count - 1);
    while low < high {
        let middle = (low + high) / 2;
        if points[middle * 4 + 3] < distance {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let b = low * 4;
    let a = b.saturating_sub(4);
    let from = Vec2::new(points[a], points[a + 1]);
    let way = Vec2::new(points[b], points[b + 1]) - from;
    let length = points[b + 3] - points[a + 3];
    let t = if length > 0.0 {
        ((distance - points[a + 3]) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some(Spot {
        at: from + way * t,
        mode: points[b + 2] as u8,
        yaw: (length > 0.0).then(|| way.x.atan2(way.y)),
    })
}

/// Only soldiers released from the muster point and still travelling have a place behind
/// the leader.
fn march_slot(points: &[f32], dispatch: f32, rank: usize, gap: f32) -> Option<Spot> {
    let distance = dispatch - rank as f32 * gap;
    let end = *points.last()?;
    if rank > 0 && (distance <= 0.0 || distance >= end) {
        return None;
    }
    march_point(points, distance)
}

/// A final place follows the soldier's own approach in reverse, after the head has stopped.
fn arrival_slot(
    points: &[f32],
    dispatch: f32,
    rank: usize,
    troops: usize,
    heading: f32,
    settled: bool,
) -> Option<Spot> {
    let distance = dispatch - rank as f32 * (4.0 / troops.max(1) as f32).min(0.45);
    if !settled && distance < 0.0 {
        return None;
    }
    let spot = march_point(points, if settled { f32::NEG_INFINITY } else { -distance })?;
    Some(Spot {
        yaw: Some(spot.yaw.map_or(heading, |yaw| yaw + std::f32::consts::PI)),
        ..spot
    })
}

/// How many soldiers march side by side: a crowd walks two or three abreast, a handful in
/// single file.
fn march_lanes(count: usize) -> usize {
    match count {
        24.. => 3,
        8.. => 2,
        _ => 1,
    }
}

/// The free room beside each point of a track. Only walking legs have any: on water, a
/// felling leg or a bridge the column goes in single file.
fn track_rooms(points: &[f32], reach: impl Fn(Vec2, Vec2) -> f32) -> Vec<f32> {
    let count = points.len() / 4;
    let at = |i: usize| Vec2::new(points[i * 4], points[i * 4 + 1]);
    (0..count)
        .map(|i| {
            if points[i * 4 + 2] != 0.0 {
                return 0.0;
            }
            let way = at((i + 1).min(count - 1)) - at(i.saturating_sub(1));
            if way.length_squared() <= 1e-12 {
                return 0.0;
            }
            let across = Vec2::new(way.y, -way.x).normalize();
            reach(at(i), across).min(reach(at(i), -across))
        })
        .collect()
}

/// The room at a distance along a track: the smaller of the two points it lies between.
fn room_at(points: &[f32], rooms: &[f32], distance: f32) -> f32 {
    let count = points.len() / 4;
    if count == 0 || rooms.len() < count {
        return 0.0;
    }
    let (mut low, mut high) = (0, count - 1);
    while low < high {
        let middle = (low + high) / 2;
        if points[middle * 4 + 3] < distance {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    rooms[low].min(rooms[low.saturating_sub(1)])
}

/// Like [`march_slot`], but `lanes` abreast where the track has the room, and filing
/// through one behind another where it has not.
fn abreast_slot(
    points: &[f32],
    dispatch: f32,
    rank: usize,
    gap: f32,
    lanes: usize,
    rooms: &[f32],
) -> Option<Spot> {
    if lanes <= 1 {
        return march_slot(points, dispatch, rank, gap);
    }
    let (row, lane) = (rank / lanes, rank % lanes);
    let end = *points.last()?;
    let mut distance = dispatch - row as f32 * gap;
    if rank > 0 && (distance <= 0.0 || distance >= end) {
        return None;
    }
    let middle = (lanes - 1) as f32 / 2.0;
    if middle * LANE + 0.35 > room_at(points, rooms, distance) {
        distance -= gap * lane as f32 / lanes as f32;
        if rank > 0 && distance <= 0.0 {
            return None;
        }
        return march_point(points, distance);
    }
    let spot = march_point(points, distance)?;
    let Some(yaw) = spot.yaw else {
        return Some(spot);
    };
    let off = (lane as f32 - middle) * LANE;
    Some(Spot {
        at: spot.at + Vec2::new(yaw.cos(), -yaw.sin()) * off,
        ..spot
    })
}

/// The track of one group of an army: the main column (0), the riders (3) or the engines (4).
pub(crate) struct Track<'a> {
    /// How far along the track its first soldier has got.
    pub dispatch: f32,
    pub gap: f32,
    /// [x, z, mode, distance] per waypoint.
    pub points: &'a [f32],
}

impl Track<'_> {
    /// An army that stands still has a track of one point: the place itself.
    pub(crate) fn parked(&self) -> bool {
        self.points.len() == 4
    }

    /// The waypoint this many from the end.
    pub(crate) fn from_end(&self, back: usize) -> Option<Vec2> {
        let start = self.points.len().checked_sub(4 * (back + 1))?;
        Some(Vec2::new(self.points[start], self.points[start + 1]))
    }

    pub(crate) fn length(&self) -> f32 {
        self.points.last().copied().unwrap_or(0.0)
    }
}

/// The tracks and approaches of every field army, as the core packs them.
#[derive(Default)]
pub(crate) struct Files {
    tracks: Vec<f32>,
    approaches: Vec<f32>,
    /// (army, group) → where its record starts in `tracks`.
    track_at: HashMap<(u32, u8), usize>,
    /// (army, group, rank) → where its record starts in `approaches`.
    approach_at: HashMap<(u32, u8, usize), usize>,
}

/// Who asks for a place on the road.
#[derive(Clone, Copy)]
pub(crate) struct Marcher {
    pub army: u32,
    pub group: u8,
    pub rank: usize,
    /// How many march in the army.
    pub troops: usize,
    pub state: u8,
    pub facing: f32,
}

thread_local! {
    /// The room beside each route, worked out once per route: (army, group) → (route, rooms).
    static ROOMS: RefCell<HashMap<(u32, u8), (Vec<u32>, Vec<f32>)>> = RefCell::default();
}

impl Files {
    pub(crate) fn of(world: &World) -> Self {
        Self::packed(world.det_files_flat(), world.det_approaches_flat())
    }

    fn packed(tracks: Vec<f32>, approaches: Vec<f32>) -> Self {
        let (mut track_at, mut approach_at) = (HashMap::new(), HashMap::new());
        let mut at = 0;
        while at + 5 <= tracks.len() {
            track_at.insert((tracks[at] as u32, tracks[at + 1] as u8), at);
            at += 5 + tracks[at + 4] as usize * 4;
        }
        at = 0;
        while at + 4 <= approaches.len() {
            let head = &approaches[at..at + 4];
            approach_at.insert((head[0] as u32, head[1] as u8, head[2] as usize), at);
            at += 4 + head[3] as usize * 4;
        }
        Self {
            tracks,
            approaches,
            track_at,
            approach_at,
        }
    }

    pub(crate) fn track(&self, army: u32, group: u8) -> Option<Track<'_>> {
        let at = *self.track_at.get(&(army, group))?;
        let end = at + 5 + self.tracks[at + 4] as usize * 4;
        Some(Track {
            dispatch: self.tracks[at + 2],
            gap: self.tracks[at + 3],
            points: self.tracks.get(at + 5..end)?,
        })
    }

    fn approach(&self, army: u32, group: u8, rank: usize) -> Option<&[f32]> {
        let at = *self.approach_at.get(&(army, group, rank))?;
        let end = at + 4 + self.approaches[at + 3] as usize * 4;
        self.approaches.get(at + 4..end)
    }

    /// Where a soldier stands once the head of their group is `dispatch` along its track;
    /// `None` while they have no place on the road (not yet set out, or already at its end).
    pub(crate) fn slot(&self, world: &World, who: Marcher, dispatch: f32) -> Option<Spot> {
        let Marcher {
            army,
            group,
            rank,
            troops,
            state,
            facing,
        } = who;
        let track = self.track(army, group)?;
        let approach = self.approach(army, group, rank);
        let parked = track.parked();
        let progress = dispatch - rank as f32 * track.gap;
        if let Some(approach) = approach {
            if state == FORMING && parked {
                return arrival_slot(approach, dispatch, rank, troops, facing, false);
            }
            if (state == IDLE || state == ARRIVED) && parked {
                return arrival_slot(approach, dispatch, rank, 0, facing, true);
            }
            if progress <= 0.0 {
                return march_point(approach, progress);
            }
        }
        let lanes = if group == 0 { march_lanes(troops) } else { 1 };
        if lanes == 1 {
            return march_slot(track.points, dispatch, rank, track.gap);
        }
        ROOMS.with_borrow_mut(|cache| {
            let n = track.points.len();
            let route: Vec<u32> = [0, 1, n.saturating_sub(4), n.saturating_sub(3)]
                .iter()
                .filter_map(|&i| track.points.get(i))
                .map(|v| v.to_bits())
                .chain([n as u32])
                .collect();
            let entry = cache.entry((army, group)).or_default();
            if entry.0 != route {
                entry.1 = track_rooms(track.points, |at, way| {
                    world.member_reach(at.x, at.y, way.x, way.y, 1.8, 0)
                });
                entry.0 = route;
            }
            abreast_slot(track.points, dispatch, rank, track.gap, lanes, &entry.1)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Ten units east, then ten south.
    const TRACK: [f32; 12] = [0.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 20.0];

    #[test]
    fn the_column_follows_the_corner_of_its_track() {
        let head = march_slot(&TRACK, 14.0, 0, 2.0).unwrap();
        assert!(head.at.abs_diff_eq(Vec2::new(10.0, 4.0), 1e-4));
        let third = march_slot(&TRACK, 14.0, 3, 2.0).unwrap();
        assert!(third.at.abs_diff_eq(Vec2::new(8.0, 0.0), 1e-4));
        assert!(march_slot(&TRACK, 3.0, 2, 2.0).is_none(), "not yet set out");
    }

    #[test]
    fn records_are_found_by_army_group_and_rank() {
        let mut tracks = vec![7.0, 0.0, 14.0, 2.0, 3.0];
        tracks.extend(TRACK);
        tracks.extend([9.0, 3.0, 0.0, 2.0, 1.0, 5.0, 6.0, 0.0, 0.0]);
        let approaches = vec![7.0, 0.0, 2.0, 1.0, 1.0, 1.0, 0.0, -3.0];
        let files = Files::packed(tracks, approaches);
        let track = files.track(7, 0).unwrap();
        assert_eq!((track.dispatch, track.length(), track.parked()), (14.0, 20.0, false));
        assert_eq!(track.from_end(1), Some(Vec2::new(10.0, 0.0)));
        let riders = files.track(9, 3).unwrap();
        assert!(riders.parked() && riders.from_end(1).is_none());
        assert!(files.track(7, 3).is_none());
        assert_eq!(files.approach(7, 0, 2), Some(&[1.0, 1.0, 0.0, -3.0][..]));
        assert!(files.approach(7, 0, 1).is_none());
    }

    #[test]
    fn a_column_abreast_files_through_where_there_is_no_room() {
        let wide = [2.0; 3];
        let left = abreast_slot(&TRACK, 6.0, 0, 2.0, 2, &wide).unwrap();
        let right = abreast_slot(&TRACK, 6.0, 1, 2.0, 2, &wide).unwrap();
        assert!((left.at.distance(right.at) - LANE).abs() < 1e-4);
        assert!((left.at.x - right.at.x).abs() < 1e-4, "side by side, not behind");
        let narrow = abreast_slot(&TRACK, 6.0, 1, 2.0, 2, &[0.0; 3]).unwrap();
        assert!(narrow.at.abs_diff_eq(Vec2::new(5.0, 0.0), 1e-4));
    }
}
