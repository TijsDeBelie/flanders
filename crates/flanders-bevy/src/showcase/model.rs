//! The concentric model village from `web/src/modelvillage.ts`.

use super::*;

const INNER: f32 = 56.0;
const OUTER: f32 = 78.0;
const MOAT_RADIUS: f32 = 91.0;
const OUTER_PHASE: f32 = 0.3;

fn shape(radius: f32, angle: f32, phase: f32) -> f32 {
    radius
        * (1.0
            + 0.05 * (2.0 * angle + 0.6 + phase).sin()
            + 0.03 * (3.0 * angle + 1.9 + phase).sin())
}

fn point(radius: f32, angle: f32) -> (f32, f32) {
    (
        (radius * angle.cos()).round(),
        (radius * angle.sin()).round(),
    )
}

fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

fn outline(radius: f32, step: f32, start: f32, phase: f32) -> Vec<((f32, f32), f32)> {
    let mut ring = Vec::new();
    for i in 0..=720 {
        let angle = start + i as f32 * TAU / 720.0;
        let at = point(shape(radius, angle, phase), angle);
        if ring
            .last()
            .is_none_or(|&(previous, _)| distance(at, previous) >= step)
        {
            ring.push((at, angle));
        }
    }
    if ring.len() > 3 && distance(ring[0].0, ring[ring.len() - 1].0) < step * 0.7 {
        ring.pop();
    }
    ring
}

fn wall_ring(
    api: &mut Api,
    radius: f32,
    angle: f32,
    phase: f32,
    walls: &mut Vec<(f32, f32)>,
) -> (Vec<u32>, Option<u32>) {
    let ring = outline(radius, 5.6, angle, phase);
    let door = ring[0].0;
    let mut pieces = Vec::new();
    let mut positions = vec![Some(door)];
    let clear_of_door = |x: i32, y: i32| distance(door, (x as f32, y as f32)) >= 5.6;
    for &((x, y), _) in &ring[1..] {
        let wall = api.place(WALL, x, y, 0, 4.0, &clear_of_door);
        positions.push(wall.map(|i| api.at(i)));
        pieces.extend(wall);
    }
    let gate = api.place(GATE, door.0, door.1, 0, 0.0, &|_, _| true);
    walls.extend(gate.map(|i| api.at(i)));
    for (index, &at) in positions.iter().enumerate() {
        let after = positions[(index + 1) % positions.len()];
        if let (Some(a), Some(b)) = (at, after)
            && distance(a, b) > 7.5
        {
            pieces.extend(api.place(
                WALL,
                (a.0 + b.0) / 2.0,
                (a.1 + b.1) / 2.0,
                0,
                3.0,
                &clear_of_door,
            ));
        }
        if at.is_none() {
            let (x, y) = ring[index].0;
            pieces.extend(api.place(WALL, x, y, 0, 7.0, &clear_of_door));
        }
    }
    walls.extend(pieces.iter().map(|&i| api.at(i)));
    (pieces, gate)
}

fn towers(api: &mut Api, radius: f32, count: u32, phase: f32) -> Vec<u32> {
    (0..count)
        .filter_map(|i| {
            let angle = (i as f32 + 0.5) * TAU / count as f32;
            let (x, y) = point(shape(radius - 9.4, angle, phase), angle);
            api.place(TOWER, x, y, 0, 2.0, &|_, _| true)
        })
        .collect()
}

fn bailey(angle: f32, offset: f32) -> (f32, f32) {
    let radius = (shape(INNER, angle, 0.0) + shape(OUTER, angle, OUTER_PHASE)) / 2.0;
    point(radius + offset, angle)
}

fn housing(api: &mut Api, walls: &[(f32, f32)], reserved: &mut Vec<((f32, f32), f32)>) -> Vec<u32> {
    let mut houses = Vec::new();
    let mut house = |at: (f32, f32), search, limit| {
        if houses.len() >= limit
            || (at.1.abs() < 5.0 && at.0 > 40.0)
            || (at.0.abs() < 5.0 && at.1 > 40.0)
            || reserved
                .iter()
                .any(|&(occupied, radius)| distance(at, occupied) < radius + 4.4)
        {
            return;
        }
        let clear = |x, y| {
            walls
                .iter()
                .all(|&wall| distance(wall, (x as f32, y as f32)) >= 8.6)
        };
        if let Some(i) = api.place(HOUSE, at.0, at.1, 0, search, &clear) {
            houses.push(i);
            reserved.push((api.at(i), 3.2));
        }
    };
    for (radius, offset, phase, turn) in [(INNER, 8.5, 0.0, 0.0), (OUTER, -8.5, OUTER_PHASE, 0.11)]
    {
        let count = (TAU * (radius + offset) / 7.6) as u32;
        for i in 0..count {
            let angle = i as f32 * TAU / count as f32 + turn;
            house(point(shape(radius, angle, phase) + offset, angle), 2.0, 44);
        }
    }
    for degrees in (0..360).step_by(7) {
        for offset in [-6.0, 0.0, 6.0] {
            let turn = if offset == 0.0 { 0 } else { 3 };
            house(
                bailey(((degrees + turn) as f32).to_radians(), offset),
                1.0,
                40,
            );
        }
    }
    houses
}

