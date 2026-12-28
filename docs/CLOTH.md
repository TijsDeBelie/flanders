# The cloth town: wool, the Cloth Hall and its belfry

The first great building that stands in a village itself. The other four (the royal city, the Holy Isle, the Great Harbour
and the thieves' den) stand elsewhere in the land. This one the player builds, in four stages, and neighbours build it too.
The rules are in `game-core/src/cloth.rs`.

## Wool and cloth

- **Wool** comes from pastures, 2 beside the meat each time.
- **A weaver** makes 1 cloth of 4 wool.
- **The hall** sells 2 cloth for 12 gold, or 16 with the freedom from toll. It can also keep the cloth: ports over sea pay
  about twice as much (`voyages.rs`).

## The belfry

One hall in each village. Its tiers are the stages of the tower:

| Stage | Gives | Freedoms in the chest |
|---|---|---|
| Cloth Hall | sells cloth, the guilds are founded the next day | 1 |
| Tower | raiders are seen 30 seconds sooner | 2 |
| Bell | the guilds come with goedendags when raiders are there, more hands at a fire, all work 5% faster | 3 |
| Golden dragon | 6 happiness and much renown | 5 |

**The dragon can be stolen.** Whoever plunders a village with a dragon takes it home. It goes on their own belfry if that has
the bell and no dragon yet; otherwise its copper is sold for 150 gold. The loser is back at the third stage, and can win it
back or have a new one made.

## Freedoms

Letters that the lord grants, kept in the chest of the belfry. Each gives something and costs something.

| Freedom | Gives | Costs |
|---|---|---|
| Judges of their own | 12 less crime | 10% less tax |
| No tolls | the hall sells for a third more | a quarter more tribute to the Crown |
| The wool staple | wool from abroad every day | foreign ports pay 10% less |
| The right to bear arms | half as many guildsmen again | strikers want twice as much, and soldiers cannot end a strike |
| Town air makes free | 4 happiness, and twice as many newcomers | farms make 10% less |

Granting one pleases every guild (6). Tearing one up costs 25 with each of them, and happiness for days.

## Guilds

Weavers, butchers, smiths and masons. Each has a goodwill from 0 to 100, which moves a little every day towards what the
village makes of itself: freedoms and low taxes raise it, high taxes, long hours, lean rations and unhappy people lower it.

- **Below 20** a guild goes on strike: its workplaces stand still. The lord pays, sends 10 soldiers, or waits.
- **From 40** it sends men when the bell calls.
- **From 70** its trade works 10% faster.
- **They ask for things** now and then: goods, a freedom or a day of rest, with 4 days to answer.

## A free city

With the dragon on the tower, four freedoms, every guild at 50 and 80 people the village can become free. Two ways:

- **The king's letter:** 500 gold and 120 cloth, if the Crown likes the village (25).
- **Ringing the bell:** the Crown sends twice the army it sends to whoever does not pay. Beat it and the town is free; lose,
  and one freedom is torn up.

A free city owes the Crown nothing more. It has a page of its own at the end of the game, and the game goes on behind it.

## In the game

- **Models:** made in code (`flanders-bevy/src/cloth_hall.rs`, put among the baked ones by `code_models.rs`), so the asset
  pack does not have them, and `tools/assets/bevy-reference.ts` leaves them out.
- **Page:** Realm, Town (`town_page.rs`); orders and news in `session/town.rs`; the race with the neighbours in
  `campaign/belfries.rs`.
- **Computer lords** (`ai.rs`): the larger villages become cloth towns. They grant freedoms after their temper, answer their
  guilds, and a peaceful one saves for the king's letter.
- **Other players:** every order is a `town` command, so all games agree; the stolen dragon travels with the loot of a battle.
- **Snapshots:** layout U holds the town and the two new goods. A village without any of it is still written as before.
