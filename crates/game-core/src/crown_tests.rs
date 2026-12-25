//! The Crown, without the map (crown.rs, docs/FEUDAL-PLAN.md phase 2a).
use super::*;
use crate::crown::*;
use crate::feudal::*;

fn world() -> World { let mut w = World::new(1337, 0, 0); w.stock = [300; N_RES]; w }
/// Move to the start of day `d` and run the Crown's day.
fn day(w: &mut World, d: u64) { w.tick = d * DAY; w.opinion_day(); w.crown_day(); }
/// Let every cart on the road to the Crown arrive, and every cart coming back unload.
fn carts_arrive(w: &mut World) {
    if let Some(eta) = w.caravans.iter().filter(|c| c.to == CROWN).map(|c| c.eta).max() { w.tick = w.tick.max(eta); w.caravan_step(); }
    if let Some(eta) = w.crown.returns.iter().map(|c| c.eta).max() { w.tick = w.tick.max(eta); w.caravan_step(); }
}
fn has_reason(w: &World, reason: u8) -> Option<i32> { w.opinion_flat(CROWN).chunks(3).find(|c| c[0] == reason as i32).map(|c| c[1]) }
fn keep(w: &mut World) { let mut b = w.buildings[0].clone(); b.kind = KEEP; b.x += 30.0; w.buildings.push(b); }
/// The first good the Crown buys (`want` 1) or sells (2) today.
fn good_it(w: &World, deals: i32) -> (u8, usize) {
    let m = w.crown_market_flat(); let i = m.chunks(8).position(|c| c[3] == deals).expect("some good is dealt in that way today");
    (m[i * 8] as u8, i)
}
/// Send a trade cart to the Crown now and have it decided at once (as on arrival), returning the reason the Crown gave (0 accepted).
fn decide(w: &mut World, res: u8, amount: i32, want: u8, ask: i32) -> u8 {
    w.crown.orders.push(CrownOrder { start: w.tick, res, amount, want, ask });
    let before = w.crown.returns.len();
    w.crown_cart_arrived(res, amount, w.tick);
    w.crown.returns.get(before).map_or(0, |c| c.reason)
}

#[test]
fn every_village_starts_as_a_tenant_in_chief_and_the_crown_counts_its_honour() {
    let mut w = world();
    assert_eq!(w.relation(CROWN), FEALTY_BONUS, "fealty, honour 50 adds nothing");
    assert!(w.opinion_flat(CROWN).chunks(3).any(|c| c[0] == OP_FEALTY as i32 && c[1] == FEALTY_BONUS));
    w.honour = 0; assert_eq!(w.relation(CROWN), FEALTY_BONUS - 10, "low honour costs the Crown's favour");
    assert!(!w.crown_licence(), "a new village holds no licence");
    w.opinion_add(CROWN, OP_GIFT, 8);
    assert!(w.relations_flat().chunks(4).all(|c| c[0] != CROWN), "the Crown has its own card, not a line among the villages");
}

#[test]
fn renown_makes_a_village_eligible_and_the_crown_grants_the_title() {
    let mut w = world(); w.population = 200;
    assert_eq!(World::title_of(w.renown()), 1, "renown enough for a baron");
    w.crown_titles(); assert_eq!(w.realm.title, 0, "fealty alone (15) is not enough: the Crown wants 20");
    assert_eq!(w.crown_flat()[11], 1, "eligible"); assert_eq!(w.crown_flat()[12], 0);
    w.opinion_add(CROWN, OP_TRIBUTE_PAID, 0); assert!(w.relation(CROWN) >= GRANT_OPINION);
    w.crown_titles(); assert_eq!(w.realm.title, 1, "granted");
    assert!(w.crown_licence(), "a title brings the licence to crenellate");
    w.population = 800; w.crown_titles(); assert_eq!(w.realm.title, 2, "one step a day"); w.crown_titles(); assert_eq!(w.realm.title, 3);
    // the realm's day does the same
    let mut v = world(); v.population = 200; v.opinion_add(CROWN, OP_TRIBUTE_PAID, 0); v.tick = 3 * DAY; v.realm_step(); assert_eq!(v.realm.title, 1);
    // a title once granted is kept, whatever the Crown thinks later
    v.opinion_add(CROWN, OP_TURNED_AWAY, 0); v.population = 10; v.tick = 4 * DAY; v.realm_step(); assert_eq!(v.realm.title, 1);
}

