# The Guild of Thieves, crime and the prison

A ruined castle at the edge of the old land where the thieves live: the fourth power of the world, beside the Crown
(war), the Church (faith) and the Great Harbour (trade). It is there from the start, belongs to no village, and nobody
can take it. It is the smallest of the four.

## The den

- **Where:** worked out per seed from the old land alone (`game-core/src/thieves_den.rs`): dry ground near the north or
  the south edge of the map, far from the royal city in the east, the Holy Isle in the west and the harbour. The ground
  under it is levelled; older saves keep the rest of their land.
- **The great tower:** `flanders-bevy/src/thieves_den.rs`: the stump of a round tower with a gallery that winds up round
  it, huts that hang on its walls, and rope bridges to what is left of the ring wall. One can walk in through the gate
  and climb it. Fine near by and light from afar; its stone comes from `masonry.rs`, like that of the cathedral and the
  harbour.
- **Round it:** crooked huts, a market for what fell off a cart, two lookouts and a fence of spiked logs. Those are
  ordinary buildings of the den's own world, as in the other great places.

## Crime

The rules are in `game-core/src/crime.rs`. They begin on day 8 in a village of 25 people or more.

- **Crime** is a number from 0 to 100. Every day it moves at most 4 towards what the village makes of itself.

  | Raises it | Lowers it |
  |---|---|
  | many people, up to 24 | a prison with guards: 14, and 6 more for each tier |
  | unhappy people, up to 25 | a courthouse with a judge: 6, and 2 more for each tier |
  | hunger 12, lean rations 5, high tax 6 | soldiers at home up to 8, watchtowers up to 6 |
  | idle hands, up to 10 | the guild was paid: 10 |
  | gold in the chest, up to 10 | |

- **Happiness:** one less for every 8 points of crime.
- **Thefts:** the more crime, the more often, at most 45% a day and never two days in a row. A thief takes a share of
  one good.
- **Caught:** 5% to 85%. A staffed prison adds 22%, and 9% more for each tier. The goods then stay where they are.

## The prison

Building 53, in four tiers (`flanders-bevy/src/prison.rs`): lock-up, jail, prison and dungeon. Each tier holds three
prisoners more, twelve in all. Without guards it does nothing against crime, and prisoners break out.

A prisoner eats two grain a day and is held for eight days. The lord decides:

| Verdict | What it does |
|---|---|
| Let go | crime 3 up, and good for the soul |
| Fine | 30 gold, crime 1 up |
| Pillory | crime 3 down, and the people enjoy it |
| Put to work | wood or stone every day, for six days |
| Hang | crime 9 down, but bad for the soul. Without a courthouse the people and the lord's honour suffer more |

Now and then the crowd points at somebody who did nothing. Whoever hangs him finds out too late.

## Dealing with the guild

Realm (G), Thieves:

- **Pay it** and it leaves the village alone for six days.
- **Hire it** against another village: steal (60 gold; the hirer gets 65% of it), set a fire (140) or poison the well
  (110). A hired man can be caught, and then the other village knows who sent him. Nobody is visited before day 10, nor
  twice within three days.
- **Raid the den** with at least 15 soldiers. The chance grows with the army, up to 90%. It brings gold and takes much
  crime away; if it fails, a few soldiers do not come back.
- Its messenger may come for money, and a man in a cloak may have cheap goods.

Hiring the guild counts against the lord on the scale of heaven and hell, stealing the least and poison the most.

## The others

Computer lords suffer from thieves as well, build prisons, judge their prisoners, and one who hates a village may pay
the guild to visit it (`flanders-bevy/src/campaign/thieves.rs`). Between players, whoever is visited works out in his
own world what is taken and whether the thief is caught, and answers with that (`peers.rs`, `Deed::Thief` and
`Deed::Robbed`), so all copies of a village stay the same.
