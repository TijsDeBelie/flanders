# The computer lords

In a game of one player the other villages belong to **computer lords**. Their villages are real `World`s: the same rules, stores, people, food, land and prices as yours. A lord can only do what a
player can do, by calling the same `World` methods (`place`, `upgrade`, `train`, `garrison_set`, `journey_start`, `caravan_send`, `det_form`, `det_march`, …). When a call is refused (too dear, no
room, no barracks) the lord does something else or waits. What sets some lords above others are the **gifts** of their city, listed below.

## Where the code lives

| File | What it does |
| --- | --- |
| `crates/game-core/src/ai.rs` | `Ai`: the lord. Kept outside `World`, so snapshots, `state_hash` and the rules' revision do not change with it. |
| `crates/game-core/src/ai/focus.rs` | What a lord does with a turn. |
| `crates/game-core/src/cities.rs` | The twenty cities: plan, walls, grade and gifts. |
| `crates/flanders-bevy/src/campaign.rs` | The lords round the player: worlds, treaties, raids, ruins, saving. |
| `crates/flanders-bevy/src/campaign/arrivals.rs` | Lords who come later, who may march, and which village plays its tick in which frame. |
| `crates/flanders-bevy/src/campaign/turns.rs` | A village's tick on another thread. |
| `crates/game-core/src/league.rs`, `arena.rs`, `tuning.rs`, `examples/balance.rs` | The balancing tool, see [BALANCE.md](BALANCE.md). Not in the game. |

## A turn: one focus, one deed

Every `PLAN_EVERY` (10) ticks a lord has a turn, 24 a day. Some things go on by themselves first: hands to their work, archers to the towers, letters, the king's demands. Then:

1. `Ai::needs` says from the village itself how pressing each focus is, from 0 to about 100.
2. A focus that has waited gains 3 points a turn, 45 at most, so nobody forgets the walls for the fields.
3. The most pressing focus gets the turn. `Ai::choices` lists what serves it, the most useful first, and the first that can be done is done. When nothing on the list can, the next focus has the turn.

| Focus | Becomes pressing by | Can choose from |
| --- | --- | --- |
| Resources | little food, few goods, something missing in the village | raise a farm, house, workshop…; improve one; buy; haystacks; a study |
| Defence | a damaged hall or buildings, gaps in the wall, few towers, a raid on its way | mend; lay walls; make them higher; towers and keep; galleries, spikes and engines; a study |
| Soldiers | fewer men than the city should have, no barracks | barracks; call men to arms; improve the barracks; a study |
| Offence | an army that can win, a warlike lord | raid; siege engines; explore the wild places |

The neighbours page shows what a lord is busy with.

## Cities

How well a city is defended is its **grade**: *open* (no walls, a handful of men), *watched* (towers and a guard), *strong* (walls or a palisade) and *stronghold* (thick walls, many men).

| Gift | What it does |
| --- | --- |
| Builders | building sites and improvements go twice as fast |
| Masons | walls sooner in stone, engines on the towers |
| Drill | more soldiers, many of them veterans in good armour |
| Granaries | bread for every winter |
| Merchants | gold from trade |

Open: Crescent (builders), Riverside street, Farmstead (granaries), Twin hamlets, Scattered farms (granaries), Woodland clearing, Market town (merchants), Abbey lands (granaries, merchants).
Watched: Ring town, Grid town (builders), Crossroads (merchants), Spiral (granaries), Village green (builders), Smiths' town (drill).
Strong: Walled square (granaries), Palisade fort (drill, builders), Border keep (drill).
Stronghold: Citadel (masons, granaries), Bastion town (masons, builders), Castle town (masons, drill).

A save counts the plots of a plan, so the lists of plans 0 to 9 must stay as they are. New plans go at the end.

## Who comes when

* A game starts with two lords: one open city and one watched. The names of the world and the player decide which.
* Every five to ten days (random, but the same for the same game) another lord settles, until there are eight. The grades take turns: open, watched, strong, open, stronghold, watched, open.
* Whoever comes late has some days behind them: half of the player's days for an open city up to four fifths for a stronghold, 40 days at most. Such a village grows on a thread of its own and joins when
  it is done. A save made in the meantime does not have it; it grows again after loading.
* A village whose hall is lost and whose people leave falls. The ruin stands for four days, then another lord comes on another site.
* In a room with other players, computer lords come only by invitation (`together/computers.rs`).

## Raids on the player

* A lord first raids after day 10, 16 or 26 (warlike, balanced, peaceful), a strong city never before day 18, sooner after an attack on them. A quarter of the men stay home, and no more go than it takes.
* One lord a day has the chance to march, and after a raid there is quiet for four days.
* The army marches in the lord's own world to the border of the player, and then `start_raid_equipped` begins the fight in the player's world. The survivors go home with the loot (`Ai::returned`), or
  the army turns round when it cannot attack (`Ai::refused`).

## Gifts

`Ai::give`, asked once a day for the player (in a room: for the neighbour a lord deals with at that moment). No more than one gift is on the road, nothing is sent during a fight, and a lord only
sends a third of what is above the needs of their own people, at most 40.

* **Help in need** (less than two days of food, or hardly any wood): every third day, from a lord who does not dislike the village. A balanced lord wants a relation of 10, a warlike one 30.
* **A present from a friend**: every eighth day, from a relation of 30, 40 or 60 by temper, of whatever they have most to spare.

A gift warms relations on both sides like one the player sends. The trade form shows the relation, and what each gift adds to it.

## Saving and determinism

* Everything a lord decides follows from the seed, their number, their own `World` and what they see of the player. The only chance is the lord's own `Rng`.
* The lords are saved beside the player's village (`<save>.rivals`, format `FLRIVAL5`; 3 and 4 are still read). Without that file they are made again and grown to the player's day.
* Each village plays every tick, but not all in the same frame. A tick in which something was built can take a tenth of a second, so each is played on another thread by a copy of the village, which then
  takes the place of the old one (`campaign/turns.rs`). `Campaign::breathe` starts one turn a frame and takes over one a frame. `Campaign::catch_up` finishes them before the next tick and before a save.
* When a building is finished, the paths to all neighbours are worked out again. For a big village that is close to a second of work, so it is done ahead on another thread as well
  (`crates/game-core/src/ahead.rs`). The village uses the answer only when nothing has changed in between; otherwise it works it out itself, with the same result.