#[test]
fn tribute_is_demanded_each_season_and_paid_when_the_carts_arrive() {
    let mut w = world();
    for d in 1..10 { day(&mut w, d); } assert_eq!(w.crown.owed, [0; 3], "nothing before the first season is out");
    day(&mut w, 10);
    assert_eq!(w.crown.owed, TRIBUTE[0], "a Lord owes 40 grain"); assert_eq!(w.crown.due, (10 + TRIBUTE_DAYS) * DAY);
    assert_eq!(w.choice_flat()[0], CH_TRIBUTE as i32); assert_eq!(w.choice_cost(0), vec![GR as i32, 40]);
    let grain = w.stock[GR as usize];
    assert_eq!(w.choose(0), 0);
    assert_eq!(w.stock[GR as usize], grain - 40); assert_eq!(w.crown.owed, TRIBUTE[0], "owed until it arrives");
    let cart = w.caravans.iter().find(|c| c.to == CROWN).expect("a cart sets out for the Crown");
    let days = (cart.eta - cart.start) as f32 / DAY as f32; assert!((1.5..5.0).contains(&days), "a couple of days on the road: {days}");
    carts_arrive(&mut w);
    assert_eq!(w.crown.owed, [0; 3]); assert_eq!(w.crown.due, 0);
    assert_eq!(has_reason(&w, OP_TRIBUTE_PAID), Some(10)); assert_eq!(w.relation(CROWN), 25);
    assert!(w.crown.returns.is_empty(), "nothing to send back");
    // a Duke owes far more
    let mut d = world(); d.realm.title = 3; day(&mut d, 10); assert_eq!(d.crown.owed, [300, 60, 100]);
    // tribute goes up a quarter while the Crown thinks ill of the village
    let mut b = world(); b.rel_add(CROWN, -40); day(&mut b, 10); assert_eq!(b.crown.owed, [50, 0, 0]);
}

#[test]
fn overdue_tribute_costs_more_each_day_and_late_is_better_than_never() {
    let mut w = world(); day(&mut w, 10); w.choose(1);
    assert!(w.choice_flat().is_empty(), "not now: nothing is sent");
    for d in 11..=16 { day(&mut w, d); } assert_eq!(has_reason(&w, OP_TRIBUTE_LATE), None, "not yet overdue on the day it is due");
    day(&mut w, 17); assert_eq!(has_reason(&w, OP_TRIBUTE_LATE), Some(-1));
    day(&mut w, 18); assert_eq!(has_reason(&w, OP_TRIBUTE_LATE), Some(-1 + 1 - 2), "the second day costs 2 (after the even day's fading of 1)");
    day(&mut w, 19); let l = has_reason(&w, OP_TRIBUTE_LATE).unwrap(); assert!(l <= -5, "the loss grows: {l}");
    assert_eq!(w.crown_flat()[4], 2, "overdue"); assert_eq!(w.crown_flat()[5], 3);
    // paid late: no credit, and the loss fades
    w.choice = Some((CH_TRIBUTE, w.tick + DAY)); assert_eq!(w.choose(0), 0); carts_arrive(&mut w);
    assert_eq!(w.crown.owed, [0; 3]); assert_eq!(has_reason(&w, OP_TRIBUTE_LATE).map(|v| v < 0), Some(true)); assert_eq!(has_reason(&w, OP_TRIBUTE_PAID), None);
    for d in 20..60 { day(&mut w, d); if w.choice.is_some() { w.choose(0); carts_arrive(&mut w); } }
    assert!(has_reason(&w, OP_TRIBUTE_LATE).is_none(), "forgiven in time");
}

