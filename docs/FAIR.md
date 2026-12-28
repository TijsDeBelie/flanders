# The Great Fair

In the 12th and 13th centuries merchants went round the five fairs of Flanders: Torhout, Bruges, Ypres, Lille and Messines.
Here they do so again, one fair each season. The rules are in `game-core/src/fair.rs`; how it looks is in
`flanders-bevy/src/great_fair.rs` (the field and its people) and `fair_art.rs` (the stalls and the wares).

## When and where

- **Two days in every season**, from its sixth day on. There is none in the first season, when a village has no time for it.
- **Five fields**, one for each town: level, dry and open ground that is out of everybody's way. The fields and the calendar
  come from the seed of the land alone, so everybody in a room knows them without a message.
- **On the map** from the day before. The bell tells that it opens tomorrow, that it is open and that it is over.
- **The toll**, 45 gold for each day, goes to whoever holds the territory that the fair stands in.

## The peace of the fair

While it lasts nobody sends out an army: no lord or player, no raiders and not the Crown. Computer lords keep to it too. An
army that was already on its way when the fair opened goes on, and whoever is attacked by it can defend themselves.

## The auction

Four lots, each on the block for half a day (120 ticks). Merchants bid as far as their purse goes, and so do computer lords and
the other players in the room. What you bid is put aside, and comes back when somebody goes higher.

| Lot | What it is |
|---|---|
| Two war horses | two more knights in your army |
| A catapult | joins your army |
| A master mason | building goes faster for 8 days |
| Spices | your people are happier for 8 days |
| Tools | 25 tools and 25 iron |
| A map of the merchants | shows the land for 500 m round the fair |
| A relic, a tapestry, a lion | treasures: 1, 2 and 3 happiness for as long as you have them, and renown |

**In a room** every game holds its own clock, so the hammer cannot fall at the same moment everywhere. A bid from another
player counts from the moment it arrives; the last one within 24 ticks wins. A message that says a lot is sold is refused
when its turn has not come, or when it is lower than a bid that is already known.

## The stalls

Each town wants two goods and sells two, for better prices than anywhere else. Each village can trade so much of each at every
fair.

## The contests

Each once for every fair.

- **The popinjay.** Five wooden birds on a mast 14 metres high, five bolts. Shoot yourself (on foot, with a crossbow; the hands
  are never quite still) or send an archer. Whoever brings down more than the best of the others is king and wins 60 gold.
- **Wrestling** (10 gold to enter, 40 to win) and **the joust** (20 to enter, 90 to win): choose one of three moves, each of
  which beats one of the others. Two bouts win the contest.

## What one sees

A street of twelve stalls under pennants, with the pole of the town in the middle, in its colours; the platform with the lot
that is under the hammer; the mast, the ring, the lists with two riders; tents, wagons and fires. By day some hundred people
are there, at night a third of them. What does not fit because a house or a rock stands there is left out. Everything can be
walked round, and the platform has steps.

Pictures: `--fair TICKS` lets the next fair open and so many ticks go by, `--shoot` shoots at the popinjay by itself.