fn moat_and_suburb(api: &mut Api, has_market: bool) -> Vec<u32> {
    let ring = outline(MOAT_RADIUS, 3.9, FRAC_PI_2, OUTER_PHASE);
    let mut wet = Vec::new();
    for &((x, y), angle) in &ring {
        let from_gate = ((angle - FRAC_PI_2 + PI).rem_euclid(TAU) - PI).abs();
        let width = if from_gate < 0.32 {
            1
        } else {
            (2.2 + 1.8 * (angle * 2.3 + 1.0).sin())
                .round()
                .clamp(0.0, 4.0) as u8
        };
        wet.push(
            api.place(MOAT, x, y, width, 4.0, &|_, _| true)
                .map(|i| api.at(i)),
        );
    }
    for (index, &at) in wet.iter().enumerate() {
        if let (Some(a), Some(b)) = (at, wet[(index + 1) % wet.len()])
            && distance(a, b) > 5.0
        {
            api.place(
                MOAT,
                (a.0 + b.0) / 2.0,
                (a.1 + b.1) / 2.0,
                3,
                0.0,
                &|_, _| true,
            );
        }
    }
    let (x, y) = ring[0].0;
    let water: Vec<_> = (-24..=24)
        .map(|i| i as f32 * 0.5)
        .filter(|&dy| api.wet(x, y + dy))
        .collect();
    let bank = water.last().copied().unwrap_or(4.0);
    let middle = water
        .first()
        .zip(water.last())
        .map_or(0.0, |(first, last)| (first + last) / 2.0);
    api.place(DRAWBRIDGE, x, y + middle, 0, 0.0, &|_, _| true);
    let suburb_y = y + bank + 7.0;
    api.place(WELL, x + 7.0, suburb_y + 3.0, 0, 2.0, &|_, _| true);
    if !has_market {
        api.place(MARKET, x, suburb_y + 28.0, 0, 7.0, &|_, _| true);
    }
    [
        (0.0, 0.0),
        (-7.0, 3.0),
        (-9.0, 11.0),
        (9.0, 12.0),
        (-17.0, 5.0),
        (17.0, 6.0),
        (-16.0, 17.0),
        (16.0, 19.0),
    ]
    .into_iter()
    .filter_map(|(dx, dy)| api.place(HOUSE, x + dx, suburb_y + dy, 0, 2.0, &|_, _| true))
    .collect()
}

fn dry_spot(api: &Api, direction: f32, radius: f32) -> Option<(f32, f32)> {
    for turn in [0.0, 8.0, -8.0, 16.0, -16.0] {
        for offset in [0.0, -5.0, 5.0, -9.0] {
            let at = point(radius + offset, (direction + turn).to_radians());
            if [(0.0, 0.0), (7.0, 0.0), (-7.0, 0.0), (0.0, 7.0), (0.0, -7.0)]
                .iter()
                .all(|&(x, y)| !api.wet(at.0 + x, at.1 + y))
            {
                return Some(at);
            }
        }
    }
    None
}

fn outer_works(api: &mut Api) {
    let beyond_moat = |x: i32, y: i32| (x as f32).hypot(y as f32) >= 98.0;
    for (resource, kind, direction) in [
        (0, QUARRY, 0.0),
        (1, CLAY_PIT, 58.0),
        (2, IRON_MINE, 150.0),
        (3, GOLD_MINE, 270.0),
    ] {
        let Some((x, y)) = dry_spot(api, direction, 108.0) else {
            continue;
        };
        if !api.deposit(resource, x as i32, y as i32) {
            continue;
        }
        let inset = 1.0 - 7.0 / x.hypot(y);
        let placed = api.place(kind, x * inset, y * inset, 0, 7.0, &beyond_moat);
        if let (CLAY_PIT, Some(i)) = (kind, placed) {
            let (cx, cy) = api.at(i);
            let angle = cy.atan2(cx);
            api.place(
                BRICKWORKS,
                cx - angle.sin() * 12.0,
                cy + angle.cos() * 12.0,
                0,
                6.0,
                &beyond_moat,
            );
            api.place(
                CHARCOAL,
                cx + angle.sin() * 12.0,
                cy - angle.cos() * 12.0,
                0,
                6.0,
                &beyond_moat,
            );
        }
    }
    for (from, to) in [(125.0, 245.0), (245.0, 485.0), (0.0, 360.0)] {
        if let [x, y, ..] = api.world.forest_spot(101.0, 111.0, from, to)[..] {
            api.grove(x as i32, y as i32, 24);
            let angle = y.atan2(x);
            api.place(WOODCUTTER, x, y, 0, 6.0, &beyond_moat);
            if api
                .place(
                    SAWMILL,
                    x - angle.cos() * 12.0,
                    y - angle.sin() * 12.0,
                    0,
                    8.0,
                    &beyond_moat,
                )
                .is_none()
            {
                api.place(
                    SAWMILL,
                    x + angle.sin() * 14.0,
                    y + angle.cos() * 14.0,
                    0,
                    10.0,
                    &beyond_moat,
                );
            }
            break;
        }
    }
    for direction in [30.0, 125.0, 180.0, 240.0, 300.0, 335.0] {
        if let Some((x, y)) = dry_spot(api, direction, 105.0) {
            api.place(FARM, x, y, 0, 8.0, &beyond_moat);
        }
    }
}