#[test]
fn a_summons_sends_soldiers_away_for_forty_days_and_they_come_back() {
    let mut w = world(); w.realm.title = 1; w.army[0] = 8; w.army[1] = 6;
    w.crown.demand = CH_SUMMONS; w.crown.demand_arg = SUMMONS[1] as i32; w.crown_put_demand();
    assert_eq!(w.choice_flat()[..2], [CH_SUMMONS as i32, 3]);
    assert_eq!(w.choice_cost(1), vec![GD as i32, 2 * 10 * 40], "scutage: 2 coins a soldier-day");
    let (_, _, pay0) = w.wages();
    assert_eq!(w.choose(0), 0);
    assert_eq!(w.army[0] + w.army[1], 4); assert_eq!(w.away.iter().sum::<u32>(), 10);
    assert_eq!(w.away_to.iter().find(|c| c.0 == CROWN).map(|c| c.1.iter().sum::<u32>()), Some(10));
    assert!(w.wages().2 > pay0, "they are paid field wages while away");
    assert_eq!(has_reason(&w, OP_SUMMONS_ANSWERED), Some(10)); assert_eq!(w.honour(), HONOUR_START + 3);
    // an untargeted army coming home does not bring the Crown's soldiers with it
    w.return_army(&[0; 6], &[]); assert_eq!(w.away.iter().sum::<u32>(), 10);
    let gold = w.stock[GD as usize];
    day(&mut w, 39); assert_eq!(w.away.iter().sum::<u32>(), 10, "still on campaign");
    day(&mut w, 40); assert_eq!(w.away.iter().sum::<u32>(), 0);
    assert_eq!(w.army[0] + w.army[1], 14, "back"); assert_eq!(w.vets.iter().sum::<u32>(), 4 + 1, "a little experience");
    assert!(w.stock[GD as usize] >= (gold + 10 * PLUNDER).min(w.storage_cap()) - 1, "and a share of the plunder");
    assert!(w.away_to.is_empty() && w.crown.service.is_empty());
    // too few at home to serve
    let mut few = world(); few.realm.title = 1; few.crown.demand = CH_SUMMONS; few.crown.demand_arg = 10; few.crown_put_demand(); assert_eq!(few.choose(0), -6);
}

#[test]
fn scutage_is_paid_at_once_and_a_refusal_breaks_an_oath() {
    let mut w = world(); w.stock[GD as usize] = 2000;
    w.crown.demand = CH_SUMMONS; w.crown.demand_arg = 20; w.crown_put_demand();
    assert_eq!(w.choose(1), 0); assert_eq!(w.stock[GD as usize], 2000 - 2 * 20 * 40); assert_eq!(has_reason(&w, OP_SUMMONS_ANSWERED), Some(5));
    let mut r = world(); r.crown.demand = CH_SUMMONS; r.crown.demand_arg = 20; r.crown_put_demand();
    assert_eq!(r.choose(2), 0); assert_eq!(has_reason(&r, OP_SUMMONS_REFUSED), Some(-30)); assert_eq!(r.honour(), HONOUR_START - 15);
    assert_eq!(r.crown.warnings, 0, "no warning while the Crown is not hostile");
    // unanswered, the cautious default is to refuse
    let mut s = world(); s.crown.demand = CH_SUMMONS; s.crown.demand_arg = 10; s.crown_put_demand(); s.tick = 3 * DAY; s.household_step(); assert_eq!(has_reason(&s, OP_SUMMONS_REFUSED), Some(-30));
}

#[test]
fn aids_are_a_fixed_sum_by_title() {
    let mut w = world(); w.realm.title = 2; w.crown.demand = CH_AID; w.crown.demand_arg = AID[2]; w.crown_put_demand();
    assert_eq!(w.choice_cost(0), vec![GD as i32, 150]);
    assert_eq!(w.choose(0), 0); assert_eq!(w.stock[GD as usize], 150); assert_eq!(has_reason(&w, OP_AID_PAID), Some(8)); assert_eq!(w.honour(), HONOUR_START + 3);
    let mut p = world(); p.stock[GD as usize] = 10; p.crown.demand = CH_AID; p.crown.demand_arg = 80; p.crown_put_demand(); assert_eq!(p.choose(0), -6, "cannot pay");
    assert_eq!(p.choose(1), 0); assert_eq!(has_reason(&p, OP_AID_REFUSED), Some(-20)); assert_eq!(p.honour(), HONOUR_START - 5);
}

