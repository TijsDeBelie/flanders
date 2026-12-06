//! Opinion with reasons, honour and defiance (feudal.rs, docs/FEUDAL-PLAN.md phase 1).
use super::*;
use crate::feudal::*;

fn world() -> World { let mut w = World::new(1337, 0, 0); w.stock = [300; N_RES]; w }
/// Move to the start of day `d` and run the daily turn of the opinions.
fn day(w: &mut World, d: u64) { w.tick = d * DAY; w.opinion_day(); }
/// Step the world until every errand on the road has arrived.
fn until_arrived(w: &mut World) { for _ in 0..4000 { if w.journeys.is_empty() { return; } w.step(); w.stock[GR as usize] = 300; } panic!("the errand never arrived"); }
fn reasons(w: &World, tag: i32) -> Vec<(i32, i32)> { w.opinion_flat(tag).chunks(3).map(|c| (c[0], c[1])).collect() }

#[test]
fn the_relation_is_the_sum_of_its_reasons_clamped() {
    let mut w = world();
    w.opinion_add(7, OP_GIFT, 8); w.opinion_add(7, OP_TRADE, 2); w.rel_add(7, 5);
    assert_eq!(w.relation(7), 15);
    assert_eq!(reasons(&w, 7), vec![(OP_GIFT as i32, 8), (OP_TRADE as i32, 2), (OP_OLD as i32, 5)]);
    w.opinion_add(7, OP_ATTACKED, 0); assert_eq!(w.relation(7), -25, "an attack weighs -40");
    w.opinion_add(7, OP_ATTACKED, 0); assert_eq!(w.relation(7), -25, "a second attack renews the grudge, it does not stack");
    w.rel_add(7, -100); w.opinion_add(7, OP_TREACHERY, 0); assert_eq!(w.relation(7), -100, "clamped at -100");
    let mut u = world(); u.rel_add(3, 90); u.opinion_add(3, OP_GIFT, 30); assert_eq!(u.relation(3), 100, "clamped at 100");
    assert_eq!(u.relation(4), 0, "a stranger is neutral");
    assert_eq!(u.relation_with_honour(3, 0), 100);
    assert_eq!(world().relation_with_honour(9, 100), 10, "honour 100 adds 10");
    assert_eq!(world().relation_with_honour(9, 0), -10, "honour 0 takes 10");
    assert_eq!(honour_opinion(50), 0);
}

#[test]
fn grudges_run_out_and_gifts_fade() {
    let mut w = world();
    w.opinion_add(7, OP_ATTACKED, 0); w.opinion_add(7, OP_GIFT, 8);
    assert_eq!(w.opinion_flat(7)[2], 60, "60 days left");
    day(&mut w, 30); assert_eq!(w.opinion_flat(7)[2], 30);
    day(&mut w, 59); assert!(reasons(&w, 7).iter().any(|r| r.0 == OP_ATTACKED as i32));
    w.tick = 60 * DAY; assert!(!reasons(&w, 7).iter().any(|r| r.0 == OP_ATTACKED as i32), "gone the moment it runs out, before the daily turn");
    day(&mut w, 60); assert!(!w.opinions.iter().any(|o| o.reason == OP_ATTACKED), "and pruned on the daily turn");
    assert!(w.relation(7) < 8 && w.relation(7) >= 0, "the gift faded: {}", w.relation(7));
    for d in 61..100 { day(&mut w, d); }
    assert_eq!(w.relation(7), 0); assert!(w.opinions.is_empty(), "nothing left to remember");
}

#[test]
fn gifts_stack_only_so_far() {
    let mut w = world();
    for _ in 0..10 { w.opinion_add(7, OP_GIFT, 8); }
    assert_eq!(w.relation(7), GIFT_CAP);
    for _ in 0..30 { w.opinion_add(7, OP_TRADE, 2); }
    assert_eq!(w.relation(7), GIFT_CAP + TRADE_CAP);
    // envoys go through the same cap
    let mut e = world(); for d in 0..8 { e.tick = d * 4 * DAY; assert_eq!(e.envoy(7), 0); } assert_eq!(e.relation(7), GIFT_CAP);
}

#[test]
fn a_marriage_adds_and_keeps_its_floor() {
    let mut w = world(); w.rel_add(7, 35);
    assert_eq!(w.marriage(7), 0); assert_eq!(w.relation(7), 35 + MARRIED_BONUS);
    assert!(reasons(&w, 7).contains(&(OP_MARRIED as i32, MARRIED_BONUS)));
    w.rel_add(7, -100); w.opinion_add(7, OP_ATTACKED, 0); assert_eq!(w.relation(7), MARRIED_FLOOR, "a marriage keeps relations from falling below 20");
    w.declare_war(7); assert!(!w.married_to(7)); assert!(w.relation(7) <= -80);
}