pub(super) fn plan(api: &mut Api) {
    api.clear_land(126);
    api.fill();
    api.up(Some(0), 3);
    let mut reserved = vec![((0.0, 0.0), 30.0)];
    let mut keep = None;
    for (kind, x, y, radius, tier) in [
        (KEEP, 0.0, -42.0, 10.0, 3),
        (CHAPEL, -43.0, -2.0, 8.0, 2),
        (COURTHOUSE, 32.0, -29.0, 7.0, 0),
        (BARRACKS, 32.0, 29.0, 8.0, 0),
        (WELL, -4.0, 42.0, 2.0, 0),
        (GARDEN, -32.0, 29.0, 5.0, 0),
    ] {
        let placed = api.place(kind, x, y, 0, 3.0, &|_, _| true);
        if let Some(i) = placed {
            reserved.push((api.at(i), radius));
        }
        api.up(placed, tier);
        if kind == KEEP {
            keep = placed;
        }
    }
    let inner_towers = towers(api, INNER, 8, 0.0);
    let outer_towers = towers(api, OUTER, 12, OUTER_PHASE);
    api.fill();
    let mut walls = Vec::new();
    let (inner, inner_gate) = wall_ring(api, INNER, 0.0, 0.0, &mut walls);
    let (outer, outer_gate) = wall_ring(api, OUTER, FRAC_PI_2, OUTER_PHASE, &mut walls);
    api.fill();
    let mut has_market = false;
    for (kind, direction, radius) in [
        (STOREHOUSE, -33.0_f32, 4.2),
        (BLACKSMITH, 172.0, 4.0),
        (BUILDERS, -62.0, 4.5),
        (MARKET, 122.0, 5.5),
        (PARK, 58.0, 4.0),
        (GARDEN, 20.0, 3.4),
    ] {
        let (x, y) = bailey(direction.to_radians(), 0.0);
        let clear = |x, y| {
            walls
                .iter()
                .all(|&wall| distance(wall, (x as f32, y as f32)) >= radius + 5.4)
        };
        if let Some(i) = api.place(kind, x, y, 0, 4.0, &clear) {
            reserved.push((api.at(i), radius));
            has_market |= kind == MARKET;
        }
    }
    let houses = housing(api, &walls, &mut reserved);
    let suburb = moat_and_suburb(api, has_market);
    outer_works(api);

    for (ring, gate, towers, tier) in [
        (&inner, inner_gate, &inner_towers, 3),
        (&outer, outer_gate, &outer_towers, 2),
    ] {
        for &i in ring {
            api.up(Some(i), tier);
        }
        api.up(gate, tier);
        api.fill();
        for &i in towers {
            api.up(Some(i), tier);
        }
    }
    for &i in houses.iter().step_by(2).chain(&suburb) {
        api.up(Some(i), 1);
    }
    api.fill();
    for (ring, options) in [
        (&inner, [(5, 1, 0), (7, 3, 3), (9, 4, 1)]),
        (&outer, [(6, 2, 0), (8, 5, 2), (5, 4, 1)]),
    ] {
        for (index, &i) in ring.iter().enumerate() {
            for (step, offset, bit) in options {
                if index % step == offset {
                    api.option(i, bit);
                }
            }
        }
    }
    for (index, &i) in inner_towers.iter().enumerate() {
        api.option(i, if index % 2 == 0 { 0 } else { 2 });
    }
    for (index, &i) in outer_towers.iter().enumerate() {
        api.option(i, if index % 2 == 0 { 3 } else { 0 });
        if index % 3 == 0 {
            api.option(i, 1);
        }
    }
    if let Some(keep) = keep {
        for bit in 0..3 {
            api.option(keep, bit);
        }
    }
    for pair in houses.chunks(3) {
        for (bit, &i) in pair.iter().take(2).enumerate() {
            api.option(i, bit as u8);
        }
    }
    api.fill();
    for (kind, count) in [(1, 40), (0, 20), (2, 12)] {
        api.soldiers(kind, count);
    }
    if let Some(keep) = keep {
        api.garrison(keep, 8);
    }
    for &i in inner_towers.iter().chain(&outer_towers) {
        api.garrison(i, 3);
    }
}