#[test]
fn the_royal_progress_is_a_feast_good_or_poor_or_a_snub() {
    let mut good = world(); keep(&mut good); good.crown.demand = CH_PROGRESS; good.crown_put_demand();
    let cost = good.choice_cost(0); assert_eq!(cost, vec![GR as i32, 120, ME as i32, 20, GD as i32, 40]);
    let renown = good.renown();
    assert_eq!(good.choose(0), 0); assert_eq!(has_reason(&good, OP_FEAST), Some(20)); assert_eq!(good.renown(), renown + FEAST_RENOWN);
    assert_eq!(good.stock[GR as usize], 300 - 120);
    let mut plain = world(); plain.crown.demand = CH_PROGRESS; plain.crown_put_demand(); assert_eq!(plain.choose(0), 0); assert_eq!(has_reason(&plain, OP_FEAST), Some(-10), "no plaza or keep: a poor feast");
    let mut poor = world(); keep(&mut poor); poor.stock[ME as usize] = 5; poor.crown.demand = CH_PROGRESS; poor.crown_put_demand();
    assert_eq!(poor.choose(0), 0, "the court is lodged with what there is"); assert_eq!(poor.stock[ME as usize], 0); assert_eq!(has_reason(&poor, OP_FEAST), Some(-10));
    let mut snub = world(); snub.crown.demand = CH_PROGRESS; snub.crown_put_demand(); assert_eq!(snub.choose(1), 0);
    assert_eq!(has_reason(&snub, OP_TURNED_AWAY), Some(-40)); assert_eq!(snub.honour(), HONOUR_START - 10);
}

#[test]
fn a_refusal_below_minus_fifty_is_warned() {
    let mut w = world(); w.rel_add(CROWN, -100);
    w.crown.demand = CH_AID; w.crown.demand_arg = 30; w.crown_put_demand(); w.choose(1);
    assert_eq!(w.crown.warnings, 1); assert!(w.events.chunks(4).any(|e| e[0] == EV_CROWN && e[1] == CR_WARNING));
}

#[test]
fn demands_are_rolled_from_the_site_and_the_day_never_the_village_dice() {
    let run = |rng: u64| {
        let mut w = world(); w.realm.title = 1; w.population = 30; w.army[0] = 1000; w.stock = [100_000; N_RES]; w.rng = Rng(rng);
        let mut seen = vec![];
        for d in 1..=200 { day(&mut w, d); if let Some((k, _)) = w.choice { seen.push((d, k)); let last = (w.choice_options() - 1) as u8; w.choose(if k == CH_TRIBUTE { 1 } else { last }); } }
        seen
    };
    let a = run(1); assert_eq!(a, run(987_654_321), "the village's dice play no part");
    for k in [CH_TRIBUTE, CH_SUMMONS, CH_AID, CH_PROGRESS] { assert!(a.iter().any(|s| s.1 == k), "{k} came in 200 days: {a:?}"); }
    let other = { let mut w = World::new(1337, 300, -200); w.realm.title = 1; w.population = 30; let mut s = vec![]; for d in 1..=200 { day(&mut w, d); if let Some((k, _)) = w.choice { s.push((d, k)); let last = (w.choice_options() - 1) as u8; w.choose(last); } } s };
    assert_ne!(a, other, "another site has its own days");
}

#[test]
fn a_village_event_comes_before_the_crowns_demand_which_waits() {
    let mut w = world(); day(&mut w, 10); assert_eq!(w.choice_flat()[0], CH_TRIBUTE as i32);
    w.offer(CH_PLAGUE); assert_eq!(w.choice_flat()[0], CH_PLAGUE as i32);
    assert_eq!(w.crown.demand, CH_TRIBUTE); assert_eq!(w.crown_flat()[6], CH_TRIBUTE as i32, "still waiting");
    w.offer(CH_TRIBUTE); assert_eq!(w.choice_flat()[0], CH_PLAGUE as i32, "one at a time");
    w.choose(1); day(&mut w, 11); assert_eq!(w.choice_flat()[0], CH_TRIBUTE as i32, "put again");
}

