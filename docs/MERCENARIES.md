# The free companies

In the 14th century bands of soldiers went from war to war and fought for whoever paid them. Here five of them share a fortress
in the hills. The rules are in `game-core/src/mercenaries.rs`, the lie of the fortress in `game-core/src/mercenary_fort.rs`; how
it looks is in `flanders-bevy/src/mercenary_fort.rs` and the files beside it.

## The captains

| Captain | The first men of the company | Asks a day | What the village has from it |
|---|---|---|---|
| Jan the Boar | 16 spearmen, 4 swordsmen | 12 gold | raids bring home half as much loot again |
| Lanfranco of Genoa | 16 archers, 2 spearmen | 14 | soldiers are trained half as fast again |
| Sir Hugh | 6 swordsmen, 6 knights | 28 | 25 renown, and nobody is less happy |
| Griet of Ghent | 6 spearmen, 2 catapults, 1 ram | 18 | catapults and rams are built twice as fast |
| Ferran of Aragon | 14 swordsmen, 4 archers | 16 | armies march a fifth faster |

- **They look for work from day 9 on.** The bell tells it.
- **Companies grow** by one part in a hundred each day, up to a little more than twice their first size.
- **Their men join the village's own army** and go wherever it is sent. They fall in battle like the others. Those who are left
  go with their captain when he leaves; only those who hold a tower, a mine shaft or a territory have settled there, and stay.
- **Two captains** at most serve one village. Each but Sir Hugh costs a point of happiness: people do not like such guests.

## Hiring and outbidding

A captain without a lord comes at once, and the first day is paid at once. For one who serves somebody else you offer more. His
lord then has **half a day** (120 ticks) to go higher; if he does not, the captain changes sides with his whole company. The
same can happen to you: the bell tells who offers what, and Realm, Captains has the buttons. An offer needs gold for three days.

Computer lords hire captains too, each after his own nature, and outbid the player and each other as far as their purse goes. In
a room the players' villages tell each other who serves whom.

**In a room** every game holds its own clock. An offer counts from the moment it arrives. When two villages hire the same free
captain at nearly the same moment (60 ticks), whoever pays more has him, and of two that pay the same the one with the lower tag.

## The wage

It is paid every morning. One morning without gold the captain waits. On the second one his men take what they can carry (18 % of
the three goods that are worth most, 150 of each at most), set a house on fire and leave. A village whose own soldiers at home
are twice as many as the company drives them out in time. A captain who was not paid wants nothing to do with that village for ten
days, and asks half as much again for ten days after that.

## The fortress

It stands on a hill of the old land, in none of the villages' way, and comes from the seed of the land alone, so everybody in a
room sees it in the same place. The hilltop is cut level; ore rocks and trees on it and along the road are cleared.

A castle with five sides: a great tower for each captain, walls that one can walk along all the way round, a gatehouse, a keep of
24 metres, and in front of each tower the yard of his company: tables and men who spar, shooting targets, a quintain, a
foundry, a camp fire. Outside the walls stands Dulle Griet, the great red gun of Ghent. Everything can be walked round, and two
stairs go up to the walls.

A captain who serves nobody is at home, and his banner flies on his tower. When somebody hires him, his yard is empty and his
banner is gone: he stands under it beside the barracks of the village that pays him, with two of his men.

Pictures: `--panel fortress` flies there; `--panel captains` opens the page with two captains hired and an offer from a neighbour.
