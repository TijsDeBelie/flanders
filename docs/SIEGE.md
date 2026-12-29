# Siege gear, sallies and watching a fight again

Rules: `crates/game-core/src/works.rs` (the works of a village), on top of `siege.rs` (towers, digs, ladders) and
`battle.rs`. Game: `session/works.rs` (orders and tidings), the card "Siege gear" on the Army page (`army_menu.rs`), the
sally buttons of the battle notice (`raid_alert.rs`), `session/fights.rs` and `replay_viewer.rs` (watching again).

## Siege gear

| Piece | Cost | Work | Needs |
| --- | --- | --- | --- |
| Siege tower | 40 planks, 6 iron ingots, 5 tools | a day | barracks of tier 3 |
| Miner's set | 25 wood, 8 tools | half a day | barracks of tier 3 |

- One piece at a time is built; a village keeps at most three of each.
- An army that attacks a village with stone walls takes along what its soldiers on foot can move: six for each piece.
  It is used up there. The switch "Armies take it along" keeps it at home.
- It goes along to computer villages, to other players and to the royal city, and comes on top of the towers a big
  army knocks together in the field (`siege_train`). A tower built at home has half as many hit points again.
- With a miner's set the soldiers dig at once, not only when there is no ladder, and half as fast again. Water keeps
  both away, as before.
- Computer lords build a tower and then a miner's set from day 14, when they can miss the material.

In a message between two worlds the gear travels in four bits of the number that already carries the army's studies
(`army_kit`, `gear_in`), so the protocol did not change.

## Sallies

While attackers are at the walls the player can send out the soldiers on foot, the riders, or both: at the nearest
enemy, at a dig, at a siege tower or at the engines. They leave their posts, go for that alone, and walk back when it is
done or when they are called. "As an army" is what a sally was before: a field army that is steered by hand.
A dig is told once, with a warning on the battle notice. Computer lords sally by themselves at a dig, a tower or an
engine, unless they are of the timid sort.

All of it is part of the state: hashed, in snapshot layout X, and as orders `gear` and `sally` in the journal.

## Watching a fight again

- While the player's soldiers attack a neighbour, that village is written down tick by tick; so is the player's own when
  it is attacked. The last four are kept, in the folder `replays` beside the saved village.
- The Army page lists them. "Watch" opens a window of its own in which the fight is seen from the village that was
  attacked, with the arrows in the air: the viewer plays every tick again, since the rules always give the same result.
- The speed button of the viewer goes 1×, 2×, 4×.