#[test]
fn the_crown_buys_what_it_lacks_and_pays_by_return_cart() {
    let mut w = world(); w.tick = 3 * DAY;
    let (good, i) = good_it(&w, 1);
    let m = w.crown_market_flat(); let pays = m[i * 8 + 4];
    assert_eq!(w.crown_trade(good, 20, GD, 0, 0), 0);
    assert_eq!(w.crown_orders_flat()[..4], [good as i32, 20, GD as i32, 0]);
    // decided the day it arrives: make that day's market the same one by deciding now
    let eta = w.caravans[0].eta; w.caravans[0].eta = w.tick; w.caravan_step(); let _ = eta;
    assert_eq!(w.crown.returns.len(), 1); assert_eq!(w.crown.returns[0].reason, 0); assert_eq!(w.crown.returns[0].res, GD); assert_eq!(w.crown.returns[0].amount, 20 * pays / 100);
    let gold = w.stock[GD as usize]; w.tick = w.crown.returns[0].eta; w.caravan_step();
    assert_eq!(w.stock[GD as usize], gold + 20 * pays / 100); assert!(w.crown.returns.is_empty());
    assert!(w.crown.orders.is_empty());
    // and sells what it has to spare: a cart of coin comes back with the goods and the change
    let (sold, j) = good_it(&w, 2); let ask = w.crown_market_flat()[j * 8 + 6];
    let m = w.crown_market_flat(); let spare = m[j * 8 + 2] - m[j * 8 + 1];
    assert_eq!(decide(&mut w, GD, 100, sold, 0), 0);
    let back: Vec<(u8, i32)> = w.crown.returns.iter().map(|c| (c.res, c.amount)).collect();
    let units = (100 * 100 / ask).min(TARGET[j] / 4).min(spare);
    assert_eq!(back[0], (sold, units)); let change = 100 - (units * ask + 99) / 100; assert_eq!(back.get(1).copied(), (change > 0).then_some((GD, change)), "and the change, if any");
}

#[test]
fn the_crown_refuses_by_its_rules() {
    let at = |d: u64| { let mut w = world(); w.tick = d * DAY; w };
    let w0 = at(3); let (buys, i) = good_it(&w0, 1); let (sells, _) = good_it(&w0, 2);
    let quota = w0.crown_market_flat()[i * 8 + 7]; let most = w0.crown_market_flat()[i * 8 + 5];
    assert_eq!(decide(&mut at(3), buys, 10, GD, 0), 0, "a good it lacks, within the quota, at its price");
    // embargo below -50
    let mut e = at(3); e.rel_add(CROWN, -80); assert_eq!(decide(&mut e, buys, 10, GD, 0), RF_EMBARGO);
    // at war
    let mut x = at(3); x.declare_war(CROWN); x.rel_add(CROWN, 100); x.opinion_add(CROWN, OP_GIFT, 30); assert!(x.relation(CROWN) > EMBARGO); assert_eq!(decide(&mut x, buys, 10, GD, 0), RF_WAR);
    // a good it has enough of
    assert_eq!(decide(&mut at(3), sells, 10, GD, 0), RF_NOT_WANTED);
    assert_eq!(decide(&mut at(3), CL, 10, GD, 0), RF_NOT_WANTED, "clay is no royal good");
    // beyond the quota
    assert_eq!(decide(&mut at(3), buys, quota + 1, GD, 0), RF_QUOTA);
    let mut q = at(3); assert_eq!(decide(&mut q, buys, quota, GD, 0), 0); assert_eq!(q.crown_market_flat()[i * 8 + 7], 0);
    assert!(matches!(decide(&mut q, buys, 1, GD, 0), RF_QUOTA | RF_NOT_WANTED), "the day's quota is used up (or its stores are full again)");
    q.tick += DAY; let fresh = q.crown_market_flat()[i * 8 + 7]; assert_eq!(fresh, quota, "a new day, a new quota");
    // the price asked
    assert_eq!(decide(&mut at(3), buys, 10, GD, most), 0, "at most its price x (1 + opinion/200)");
    assert_eq!(decide(&mut at(3), buys, 10, GD, most + 1), RF_PRICE);
    let mut fond = at(3); fond.opinion_add(CROWN, OP_GIFT, 30); assert_eq!(decide(&mut fond, buys, 10, GD, most + 1), 0, "a better price with a better opinion");
    // tribute overdue by more than ten days: only the tribute part is taken
    let mut o = at(3); o.crown.owed = [40, 0, 0]; o.crown.due = DAY; o.tick = 13 * DAY;
    o.crown.orders.push(CrownOrder { start: o.tick, res: GR, amount: 100, want: GD, ask: 0 }); o.crown_cart_arrived(GR, 100, o.tick);
    assert_eq!(o.crown.owed, [0, 0, 0], "the tribute part is taken");
    assert_eq!((o.crown.returns[0].res, o.crown.returns[0].amount, o.crown.returns[0].reason), (GR, 60, RF_OVERDUE));
    // tribute is taken even under embargo
    let mut t = at(3); t.rel_add(CROWN, -100); t.crown.owed = [40, 0, 0]; t.crown.due = 5 * DAY;
    t.crown_cart_arrived(GR, 40, t.tick); assert_eq!(t.crown.owed, [0; 3]); assert!(t.crown.returns.is_empty());
    // coin on a cart that wants coin: not owed, it comes back
    assert_eq!(decide(&mut at(3), GD, 50, GD, 0), RF_NOT_OWED);
}

