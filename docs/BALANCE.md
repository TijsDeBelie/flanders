# The balancing tool

The tool lets soldiers, defences and whole computer lords fight each other, changes what is out of balance a little at a time until it no longer is, and prints what it would change. It changes nothing
in the game itself: a person reads the list and decides.

```powershell
cargo run --profile fast -p game-core --features tuning --example balance -- soldiers defences lords league
```

Name only the parts you want. `THREADS`, `SEEDS` (such as `11,1337`) and `ROUNDS` can be set in the environment.

| Part | What it does | Time on 14 threads |
| --- | --- | --- |
| `soldiers` | Each kind fights the same coins' worth of every other kind and of a mixed army, attacking and defending. The price goes up or down until each does as well for its money as it should. | under a minute |
| `defences` | Takes the towers, the walls or the keep out of grown cities, gives them soldiers for the same money, and looks which of the two holds better. | about 5 minutes |
| `lords` | Grows every city to day 22 and 40, attacks it with 60, 120 and 200 men from four sides, and changes how many soldiers its lord keeps until it falls about as often as its grade should. | 2 to 4 minutes a round |
| `league` | Eight lords in one land march on each other for 60 days, in several lands. With suggested prices from the other parts it plays the same lands again with those. | about 5 minutes |

## How it is measured

* The same seeds are used before and after a change, so a difference comes from the change and not from chance.
* A soldier costs his goods at the market's price plus `MAN` (10 coins) for the hands that no longer work the fields. A kind that does as well as its price has a worth of about 0.54; the better kinds may
  be a little above, for they need a better barracks.
* A wall stands for years and men must be paid again after every fight, so only a third of a defence's price counts against it.
* A building that fewer than ten of the grown cities have gets no suggestion: that is too few to say.
* `PRICES` tries other prices for one run (`PRICES="unit:3=6:4,8:4"`: a knight for 4 iron and 4 gold). Only builds with the feature `tuning` read it; the game has its prices as constants.

How often a city should fall, in percent of attacks by 60, 120 and 200 men:

| Grade | Day 22 | Day 40 |
| --- | --- | --- |
| Open | 90, 98, 100 | 75, 95, 100 |
| Watched | 50, 85, 97 | 30, 70, 92 |
| Strong | 12, 45, 80 | 4, 25, 60 |
| Stronghold | 4, 22, 55 | 0, 8, 35 |

The royal city stands far above all of these: it has 2280 men behind seven stages of walls.

## What to do with the answer

* The soldiers of each city are `MEN_PCT` in `crates/game-core/src/cities.rs`. They only touch the computer lords, so a new row can go in at once.
* Prices are in `catalog.rs` and `military.rs`. They are the player's prices too, and part of the rules: a change needs a new `RULES_REVISION`, and players in one room must have the same version.

## Results of December 2026

Before the cities had grades, 60 men sacked any computer village in 55 to 100% of attacks. Now (after `lords`, two seeds, four sides):

| Grade | Day 22: 60 men | 120 | 200 | Day 40: 60 men | 120 | 200 |
| --- | --- | --- | --- | --- | --- | --- |
| Open | 95% | 100% | 100% | 70% | 94% | 100% |
| Watched | 54% | 83% | 96% | 50% | 75% | 88% |
| Strong | 12% | 54% | 83% | 0% | 4% | 29% |
| Stronghold | 0% | 21% | 50% | 0% | 4% | 12% |

Strong cities and strongholds are harder on day 40 than the table above asks. Four of them already keep only 35 to 37% of the soldiers the rule gives, the least the tool tries; from there it is their walls.

Eight lords against each other for 60 days, in eight lands with today's prices: an open village is sacked 3.4 times and 91% are still there at the end, a watched town 1.2 times (93%), and no strong city or
stronghold falls. Of the soldiers 55% are spearmen, 16% archers, 13% swordsmen, 6% knights and 7% rams.

### Prices it suggested, and which of them are in the game

Rules revision 22 took over the soldiers and the keep.

| | Before | Worth for its price | Now | Worth now |
| --- | --- | --- | --- | --- |
| Spearman | 4 wood, 1 tools | 0.37 (should be 0.54) | 1 wood, 1 tools | 0.48 |
| Archer | 3 planks, 2 wood | 0.49 (0.54) | 2 planks, 2 wood | 0.56 |
| Swordsman | 2 iron, 1 tools, 1 charcoal | 0.75 (0.62) | 3 iron, 1 tools, 1 charcoal | 0.62 |
| Knight | 5 iron, 3 gold, 12 grain | 0.76 (0.64) | 5 iron, 3 gold, 13 grain | 0.73 |
| Keep | 100 stone, 40 planks, 10 bricks | 0.25 times its price | 63 stone, 25 planks, 6 bricks | not measured again |

The walls, gates and towers kept their prices. Dearer ones would hit a new village most, just when it needs them, and the tool only looks at fights.

| | Now | Worth for its price | Suggested |
| --- | --- | --- | --- |
| Watchtower | 25 stone, 10 planks | 2.4 times its price | 38 stone, 15 planks |
| Wall | 5 stone | 3.4 times | 8 stone |
| Gate | 12 planks, 6 stone | as the wall | 18 planks, 9 stone |

With the prices of revision 22 every grade of city falls within 5 points of how often it should, taken over both days and all three sizes of army (`lords`), so `MEN_PCT` stayed as it is; strong cities and strongholds are still too hard on day 40. The same eight lands go much the same way
(`league`): an open village is sacked 2.9 times in 60 days instead of 3.4, a watched town 0.9 times instead of 1.2, and every lord is still there at the end.

The tool raises the price of a building by half at most, and lowers it by 40% at most, in one go: change it, then measure again. The keep is measured only by whether it keeps the village from being sacked, not by what else it does.