#[test]
fn defiance_then_war_costs_no_honour() {
    let mut w = world(); w.rel_add(7, 40); w.treaty_set(7, TREATY_PEACE, 30); w.marriage(7);
    assert_eq!(w.journey_start(JK_DEFY, 7, 0, 100.0), 0);
    assert_eq!(w.journey_start(JK_DEFY, 7, 0, 100.0), -7, "one at a time");
    assert!(w.has_treaty(7, TREATY_PEACE) && w.married_to(7), "nothing happens before the herald arrives");
    until_arrived(&mut w);
    assert!(!w.has_treaty(7, TREATY_PEACE) && !w.married_to(7), "the defiance ends treaties and marriage");
    assert_eq!(w.honour(), HONOUR_START - HONOUR_UNJUST_DEFIANCE, "they did us no wrong: defying them costs 10");
    assert_eq!(w.defied_flat().len(), 2);
    assert!(!w.war_lawful_now(7), "not lawful the moment the defiance arrives");
    let h = w.honour();
    w.tick += DEFY_DAYS * DAY;
    assert!(w.war_lawful_now(7));
    w.declare_war(7);
    assert_eq!(w.honour(), h, "a war after a defiance costs no honour");
    assert_eq!(w.war_lawful(7), 1); assert_eq!(w.war_record_flat()[2], 1);
    assert!(w.relation(7) <= -80);
    // too late: the defiance has lapsed
    let mut late = world(); late.defiance_arrived(5); late.tick += DEFY_LASTS * DAY; let h = late.honour(); late.declare_war(5);
    assert_eq!(late.honour(), h - HONOUR_WAR_WITHOUT_DEFIANCE, "a defiance a month old no longer covers a war");
}

#[test]
fn war_without_defiance_costs_honour_and_the_target_remembers() {
    let mut w = world(); w.take_events();
    assert_eq!(w.journey_start(JK_WAR, 7, 0, 100.0), 0);
    until_arrived(&mut w);
    assert_eq!(w.honour(), HONOUR_START - HONOUR_WAR_WITHOUT_DEFIANCE);
    assert_eq!(w.war_lawful(7), 0); assert_eq!(w.war_lawful(8), -1);
    let ev = w.take_events();
    assert!(ev.chunks(4).any(|e| e[0] == EV_DIPLO && e[1] == 5 && e[2] == HONOUR_WAR_WITHOUT_DEFIANCE), "the event says so: {ev:?}");
    // the target hears of it through its own command
    let mut t = world(); t.rel_add(1, 50); t.treaty_set(1, TREATY_PEACE, 30);
    assert_eq!(t.hear(JK_WAR, 1, false), 0);
    assert!(!t.has_treaty(1, TREATY_PEACE), "the target's treaties end too");
    assert!(reasons(&t, 1).contains(&(OP_TREACHERY as i32, -50)));
    assert!(t.relation(1) <= -100 + 1);
    assert!(t.wronged_by(1), "war on them back is lawful");
    let h = t.honour(); t.declare_war(1); assert_eq!(t.honour(), h, "answering a treacherous war costs nothing");
    // a lawful war is not treachery for the target
    let mut l = world(); l.hear(JK_DEFY, 1, false); l.hear(JK_WAR, 1, true);
    assert!(!reasons(&l, 1).iter().any(|r| r.0 == OP_TREACHERY as i32));
    assert!(reasons(&l, 1).contains(&(OP_DEFIED as i32, -20)));
    // third parties who hear of it
    let mut n = world(); n.hear(HEAR_TREACHERY, 1, false); assert_eq!(n.relation(1), -15);
    assert_eq!(n.hear(42, 1, false), -1); assert_eq!(n.hear(JK_WAR, 0, false), -1);
}

#[test]
fn defying_a_village_that_wronged_us_is_free() {
    let mut w = world();
    w.start_raid(0.5, &[3, 0, 0, 0, 0, 0], 7); w.battle = None;   // they march on us
    assert!(w.wronged_by(7));
    w.defiance_arrived(7);
    assert_eq!(w.honour(), HONOUR_START, "they attacked us first");
    w.declare_war(7); assert_eq!(w.honour(), HONOUR_START, "and war on them is lawful");
}

#[test]
fn honour_comes_back_slowly_and_only_to_fifty() {
    let mut w = world(); w.honour = 20;
    for d in 1..=100 { day(&mut w, d); }
    assert_eq!(w.honour(), 30, "1 point every 10 days");
    w.honour = 49; for d in 101..=300 { day(&mut w, d); } assert_eq!(w.honour(), HONOUR_START, "it stops at 50");
    w.honour = 80; for d in 301..=400 { day(&mut w, d); } assert_eq!(w.honour(), 80, "honour above 50 is kept");
    let mut z = world(); for _ in 0..6 { z.war_begins(9); } assert_eq!(z.honour(), 0, "never below 0");
}