#[test]
fn a_refused_cart_comes_home_with_its_goods() {
    let mut w = world(); w.tick = 3 * DAY; w.rel_add(CROWN, -80);
    let (buys, _) = good_it(&w, 1); let before = w.stock[buys as usize];
    assert_eq!(w.crown_trade(buys, 30, GD, 0, 0), 0); assert_eq!(w.stock[buys as usize], before - 30);
    carts_arrive(&mut w);
    assert_eq!(w.stock[buys as usize], before, "the goods are back"); assert!(w.events.chunks(4).any(|e| e[0] == EV_CROWN && e[1] == CR_REFUSED && e[2] == RF_EMBARGO as i32 * 32 + buys as i32));
}

#[test]
fn a_gift_to_the_crown_warms_it() {
    let mut w = world(); assert_eq!(w.crown_trade(GIFT_FLAG + IR, 40, GD, 0, 0), 0); carts_arrive(&mut w);
    assert!(has_reason(&w, OP_GIFT).unwrap() > 0); assert!(w.crown.returns.is_empty());
}

#[test]
fn the_licence_is_bought_traded_for_or_granted_and_building_without_one_is_suspect() {
    let mut w = world(); keep(&mut w);
    day(&mut w, 1); day(&mut w, 2); day(&mut w, 3);
    assert_eq!(has_reason(&w, OP_SUSPICION), Some(-6), "-2 a day while the keep stands unlicensed");
    assert_eq!(w.crown_flat()[10], 1);
    let price = w.licence_price(); assert!(price > world().licence_price(), "dearer while the Crown is suspicious: {price}");
    w.stock[GD as usize] = 10; assert_eq!(w.buy_licence(), -6);
    w.stock[GD as usize] = 1000; assert_eq!(w.buy_licence(), 0); assert_eq!(w.stock[GD as usize], 1000 - price); assert!(w.crown_licence());
    assert_eq!(w.buy_licence(), -1, "held already"); assert_eq!(has_reason(&w, OP_LICENCE), Some(5));
    day(&mut w, 4); assert_eq!(has_reason(&w, OP_SUSPICION), Some(-5), "it eases once licensed");
    for d in 5..12 { day(&mut w, d); } assert_eq!(has_reason(&w, OP_SUSPICION), None);
    // cheaper with a better opinion
    let mut fond = world(); fond.opinion_add(CROWN, OP_GIFT, 30); assert!(fond.licence_price() < LICENCE_PRICE);
    // nothing to suspect with timber walls
    let mut timber = world(); day(&mut timber, 1); assert_eq!(has_reason(&timber, OP_SUSPICION), None);
    // embargo: no deal
    let mut hated = world(); hated.rel_add(CROWN, -100); assert_eq!(hated.buy_licence(), -22);
    // traded for with a cart of goods the Crown wants, worth the price
    let mut t = world(); t.tick = 3 * DAY; let (buys, _) = good_it(&t, 1);
    assert_eq!(decide(&mut t, buys, 1, WANT_LICENCE, 0), RF_TOO_LITTLE);
    assert_eq!(decide(&mut t, buys, 500, WANT_LICENCE, 0), 0); assert!(t.crown_licence());
    assert_eq!(t.crown_trade(GD, 100, WANT_LICENCE, 0, 0), -1, "the licence is bought for coin with buy_licence");
}

