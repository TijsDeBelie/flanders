# Fixes from the codebase audit of 29 November 2026

What changed in the rules, the network messages and the saves, so that old and new builds are told apart (`SYNC_PROTOCOL` 4 → 5, see `MULTIPLAYER-BROWSER.md`) and old histories are understood.

| Audit | Change | Effect on old histories |
| --- | --- | --- |
| A1.1 | No absolute tick limit on a command or a hash. A peer's history may not jump more than `maxLogJump` (300,000 ticks) between two entries; live commands keep `maxLiveJump`. | Your own saved history past tick 300,000 now loads whole. |
| A1.2 | The defender fights what `det_send` really took out of the field on its copy of the attacker's village. The legacy `attack` op is refused from peers. | Your own old saves with `attack` still load. |
| A1.3 | `accept` carries `y`, the coins the buyer paid; the seller is credited exactly what its copy of the buyer's village shows was paid (`settle` with `y`), at most twice the base price. The trade-pact bonus only counts for a pact with the seller. | A `settle` without `y` (an older build) credits nothing when replayed: villages that sold caravans have less gold after replaying than before. |
| A1.4 | `away` is kept per target village too (`away_to`, hashed with the army). `sendatk`/`sendaid` count their soldiers as that village's contingent (`det_send_to`); a `return` names the village (`tag`) and settles only its contingent (`return_army_from`, `return_refused_army_from`). | A `return` without `tag` (an older build) settles everything as before, so old histories replay as they did. |
| Top-10 #5 | Your history is kept in IndexedDB (`flanders-saves`, one record per command, `savestore.ts`); a save appends only what is new. An old save in localStorage (or a restored backup) is moved over on load. `navigator.storage.persist()` is asked for. A failed save says so (a toast, at most once a minute). A pagehide puts the commands not stored yet, and those still being signed, in localStorage (`…:pending`); the next visit adds them (signing the unsigned ones). Backups read the villages out of IndexedDB. Without IndexedDB, saves go to localStorage as before. | Old saves are migrated on first load; nothing is lost. |
| A1.5 | `upgrade` is refused during a battle (-104) and while the building burns (-14), and keeps the building's hit-point fraction across tiers instead of healing it to full. | A history that upgraded mid-battle or a burning building replays with that upgrade refused. |
| A1.6 | Roads have flammability 0. A ruin remembers the building's `aux` (a bridge's span and heading), `mode`, `opts` and worker `target` (`ruin_extra`, beside `ruins`, hashed, snapshot layout G) and a rebuild puts them back (a mine still looks for its deposit again). | Ruins from older snapshots remember nothing, as before. |
| A1.7 | `demolish` is refused during a battle (as `garrison_set` already was). | A history that demolished mid-battle replays with that refused. |
| A1.10 | A robbed caravan's escort comes home (the goods are lost). | |
| A1.7 | At the end of a battle, the archers of a tower or keep that fell and are still standing go back to the barracks. | |
| A1.8 | Training needs healthy adults: at most `adults − sick − 1` recruits (-13 otherwise). | A history that trained from children replays with that refused. |
| A1.9 | Tax is worked out exactly (`tax_payment`: each payment is what the running total gained since the last), with no per-payment rounding and no floor of 1. | Older histories pay different tax when replayed (small villages more at normal and high tax, less at low). |
| A1.10 | Unpaid wages: the deserter is the cheapest soldier (spearmen first), not a ram or catapult. Still one deserter a day, whatever is owed (unchanged: see the balance proposal). | |
| A1.10 | Demolition and cancelled-training refunds fill the stores only up to the storage cap. | |
| A1.10 | `rebuild_cost` adds up `upgrade_cost_for` (the Iron Mine's tools included). | |
| A1.10 | The winter decision's "buy firewood" is refused (-8) when the woodpile is already full. | |
| A3 | Options: House Woodshed and Cellar, Gate Banners and Spikes, Keep Turrets and Beacon each count (they counted once for two). Hospital Chapel ward and Graveyard Chapel of rest give +1 happiness, the Hospital Banner +1% defence like every banner; their texts say so. Wall Stairs is described as what it is (for the look). | Villages with those options get the effect when replayed. |
| 12a | Battles: the trees round a raider's step come from a per-cell memo (`terrain::trees_memo`, derived, not saved or hashed) instead of the noise every time; the nearest-foe search uses a grid (`FoeGrid`) that finds exactly the foe the full scan finds (checked against it in every test battle). | None: state hashes are unchanged. |
| 12b | The core keeps the box of ground changed by craters, scorch and ruins (`take_terrain_box`, derived, not hashed; the terrain version moves exactly as before). When the version moved only by those, the client re-levels that box alone, and with no building added or lost it skips the full building sync. | None. |
| 12c | A Software preset, chosen by itself when gpucheck finds a software renderer: trees to 200 m, only half of each tile's trees beyond 120 m, the plain far trees from 70 m and the coarse ground buffers from a third of the usual distance. | None (display only). |
| 12d | Per-tick work: syncField reuses the buildings afterTick already read and reads the bridges once; the builders' job objects are refilled, not rebuilt; the minimap's entry for a village is rebuilt only when its buildings changed, and the explored map is read once a tick. | None. |

## Leftovers (branch `audit-leftovers`)

None of these change the rules, the state hash or the network messages, so `SYNC_PROTOCOL` stays 5.

| Audit | Change | Effect on old histories |
| --- | --- | --- |
| A1.10 | `world_restore` refuses a snapshot whose fields the rules would use as an impossible index or place: a building kind outside the catalogue or a tier past its kind's last, non-finite positions or hit points, a deposit kind's `aux` past the deposit list, a ruin of no whole kind, a fog map of the wrong size, more wild places visited than the map has, a battle unit of no kind or a boss past the list. A shorter list of wild places visited is filled up with "not yet". | A refused checkpoint falls back to replaying the history, as before. |
| A1.1 (follow-up) | Your own history has no count limit either: `validSavedLog` reads all of it, a backup's saved village and a restart's archive are not refused past 60,000 commands, and the backup's 24 MB total no longer counts saved villages. Peers keep `maxLogEntries` and the cap on a rival's log. | Saves past 60,000 commands load whole. |
| A1.10 | The village clock keeps real time down to 2 frames a second (a frame moves it by up to 0.5 s), runs at most 2 ticks a frame and owes at most 2 (`clock.ts`). | None (peers stay in step through command ticks). |

## Second round (audit of 29 November 2026, fixes)

Rules that change how a history replays are marked; `rules_fingerprint` now mixes in `RULES_REVISION` (1), so builds with and without these rules tell each other apart even though its scripted village never repairs in a battle or builds a mint. `SYNC_PROTOCOL` stays 5 (no message changed).

| Audit | Change | Effect on old histories |
| --- | --- | --- |
| A1 | The interface keeps the selected building, ruin and group by kind and place (`selkeep.ts`), not only by index: a building that burns down, or a ruin the Builders' Yard raises, no longer moves the selection (and Upgrade or Demolish) onto the neighbour. | None (interface only). |
| A2 | **Rule.** Repair and rebuild are refused during a battle (-104), and the Builders' Yard waits for the fight to end. A full repair was instant and cheap, so a gate under a ram could be made whole again at once. | A history that repaired or rebuilt mid-battle replays with that refused. |
| A3 | On load, only saves of an *older* map version are cleared away (`saveIsOlderMap`). An old copy of the page (a cache, an old tab) used to delete every save of a newer map version. | None. |
| A4 | **Rule.** Once the felled-tree list is full (500), the nearest small clearing grows (up to 7) instead of felling stopping for good: forests no longer become endless. A point inside a larger clearing is not felled twice. | Villages with a full list fell differently. |
| A5 | **Rule.** Demolishing a burning building gives nothing back (it still stops the fire), nor does demolishing a bridge an army built. Both paid back more than they cost. | Different refunds when replayed. |
| Gold | **Rule.** Gold ore is worth 2 (was 6) and the mint strikes 6 coins from 2 ore (was 2). A ship paid about 4.8 coins for an ore the mint made one coin of. | Different port sales, caravan prices for ore, and mint output. |
| A7 | A no-op line in the winter decision removed. | None. |
| B1 | A touch device is not classified again while a text field has the focus (an Android keyboard made a tablet a phone mid-typing); it is measured again when the field loses the focus. | None. |
| B2 | A phone on its side with the guide up: the toasts and the tool dock (with the hint) stand in the column right of the guide card instead of over the goals and under the card. | None. |
| B3, B4, B6 | Phone top-bar and speed buttons 44 px; the narrow-window minimap uses `dvh` like the panel; `#stage` reaches the real bottom edge when a home-screen iPhone measures itself short. | None. |
| PWA | A service worker (`public/sw.js`): the page and `version.json` from the network first (updates as before), hashed assets from its cache, so a home-screen app starts offline. 18 more iOS launch images (iPhone 16 Pro/Pro Max, mini, XR/11, XS Max/11 Pro Max, iPad mini 6, iPad 7–9, iPad Pro M4). | None. |
| Options | Chapel "Graveyard", Graveyard "Memorial cross" and "Yew trees", and the Barracks "Stable" say they are for the look. | None. |

Not changed in this round (design decisions, see the audit report): house and happiness costs (Tier 0 houses and cheap happiness dominate), wages and desertion, the rounding that makes some converter upgrades (Sawmill Tier 2) a loss, and the terrain's GPU memory on iPad.

## Third round: every tier counts (balance)

All **rules** (they change how a history replays); `RULES_REVISION` is 2.

**Measured** (seed 7, full staff, one day, the real core before and after):

| | Tier 0 | Tier 1 | Tier 2 | Tier 3 |
| --- | ---: | ---: | ---: | ---: |
| Sawmill planks per worker, before | 40 | 50 | **47** | 50 |
| Sawmill planks per worker, after | 40 | 50 | 53 | 60 |
| Charcoal per worker, before | 48 | 60 | **56** | 60 |
| Charcoal per worker, after | 48 | 60 | 64 | 72 |
| Farm grain a day, before | 393 | 783 | 1143 | 1533 |
| Farm grain a day, after | 393 | 798 | 1203 | 1743 |

Four Tier 0 parks: happiness 62 at 60 villagers and 62 at 120 before; 61 and 53 after, and 61 at 120 again once they are Tier 1. `tools/balance-audit.mjs` (opening and the unattended first year) gives the same table before and after: it builds only Tier 0 buildings, no amenities and no soldiers, so the opening is unchanged.

| Change | Before | After |
| --- | --- | --- |
| A workplace's tier sets how fast it runs its recipe (`TIER_PACE`), not the batch size. The recipe never changes, so nothing is rounded away. | Output x1, 2.25, 3.5, 4.75 (rounded per batch; Sawmill and Charcoal Burner Tier 2 made no more than Tier 1) for 1, 2, 3, 4 times the workers | Speed x1, 2.5, 4, 6: per worker 100%, 125%, 133%, 150% |
| House beds (`HOUSE_BEDS`). | 5, 10, 15, 20 | 5, 12, 20, 30 |
| Amenities serve so many villagers per tier step (`AMENITIES`): the full bonus while they serve everyone, that share of it beyond. | Counted by number (parks, wells, markets, courthouses) or tiers (chapels), whatever the population; park and well tiers did nothing | Park 15 (+16), Well 20 (+6), Garden 10 (+8), Chapel 30 (+20), Market 40 (+8), Courthouse 50 (+8) |
| Plague: a better well or park counts for more, as a chapel did. | By number | By tier |
| Fire stations by tier: firefighters, reach, cut and quench; a staffed station beats back forest fires in its reach. | 4 firefighters and 50 reach at every tier; no effect on forest fires | 4/6/8/10 firefighters, reach 50/58/66/74, and forest fires in reach burn out and shrink faster |
| Foresters: a wider zone by tier, and each cycle the nearest felled clearing in the zone (not under a building) shrinks until the wood stands again. | Zone 10 at every tier; tiers only took more workers | Zone 10/12/14/16, and cycles x1, 2.5, 4, 6 |
| Wages: a coin a day per soldier at home, two in the field; unpaid, one deserter per two coins owed, at most a tenth of the army a day. | One coin per three at home and per two in the field; one deserter a day whatever was owed | As described |

The interface reads these numbers from the core (`tier_pace_of`, `beds_of`, `amenities_flat`, `station_of`, `forester_zone_of`), and the upgrade panel shows each change as now → after (work done per worker, beds, villagers served, firefighters, reach, planting zone).

**Terrain (display only).** Each ground chunk keeps its own vertices and all chunks share three small 16-bit index buffers. Before, one grid of 923k vertices was indexed by 225 chunks with 32-bit indices of their own (about 29 MB on the GPU and as much in JavaScript).

## Fourth round: batteries and ramparts (late game)

**Rules**, `RULES_REVISION` 3. Researched first: crossbows were the favoured garrison weapon (easy to train, steady to aim from cover); from the 15th century gun towers and battery towers (roundels) carried cannon at the corners of walls, and walls were thickened into ramparts with a terreplein, a broad platform behind the parapet for guns, before low bastions replaced them in the 16th.

| Option | Where | Needs | Costs | Does |
| --- | --- | --- | --- | --- |
| Crossbow battery (bit 4) | Watchtower, tier 3 | Barracks that trains knights (tier 2) | 25 iron, 12 tools, 30 planks, 15 gold | A bolt every 2.4 s, 54 reach, 38 damage, through a boss's plate |
| Gun battery (bit 5) | Watchtower, tier 4 | Barracks that builds catapults (tier 3) | 60 iron, 40 gold, 20 tools, 40 bricks, 30 charcoal | A ball every 6.5 s, 10 to 64 reach, 90 damage and 40 to everyone within 3.5; burns 1 charcoal a shot |
| Rampart (bit 4) | Wall, tier 3 (stone) | | 40 stone, 20 bricks, 10 planks | Rams and engines do 40% less to it; carries an emplacement |
| Crossbow / gun emplacement (bits 5, 6) | Wall with rampart, tier 4 | as the batteries | as the batteries | as the batteries |

One weapon per tower or wall piece; pulling down a rampart takes its emplacement with it. A battery fires on its own (no garrison needed), not while the attackers deploy, and its moment comes from the battle clock and its place, so there is no new state to save or hash. Measured (`battery_tests`): of 12 raiders, 40 s after the warning, 10 are left with no battery, 8 with one crossbow battery, 6 with one gun battery.

The client draws the rampart as a wall twice as thick and the weapons on the walk or on a platform off the tower; a group of wall pieces can be made a rampart in one go. The showcase village (`showcasevillage.ts`, Settings → testing) builds a square wall with round bastions, ramparts, batteries and one of every building.

## Fifth round: the Library and its studies

**Rules**, `RULES_REVISION` 4. A new building, the **Library** (kind 51; Scriptorium, Library, Great Library, University), is the central place for research: its panel lists every study of the village (the armoury's eight, moved here from the barracks, and eight of its own). The armoury's studies keep their tiers, now counted in library tiers (Padded armor at a Scriptorium; Braced spears and Fire arrows at a Library; Mail, Tempered blades, Cavalry tack and Ram shoes at a Great Library; Catapult slings at a University), their costs and what they build on. The library's studies use bits 8-15 of the same mask as the armoury's (`military_tech`, already saved in the snapshot), so the save format does not change; a peer accepts a `research` command up to id 15.

| Study | Library tier | Needs | Does |
| --- | --- | --- | --- |
| Crop rotation | Scriptorium | | Fields wear their soil 40% slower (4 a cycle, not 6); a resting field recovers half again as fast |
| Wheelbarrows | Scriptorium | | A workplace with no road to the castle works at 75% instead of 50% |
| Drill manuals | Scriptorium | | Recruits train 25% faster |
| Masonry | Library | | Walls, gates, towers, keeps and the hall take 20% less from every blow |
| Guilds | Library | | Taxes +10% |
| Cooperage | Library | Crop rotation | The stores hold a fifth more of everything |
| Yew longbows | Great Library | Drill manuals | Archers shoot 15% farther |
| Ballistics | University | Masonry | Crossbow and gun batteries hit 25% harder and reach 10% farther |

An army attacking another village carries its armour and its longbows (`EQUIP_MASK`), not what its village knows at home. The Military tab lists the army's studies with where each stands and opens the Library. The computer's villages build a Library once they have a barracks and 30 villagers (day 8 on), and upgrade it on days 14, 24 and 36, so they still study armour. Tests: `library_tests.rs` (4), `tests/research.test.mjs`.
