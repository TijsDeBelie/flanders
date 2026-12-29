//! Gifts from computer lords, and the mule trains of the mines with their guards.
use super::*;
use crate::ai::Ai;

/// A rich village of tag 5 with a lord of this temper, and what it thinks of village 9.
fn lord(temper: u32, relation: i32) -> (World, Ai) {
    let mut w = World::new(7, 0, 0);
    w.stock = [400; N_RES]; w.stock[GR as usize] = 900;
    if relation != 0 { w.opinion_add(9, OP_GIFT, relation); }
    let ai = (0..90).map(|k| Ai::new(5, k, 6 + k % 12, 5)).find(|ai| ai.personality() == temper).expect("there are lords of every temper");
    (w, ai)
}
/// The days of the coming 24 on which a gift sets out, and of what.
fn gifts(temper: u32, relation: i32, theirs: [i32; N_RES]) -> Vec<(u64, u8)> {
    let (mut w, mut ai) = lord(temper, relation);
    (0..24).filter_map(|day| {
        w.tick = day * DAY; w.caravans.clear(); w.stock[GR as usize] = 900;
        ai.give(&mut w, 9, 200.0, &theirs, 20).then(|| (day, w.caravans[0].res & !GIFT_FLAG))
    }).collect()
}

#[test]
fn a_neighbour_helps_in_need_and_a_friend_sends_a_present() {
    let (rich, mut hungry) = ([300; N_RES], [300; N_RES]);
    for r in [GR, FI, BD, SF] { hungry[r as usize] = 0; }
    assert!(gifts(0, 0, rich).is_empty(), "nothing without a reason");
    let help = gifts(0, 0, hungry);
    assert!(help.len() >= 7 && help.iter().all(|g| g.1 == GR), "bread for the hungry: {help:?}");
    assert!(gifts(2, 0, hungry).is_empty(), "but not from a fierce lord who does not know them");
    let mut cold = rich; cold[W as usize] = 2;
    assert!(gifts(0, 0, cold).iter().all(|g| g.1 == W) && !gifts(0, 0, cold).is_empty());
    assert_eq!(gifts(0, 45, rich).len(), 3, "a friend sends something every eighth day");
}

#[test]
fn a_gift_takes_only_what_can_be_missed_and_one_at_a_time() {
    let (mut w, mut ai) = lord(0, 60);
    w.stock = [70; N_RES];
    assert!((0..24).all(|day| { w.tick = day * DAY; !ai.give(&mut w, 9, 200.0, &[0; N_RES], 20) }), "a poor lord keeps what he has");
    w.stock[GR as usize] = 900;
    let sent = (0..24).filter(|day| { w.tick = day * DAY; ai.give(&mut w, 9, 200.0, &[0; N_RES], 20) }).count();
    assert_eq!(sent, 1, "no second one while the first is on the road");
    assert!(w.stock[GR as usize] >= 860);
    assert!(!ai.give(&mut w, 0, 200.0, &[0; N_RES], 20) && !ai.give(&mut w, 9, 200.0, &[], 20));
}

#[test]
fn guards_keep_outlaws_from_a_mule_train() {
    assert_eq!((World::cart_guards(3), World::cart_guards(4), World::cart_guards(7)), (0, 0, 3));
    assert!(World::cart_risk(4) > World::cart_risk(5) && World::cart_risk(8) < World::cart_risk(4) / 3.0);
    assert!(World::cart_risk(500) > 0.0, "never quite safe");
}

#[test]
fn a_mule_train_is_seen_on_its_way_home() {
    let mut w = World::new(7, 0, 0);
    w.wilds.fit(w.seed);
    assert!(w.mule_trains().is_empty() && w.mule_shafts().is_empty());
    let (_, x, y) = terrain::mineshafts(w.seed)[0];
    let s = &mut w.wilds.shafts[0];
    s.garrison[0] = 6; s.cart = 8; s.cart_due = 5000;
    let trains = w.mule_trains();
    assert_eq!((trains[0].x, trains[0].y, trains[0].amount, trains[0].due, trains[0].guards), (x, y, 8, 5000, 2));
    assert!(trains[0].start < trains[0].due);
    let way = w.mule_way(0);
    assert!((way[0] - x).hypot(way[1] - y) < 12.0, "from the mine");
    let (hx, hy) = (w.buildings[0].x, w.buildings[0].y); let n = way.len();
    assert!((way[n - 2] - hx).hypot(way[n - 1] - hy) < 20.0, "to the hall");
    w.tick = 5000;
    assert!(w.mule_trains().is_empty(), "it is home");
}