#[test]
fn nonsense_carts_are_refused_before_they_leave() {
    let mut w = world();
    assert_eq!(w.crown_trade(W, 0, GD, 0, 0), -1); assert_eq!(w.crown_trade(W, 501, GD, 0, 0), -1); assert_eq!(w.crown_trade(200, 10, GD, 0, 0), -1);
    assert_eq!(w.crown_trade(W, 10, IR, 0, 0), -1, "no barter"); assert_eq!(w.crown_trade(W, 10, 99, 0, 0), -1); assert_eq!(w.crown_trade(W, 10, GD, -1, 0), -1);
    assert_eq!(w.crown_trade(W, 10, GD, 0, 9999), -3); assert_eq!(w.crown_trade(W, 400, GD, 0, 0), -2);
    assert_eq!(w.crown_trade(W, 10, GD, 0, 0), 0); assert_eq!(w.crown_trade(W, 10, GD, 0, 0), -7);
}

#[test]
fn the_crown_survives_a_snapshot_and_is_hashed() {
    let mut w = world(); w.realm.title = 1; w.army[0] = 20;
    day(&mut w, 10); w.choose(0);
    w.crown.demand = CH_SUMMONS; w.crown.demand_arg = 10; w.crown_put_demand(); w.choose(0);
    w.tick += 1; let (buys, _) = good_it(&w, 1); w.crown_trade(buys, 10, GD, 50, 0);
    w.crown.returns.push(CrownCart { res: GD, amount: 12, eta: w.tick + 100, reason: 0 });
    let back = world_restore(&w.snapshot()).expect("restores");
    assert_eq!(back.crown, w.crown); assert_eq!(back.state_hash(), w.state_hash()); assert!(back.snapshot() == w.snapshot());
    let mut other = world_restore(&w.snapshot()).unwrap(); other.crown.owed[0] += 1; assert_ne!(other.state_hash(), w.state_hash(), "the tribute owed is in the hash");
    let mut other = world_restore(&w.snapshot()).unwrap(); other.crown.licence = true; assert_ne!(other.state_hash(), w.state_hash(), "the licence is in the hash");
    let mut other = world_restore(&w.snapshot()).unwrap(); other.crown.orders[0].ask += 1; assert_ne!(other.state_hash(), w.state_hash(), "orders are in the hash");
    let spoils: [fn(&mut World); 4] = [|w| w.crown.owed[1] = -1, |w| w.crown.demand = 99, |w| w.crown.returns.push(CrownCart { res: 99, amount: 1, eta: 0, reason: 0 }), |w| w.crown.service[0].1[0] += 1];
    for spoil in spoils { let mut bad = world_restore(&w.snapshot()).unwrap(); spoil(&mut bad); assert!(world_restore(&bad.snapshot()).is_none()); }
}

/// Turn a snapshot of the newest layout into one of layout J: the manor's block (M), the siege's block (L) and the Crown's block (K) are dropped.
fn as_layout_j(bytes: &[u8]) -> Vec<u8> {
    snapshot_at_layout(bytes, b"FLWORLDJ")
}