#[test]
fn the_list_is_capped_deterministically() {
    let mut w = world();
    for t in 1..=(MAX_OPINIONS as i32 + 40) { w.rel_add(t, 1 + t % 5); }
    assert_eq!(w.opinions.len(), MAX_OPINIONS);
    w.opinion_add(9999, OP_TREACHERY, 0);
    assert!(w.opinions.iter().any(|o| o.tag == 9999), "a strong grudge makes room for itself");
    assert_eq!(w.opinions.len(), MAX_OPINIONS);
    let mut v = world(); for t in 1..=(MAX_OPINIONS as i32 + 40) { v.rel_add(t, 1 + t % 5); } v.opinion_add(9999, OP_TREACHERY, 0);
    assert_eq!(v.state_hash(), w.state_hash(), "every peer drops the same");
}

#[test]
fn opinions_honour_and_defiances_survive_a_snapshot_and_are_hashed() {
    let mut w = world();
    w.rel_add(7, 12); w.opinion_add(7, OP_GIFT, 16); w.opinion_add(8, OP_ATTACKED, 0); w.married.push(9);
    w.defiance_arrived(8); w.tick += 5 * DAY; w.declare_war(8); w.declare_war(5);
    assert!(w.honour() < HONOUR_START);
    let back = world_restore(&w.snapshot()).expect("restores");
    assert_eq!(back.opinions, w.opinions); assert_eq!(back.honour, w.honour); assert_eq!(back.defied, w.defied); assert_eq!(back.wars, w.wars);
    assert_eq!(back.state_hash(), w.state_hash());
    assert!(back.snapshot() == w.snapshot());
    let mut other = world_restore(&w.snapshot()).unwrap(); other.honour += 1; assert_ne!(other.state_hash(), w.state_hash(), "honour is in the hash");
    let mut other = world_restore(&w.snapshot()).unwrap(); other.opinions[0].value += 1; assert_ne!(other.state_hash(), w.state_hash(), "opinions are in the hash");
    let mut other = world_restore(&w.snapshot()).unwrap(); other.defied.clear(); assert_ne!(other.state_hash(), w.state_hash(), "defiances are in the hash");
    // nonsense is refused
    let spoils: [fn(&mut World); 3] = [|w| w.honour = 101, |w| w.opinions.push(Opinion { tag: 3, reason: 99, value: 5, until: 0 }), |w| w.opinions.push(Opinion { tag: 7, reason: OP_OLD, value: 5, until: 0 })];
    for spoil in spoils {
        let mut bad = world_restore(&w.snapshot()).unwrap(); spoil(&mut bad); assert!(world_restore(&bad.snapshot()).is_none());
    }
}

/// Turn a snapshot of the newest layout into one of layout I: the Crown's block (K) and the opinions' block (J) are dropped.
fn as_layout_i(bytes: &[u8]) -> Vec<u8> {
    let strip = |b: &[u8]| { let n = b.len(); let len = u32::from_le_bytes(b[n - 4..].try_into().unwrap()) as usize; b[..n - 4 - len].to_vec() };
    let mut v = strip(&strip(bytes)); v[..8].copy_from_slice(b"FLWORLDI"); v
}

#[test]
fn a_snapshot_from_before_opinions_had_reasons_still_loads() {
    let mut w = world(); w.married.push(9);
    w.old_relations = vec![(7, 33), (8, -50), (9, 40)];
    let back = world_restore(&as_layout_i(&w.snapshot())).expect("an older snapshot restores");
    assert_eq!(back.honour(), HONOUR_START);
    assert_eq!(back.relation(7), 33); assert_eq!(back.relation(8), -50); assert_eq!(back.relation(9), 40, "the marriage's bonus is not counted twice");
    assert_eq!(reasons(&back, 7), vec![(OP_OLD as i32, 33)], "one modifier of old feelings");
    assert!(back.old_relations.is_empty());
    // and it fades as the number did
    let mut b = back; for d in 1..=30 { day(&mut b, d); } assert_eq!(b.relation(7), 23);
}

#[test]
fn defiance_and_hearing_replay_the_same() {
    let run = || {
        let mut w = world(); w.rel_add(4, 20);
        w.journey_start(JK_DEFY, 4, 0, 200.0); w.journey_start(JK_ENVOY, 6, 0, 50.0);
        for t in 0..1500 { w.step(); w.stock[GR as usize] = 300; if t == 900 { w.journey_start(JK_WAR, 4, 0, 50.0); } if t == 1000 { w.hear(JK_WAR, 6, false); } }
        (w.state_hash(), w.honour(), w.relations_flat())
    };
    let a = run(); assert_eq!(a, run());
    assert_eq!(a.1, HONOUR_START - HONOUR_UNJUST_DEFIANCE, "the war came well after the defiance: only the defiance cost honour");
}

#[test]
fn war_brings_even_a_devoted_village_down_to_minus_eighty() {
    let mut w = world(); w.rel_add(7, 70); w.opinion_add(7, OP_GIFT, 30);
    w.declare_war(7); assert_eq!(w.relation(7), -80, "the old -80 - max(r, 0)");
    let mut t = world(); t.rel_add(1, 90); t.hear(JK_WAR, 1, true); assert_eq!(t.relation(1), -80);
    assert!(world_restore(&w.snapshot()).is_some(), "a war of -170 is a valid modifier");
}