#[test]
fn a_snapshot_from_before_the_crown_still_loads_with_its_titles_and_walls() {
    let mut w = world(); w.realm.title = 2; keep(&mut w); w.rel_add(7, 20);
    let back = world_restore(&as_layout_j(&w.snapshot())).expect("an older snapshot restores");
    assert_eq!(back.realm.title, 2, "old saves keep the titles they have");
    assert!(back.crown_licence(), "the walls it built under the old rules are licensed");
    assert_eq!(back.crown.owed, [0; 3]); assert_eq!(back.relation(7), 20);
    let mut b = back; day(&mut b, 1); assert_eq!(has_reason(&b, OP_SUSPICION), None);
}

#[test]
fn the_crown_replays_the_same() {
    let run = || {
        let mut w = world(); w.population = 40; w.army[0] = 30; w.realm.title = 1;
        for t in 0..(12 * DAY) {
            w.step(); w.stock[GR as usize] = 300; w.stock[GD as usize] = 300;
            if t == 50 { w.crown_trade(W, 20, GD, 0, 2); w.crown_trade(GIFT_FLAG + ST, 20, GD, 0, 0); }
            if t == 60 { w.buy_licence(); }
            if w.choice.is_some() { w.choose(0); }
        }
        (w.state_hash(), w.crown.clone(), w.relation(CROWN))
    };
    let a = run(); assert_eq!(a, run());
    assert!(a.1.owed.iter().all(|&n| n == 0) || a.1.due > 0, "the season's tribute was demanded");
}

#[test]
fn the_computer_pays_its_tribute_and_answers_the_crown() {
    let mut ai = crate::ai::Ai::new(1337, 0, 0, 5);
    let mut w = world(); day(&mut w, 10); ai.answer_crown(&mut w);
    assert!(w.choice.is_none() && w.caravans.iter().any(|c| c.to == CROWN), "the tribute is sent");
    let mut s = world(); s.army[0] = 30; s.crown.demand = CH_SUMMONS; s.crown.demand_arg = 10; s.crown_put_demand(); ai.answer_crown(&mut s);
    assert_eq!(s.crown.serving().iter().sum::<u32>(), 10, "serves while enough stay at home");
    let mut p = world(); p.stock[GD as usize] = 0; p.crown.demand = CH_SUMMONS; p.crown.demand_arg = 10; p.crown_put_demand(); ai.answer_crown(&mut p);
    assert_eq!(has_reason(&p, OP_SUMMONS_REFUSED), Some(-30), "refuses only when it can neither serve nor pay");
    let mut g = world(); g.crown.demand = CH_PROGRESS; g.crown_put_demand(); ai.answer_crown(&mut g); assert!(has_reason(&g, OP_FEAST).is_some());
    let mut a = world(); a.crown.demand = CH_AID; a.crown.demand_arg = 30; a.crown_put_demand(); ai.answer_crown(&mut a); assert_eq!(has_reason(&a, OP_AID_PAID), Some(8));
}

#[test]
fn the_crown_helps_a_new_village_for_nothing_on_its_first_day() {
    let mut w = World::new(1337, 0, 0);
    assert!(w.crown_help_due().is_empty(), "a village starts with enough: {:?}", w.crown_help_due());
    w.stock[GR as usize] = 1000;
    w.stock[W as usize] = 19; w.stock[ST as usize] = 24;
    assert_eq!(w.crown_help_due(), [W as i32, 80, ST as i32, 40], "the cart also brings what is getting low");
    let coin = w.stock[GD as usize];
    assert_eq!(w.crown_help(), [W as i32, 80, ST as i32, 40]);
    assert_eq!((w.stock[W as usize], w.stock[ST as usize], w.stock[GD as usize]), (99, 64, coin));
    assert!(w.crown_help().is_empty(), "nothing more while there is enough");
    for food in FOODS { w.stock[food.0 as usize] = 0; }
    w.meal_credit = 0;
    assert_eq!(w.crown_help()[..2], [GR as i32, 360]);
    assert!(w.food_reserve_days() > 1.0, "it lasts until the next day: {}", w.food_reserve_days());
    w.stock[W as usize] = 0; w.tick = DAY;
    assert!(w.crown_help_due().is_empty() && w.crown_help().is_empty(), "from the second day on a village stands on its own feet");
}
