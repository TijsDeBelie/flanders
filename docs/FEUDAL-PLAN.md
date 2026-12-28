# A feudal realm: diplomacy, relationships and the manor (plan)

[The implementation audit](archive/FEUDAL-AUDIT.md) records current coverage, remaining design work, and verification for PR #166.

Status: **plan; phase 1 (opinion and honour, defiance), phase 2a (the Crown without the map), phase 2b (the Royal March), phase 2c (the siege of the Crown) and phase 3 (the manor) built** (December 2026, see "Phase 1 as built" under 3.2, "Phase 2a as built", "Phase 2b as built" and "Phase 2c as built" under 3.4, and "Phase 3 as built" under 3.8). Revised the same day: the Crown is now a giant kingdom on its own land far to the east (3.4). It replaces the flat "relation number plus three treaties" with the web of personal bonds that held medieval society together, and adds
the people inside the village to it (lords and villeins, custom and the manor court). The last part looks at *Bergfried* (Quid Pro Games, announced June 2026) and lists what in its
castle building and terrain is worth taking over.

Read part 1 for the history, part 2 for what the game has today, part 3 for the design, part 4 for the order of work, part 5 for Bergfried.

---

## 1. How medieval society actually worked (the research, short)

The design below leans on these facts. Most of them are from the English and French/German ("Lehnswesen") sources of the 11th to 14th century; the game picks the parts that make good play.

### 1.1 The bond is personal, not national

* A fief (land, office or income) is held **from a lord, in return for service**. The holder becomes the lord's man by **homage** (kneeling, hands placed between the lord's hands) and swears
  **fealty** (an oath of faith on relics). The bond binds two people and runs both ways: the lord owes protection, maintenance and justice; the vassal owes service and loyalty.
* A man could hold land from several lords. To decide whom he follows when two of them fight, **liege homage** arose: one lord is the liege, served before all others; the rest got
  "simple" homage. This is a real source of conflict, and of play.
* **Ranks** follow what you hold and from whom: the king; tenants-in-chief who hold from the king directly (earls/counts, dukes, great barons, bishops and abbots); their sub-tenants
  (**mesne lords**, barons and knights); and at the bottom the knight holding one **knight's fee**. Sub-infeudation (a vassal granting part of his fief to his own vassals) made chains:
  "the vassal of my vassal is not my vassal". In the Empire the ladder was formal (Heerschild order).

### 1.2 What a vassal owes (feudal incidents)

* **Military service**: a set number of knights (the *servitium debitum*) for about **40 days a year**, at the vassal's cost; beyond that the lord pays. Offensive service was the
  part limited to about forty days; defence and **castle-guard** (garrison duty in the lord's castle) could be longer and were often fixed in the grant.
* **Scutage** ("shield money"): by the 12th–13th century a vassal could pay coin instead of serving, and kings used it to hire paid troops, because 40 days rarely saw a campaign through.
* **Aids** on three occasions: to **ransom** the lord from captivity, to **knight his eldest son**, to **marry his eldest daughter**. Magna Carta (1215) limited aids to these three
  unless the realm consented.
* **Relief**: an heir paid to enter his father's fief. **Wardship**: if the heir was a minor, the lord held the land (and its income) and could **arrange the ward's marriage**.
  An heiress could be married off to the highest bidder unless her family bought the right back. The lord's consent was needed for a vassal's daughter's marriage.
* **Counsel** (attending the lord's court) and **hospitality** (lodging the lord and his following when they travel: the royal progress lived on it).
* **Licence to crenellate**: in England a lord needed the king's licence to fortify (a symbol of status more than a strict rule).

### 1.3 How the bond breaks

* **Felony**: a vassal who broke faith (rebellion, betraying the lord, serious wrong) **forfeited** the fief to the lord. A fief with no heir **escheated** back to the lord.
* **Defiance** (*diffidatio*): a vassal wronged by his lord (the lord denied justice or protection) could formally renounce his fealty **before** making war. War without defiance
  was treachery. The formal step mattered: it decided whether the rest of society thought you honourable.
* Disputes between vassals of one lord went to the **lord's court**; the lord was expected to judge, not to let them fight it out (in practice private war and feud were common).

### 1.4 The manor: the people under the lords

* A manor was the lord's land in a village. It was split into the **demesne** (worked for the lord) and **tenant holdings** (strips the peasants farmed for themselves).
* **Villeins** (serfs) were unfree: bound to the land, they owed **labour services** (*week-work*, often 2–3 days a week on the demesne, and extra **boon-work** at ploughing and
  harvest), plus payments: **merchet** (to marry), **heriot** (best beast at death), **tallage**, use of the lord's mill and oven for a fee (**banalités**). **Free tenants** paid rent in
  money or kind and could leave.
* The **manor court** (hallmote) judged villagers' disputes, fines and the transfer of holdings, under the **custom of the manor**. Custom limited the lord: the dues a family "always
  paid" were hard to raise, and a lord who broke custom faced flight, sabotage of the demesne and revolt.
* Serfs could be **manumitted** (freed for a payment) or escape to a chartered town ("town air makes free" after a year and a day).
* After the **Black Death** (1348–50) labour was scarce. Lords tried to hold wages down (Statute of Labourers, 1351) and to enforce old services; peasants ran away to better offers,
  and grievances (with the poll tax) led to the **Peasants' Revolt of 1381**. Over the next century labour services were commuted to money rents and villeinage faded.

### 1.5 The Church and the peace

* The **tithe** (a tenth of produce) to the Church; bishops and abbots were lords themselves.
* The **Peace and Truce of God** (11th century): the Church forbade fighting on certain days (Sundays, feasts, Lent) and against clergy, peasants and merchants, on pain of
  excommunication. It was often broken, but gave weight to "no war on holy days".

### Sources

Feudal duties and incidents: [Feudal duties (Wikipedia)](https://en.wikipedia.com/wiki/Feudal_duties), [English feudalism (Wikipedia)](https://en.wikipedia.com/wiki/English_feudalism),
[Feudalism (Wikipedia)](https://WWW.wikipedia.org/wiki/Feudal), [Blackstone's Commentaries, Of the Feudal System (Avalon Project)](https://avalon.law.yale.edu/subject_menus/blackstone.asp),
[Feudal obligations and land tenure in the 13th century (HistoryRise)](https://historyrise.com/article/feudal-obligations-and-land-tenure-systems-in-the-13th-century/),
[Feudalism 101 (HistoryRise)](https://historyrise.com/article/feudalism-101-medieval-government-structure-social-hierarchy/), [Fiefs (Fiveable)](https://fiveable.me/europe-1000-1500/key-terms/fiefs),
[Liege (Britannica)](https://www.britannica.com/topic/liege), [A History of the Crusades (UW–Madison digital collections)](https://search.library.wisc.edu/digital/AVOOV2XGSB6CIH8A/text/ACXUAJLPCPYBMG8X).
The manor and serfdom: [Serf (World History Encyclopedia)](https://www.worldhistory.org/Serf/), [The manor system (Lumen Learning)](https://courses.lumenlearning.com/suny-hccc-worldcivilization/chapter/the-manor-system/),
[Serfdom in England (Cambridge Group for the History of Population)](https://www.campop.geog.cam.ac.uk/).

---

## 2. What the game has today (audit)

| Area | Where | What it does | What is missing for a feudal game |
|---|---|---|---|
| Relations | `World::relations` (lib.rs), `rel_add`, `relation` | one number -100..100 per other village; drifts to 0 (positive every 3 days, negative every 2) | no reasons, no memory of who did what, no reputation that others see |
| Treaties | `Treaty {tag, kind, until}`: trade pact, non-aggression, alliance (max 120 days) | prices, no battles, guests (docs/ALLIES.md) | all are between equals; nothing hierarchical; no obligations or breach |
| Envoy | `envoy`: 20 coins, +8, once per 3 days | buys opinion | the only lever is money |
| Marriage | `marriage`: 150 coins, relation >= 30, floor 20 while it holds | a permanent floor | no dowry, no kin duties, no consent, war just ends it |
| War | `declare_war`: relation -80, all treaties and marriage end | nothing else | no defiance, no casus belli, no cost to honour, no reaction from third parties |
| Journeys | `Journey` (envoy, marriage, war, treaties travel by road) | diplomacy takes time and can be seen on the road | good base for new journey kinds |
| Titles | realm.rs: Lord, Baron, Count, Duke at renown 150/350/700, one charter each | automatic from renown | nobody grants them; no vassals; titles do not mean holding land from anyone |
| Decrees | realm.rs: taxes, rations, long hours, muster | happiness trade-offs | villagers are one pool: no free/unfree, no custom, no court |
| Courthouse | `COURTHOUSE` building | exists | could become the manor court |
| Events | `choice` (plague, preacher, noble's visit with feast, winter, focus) | timed decisions | a base for the lord's summons, aids and the royal progress |
| Wild places | wilds.rs: camps, lairs, abbeys with tithe and goodwill, mineshafts held by garrisons | a living map | no fiefs: no land outside the village that is *held* |
| PvE villages | ai.rs: two computer villages using the same `World` calls | grow, trade, raid | a natural first "liege" and "vassal" to test with |

**The hard constraint.** A village's world changes only through commands its own owner signed (docs/archive/MULTIPLAYER-BROWSER.md, docs/ALLIES.md). Every bond between two players must therefore
be **two records, one in each world**, set by each side's own signed command: an offer travels as a journey, the other side accepts with its own command, and each world keeps its half.
Nothing in one village may reach into another's stock or soldiers. Everything below is designed that way.

---

## 3. The design

### 3.1 Principles

1. **Personal bonds, kept in both worlds.** Homage, marriage and kinship are records `Bond {tag, kind, since, terms}` in each world. Each side can only change its own half; a mismatch
   (one side thinks the bond stands, the other broke it) is settled by the journey that tells the other side, just like a declaration of war today.
2. **Obligations are tracked, not enforced by force.** The game counts what each side owes and did (soldier-days served, aid paid, summons answered, protection given). Breaking them is
   possible and visible. The punishment is social: honour, opinion of everyone, and a lawful reason (casus belli) for the wronged side.
3. **Honour is public.** Every village has an **honour** score that all others can see (it travels in the hello and in the village list). Keeping oaths raises it slowly; breaking them
   drops it sharply. Low honour makes every agreement harder.
4. **The village below the lord matters.** Villeins, free tenants and custom give the lord real choices with real resistance, and they connect to the existing happiness, plague and
   workforce rules.
5. **Computer villages and an abstract Crown play the same rules**, so a single player gets the whole system.

### 3.2 Opinion with reasons (replaces the bare number)

`relations: Vec<(tag, i32)>` becomes a list of **opinion modifiers** per village: `Opinion {tag, reason: u8, value: i16, until: u64}` (until 0 = permanent while the cause lasts).
The relation is the sum, clamped -100..100. Reasons (first set):

| Reason | Value | Lasts |
|---|---|---|
| Gift / envoy | +8 each (as today), stacking to +30 | fades 1 per 3 days |
| Married into our house | +25 | while the marriage holds |
| Kin (married to someone we are married to) | +10 | while it holds |
| Our liege / our vassal | +15 | while the bond holds |
| Kept an oath to us (answered a summons, paid an aid, defended us) | +5 to +15 | 30 days |
| Broke an oath to us | -30 | 90 days |
| Attacked us / attacked our vassal or kin | -40 / -20 | 60 days |
| Defied us properly (diffidatio) | -20 | 60 days |
| Made war without defiance | -50, and -15 with everyone who hears of it | 120 days |
| Neighbours (borders close) | -5 | while close |
| Shared enemy (both at war with the same village) | +10 | while it lasts |
| Rival claim (both claim the same fief) | -20 | while it lasts |
| Honour difference | (their honour - 50) / 5 | always |

The village list and the diplomacy panel show the breakdown ("why do they feel this way?"). `relations_flat` keeps its layout (tag, value, marriage, treaty bits) and gains
`opinion_flat(tag)` for the breakdown, so the client and the agent tools keep working.

**Honour** (0..100, starts at 50) is a field of `World`: oath kept +2, aid paid on time +3, summons answered +3, defence of a vassal +5; oath broken -15, war without defiance -25,
felony -30. It recovers 1 per 10 days towards 50 from below. It is hashed, in the snapshot, and sent in the hello so others see it.

**Phase 1 as built (December 2026).** The rules are in `crates/game-core/src/feudal.rs` (tests in `feudal_tests.rs`); `RULES_REVISION` 10, `SYNC_PROTOCOL` 6.

* `World::opinions: Vec<Opinion {tag, reason, value, until}>`, at most one per village and reason, at most 256 (when full the weakest goes, first of equals, so every peer
  drops the same). Reasons built: old feelings and other dealings (`rel_add`, the diplomacy focus; fades), gifts and envoys (+8 an envoy, gift caravans by worth, cap +30, fades),
  honest trade (+2 a settled caravan, cap +20, fades; not in the table above, it was the old `rel_add(2)`), married (+25, worked out from `married`, floor 20 kept),
  attacked us (-40, 60 days, renewed not stacked), defied us / we defied them (-20, 60 days), war without defiance against us (-50, 120 days), heard of a war without defiance
  (-15, 120 days), at war (the old `-80 - max(r, 0)` of a declaration, fades). Fading is the old drift: positive 1 per 3 days, negative 1 per 2, not with allies.
* Not built: kin, liege/vassal, oaths, neighbours, rival claims (later phases), and **shared enemy**: a world does not know whom the other village is at war with.
* **Honour difference** is never stored: one world must not depend on another's data. The page reads the other village's honour off its copy of that world and passes it in
  (`relation_with_honour`, `treaty_acceptable_with`, `honour_opinion`); it is used for the breakdown on screen, the agent's `relations`, and for answering offers (our own
  answers and the computer villages'), where low honour makes agreement harder but high honour cannot override what the treaty itself requires. The hello does not carry
  honour: every peer already holds a replayed copy of every village.
* `World::honour` (start 50): war without defiance -25, a defiance of a village that did not wrong us (no attack, defiance or treacherous war from them in force) -10; +1 every
  10 days up to 50.
* Defiance is journey kind 7 (`JK_DEFY`, rides like the war herald, free). On arrival in the sender's world: honour cost, treaties and marriage with that village end, and
  `defied` remembers (tag, tick). A declaration (the `JK_WAR` herald's arrival or the instant `declare_war`) is lawful when a defiance against that village arrived at least
  `DEFY_DAYS` = **1** day (not 3: a day is 240 ticks and the two heralds already take a day or two on the road) and less than 30 days before, or when that village wronged
  us. Every war is recorded in `wars` (tag, tick, lawful; `war_record_flat`, `war_lawful`).
* The other side hears of it with its own command: the herald's `arrive` notice makes the target's page call `hear(kind, tag, lawful)` and sign a `heard` op (kind 5 or 7,
  `lawful` read off its copy of the declarer's village). Its treaties and marriage with the sender end, and it gets the defied-us or the war (and treachery) modifiers. The
  computer's villages are told directly by the page (as their envoys and weddings were), and **third parties** among them get "heard of a war without defiance" (-15); players
  who are third parties see it through the declarer's lower honour (the honour term), not a stored modifier.
* The computer's villages never declare war (they raid, which is an attack: -40 in the defender's world), so they have nothing to defy before.
* Old snapshots (layout I and before) load with honour 50; each old relation becomes one "old feelings" modifier (less the marriage's +25 for married villages, so the number
  reads the same). The new state is snapshot layout J, hashed in the "trade and diplomacy" part.

### 3.3 Ranks and the ladder

Today titles come from renown alone. They become **held from someone**:

* **Knight** (new, below Lord): the rank of every new village and of the knights a lord enfeoffs (3.7).
* **Lord / Baron / Count / Duke** as today, but a title above Lord is now **granted by your liege** (the Crown, or a player liege) when you have the renown for it *and* the liege's
  opinion is at least +20. Granting is the liege's choice (`grant_title`), which costs him nothing and gives +20 opinion. Renown keeps its thresholds (150/350/700); reaching one only
  makes you **eligible**. Titles once granted are kept unless forfeited (3.5).
* **King**: no player starts as one. The **Crown** (3.4) is the king. A Duke with at least three vassals, two of them Counts or higher, may **claim the crown**: a long war against the
  Crown's loyalists (late phase; optional).
* A liege can only grant a title lower than his own. A vassal may hold more than one fief from different lords (simple homage), but has exactly **one liege**.

Charters stay (one per title above Lord) but the liege grants them with the title.

### 3.4 The Crown: a giant kingdom far to the east (the overlord)

The Crown is a **real place on the map**: a huge royal city and castle, far from every player, already fully built when the world starts. **It never grows**: no new buildings,
no new walls and no research. It **demands things of every village**, it **trades by cart**, it keeps a **relationship** with each village like any other village, and it **can be
defeated, but only with great effort**. When nobody is attacking it, it **repairs quickly**. Every village starts as a **tenant-in-chief of the Crown** (tag `-1`).

**Phase 2a as built (December 2026).** The rules are in `crates/game-core/src/crown.rs` (tests in `crown_tests.rs`); `RULES_REVISION` 11, `SYNC_PROTOCOL` 7. The Crown is
not yet a place: it is tag `CROWN` = -1, off the east edge of the map, and everything it does to a village lives in that village's own `World` (`World::crown`, hashed in the
"diplomacy" part, snapshot layout K, checked on load). No rolls come from the village's random stream: the Crown's days are hashes (splitmix64) of the seed, the village's site
and the day.

* **Opinion**: the phase-1 opinion with tag -1 (`relation(CROWN)`, `opinion_flat(-1)`). New reasons (feudal.rs `OP_FEALTY` .. `OP_SUSPICION`): fealty as a tenant-in-chief
  (+15, worked out, never stored; the table's "our liege"), the village's own honour ((honour - 50) / 5, worked out here because it is this world's own number), tribute paid
  on time (+10, 30 days), tribute overdue (1, 2, ... 5 more a day, down to -60, fades once paid), summons answered (+10 serving, +5 scutage, 30 days), summons refused (-30,
  90 days), aid paid (+8, 30 days), aid refused (-20, 60 days), the feast (+20 good, -10 poor, 30 days), the king turned away (-40, 120 days), a licence bought (+5, 30 days),
  Crown suspicion (-2 a day while unlicensed works stand, to -40, easing 1 a day after). Gifts (a gift cart to -1) and envoys work as with any village. The Crown is left out of
  `relations_flat` (it has its own card).
* **Titles**: renown makes the village eligible (`TITLES`); `crown_titles` (the realm's day) grants the next title on a day the Crown's opinion is at least 20, one step a day,
  with a licence to crenellate. A new village stands at 15 (fealty), so its first tribute paid on time (+10) is what opens the way. Titles once granted are kept; old saves keep
  theirs. Charters stay with titles as before.
* **Tribute** (`CH_TRIBUTE`): on days 10, 20, ... by title, `TRIBUTE` = Lord 40 grain; Baron 100 grain, 15 iron, 25 coin; Count 200, 35, 60; Duke 300, 60, 100 (a quarter more
  while the opinion is below 0); due 6 days later; owed amounts add up (capped at four seasons) and the oldest due date stands. "Send the carts" loads carts for what is owed less
  what is already on the road; any cart to the Crown carrying grain, iron or coin pays tribute first. Carts take `crown_distance` = (1200 - x) x 0.4 + 240 units at caravan
  speed (about 1.5 to 4 days, a minute more for loading), can be robbed like any caravan, and count as paid on arrival. "Not now" is the default when the choice runs out.
* **Summons** (`CH_SUMMONS`, Baron up, a roll of 1 in 10 a day at least 20 days after the last, never while soldiers are still away): `SUMMONS` = 10 / 20 / 40 soldiers taken
  from the barracks (cheapest first) into `away` as the Crown's contingent (`away_to` tag -1), paid field wages, back after 40 days with half of them veterans and 4 coins of
  plunder each (no losses in 2a); or scutage, 2 coins a soldier-day at once; or refuse (-30, honour -15; the default when the choice runs out). An untargeted `return_army`
  leaves the Crown's contingent away.
* **Aids** (`CH_AID`, 1 in 20 a day at least 25 days apart): 30 / 80 / 150 / 250 coins, or refuse (-20, honour -5).
* **Royal progress** (`CH_PROGRESS`, population 25+, 1 in 30 a day at least 40 days apart): costs 120 grain, 20 meat, 40 coin for a Lord, half again per title; the court is
  lodged with what the stores have; a good feast (paid in full and a plaza or a keep stands) is +20, 15 renown (`FEAST_RENOWN`, counted in `renown`) and a lift in mood,
  anything less a poor one (-10); turning the king away is -40 and honour -10.
* **Honour**: tribute on time +1, a summons served +3 (scutage +1), an aid paid +3; refusals as above.
* **One decision at a time**: a Crown demand waits in `crown.demand` while another decision is open, and a village event (plague, preacher, noble, winter, focus) put while a
  Crown demand is shown takes its place; the demand is put again afterwards. The steward stops for Crown demands like any decision.
* **Trade** (`crown_trade(res, amount, want, ask, escort)`, the `crown` op kind 1): goods for coin (`want` GD), coin for a good (`res` GD), or goods for the licence (`want` 200);
  `ask` a price a unit in hundredths (0: the Crown's price). Goods: wood, planks, stone, iron, grain, tools, meat, bread, charcoal, each with a target stock; the Crown's stock
  today is target x 50..150% (a hash of the day) plus what this village sold it today less what it bought; the quota is a quarter of the target a day (half again with a market
  charter). It pays 80% of the base price at the target up to 130% the further below, asks 130% down to 80% the further above (x (1 - opinion/400), x 0.9 from opinion 60).
  A cart is decided on arrival, in order: tribute part; opinion at or below -50 (embargo); at war with the Crown (a declaration on tag -1); tribute more than 10 days overdue
  (judged before the cart's tribute part is counted); a good it buys (or sells) today; within the quota; the asked price at most its price x (1 + opinion/200) (opinion 60+
  pays its price x 1.1 when no price is asked). Refused goods, the coin paid and goods bought come back on a return cart (`crown.returns`) after as long as the way out took.
* **Licence to crenellate**: stone walls of tier 2 and 3, towers of tier 1 and up, and any keep. `buy_licence` (the `crown` op kind 2): 300 coins x (200 - opinion) / 200, not
  under embargo; or a cart of a good the Crown buys today worth the price at its buying price; or free with a title grant. Building without it is allowed (nothing is blocked:
  no existing test or village changes), and the suspicion modifier runs while such works stand unlicensed. **Departure**: a new village starts without a licence; a snapshot
  from before the Crown (layout J and older) loads with one exactly when it already has such works, so a save's walls stay lawful and its state hash is unchanged otherwise;
  the testing tool `cheat(15, 1)` grants it (`cheat(15, 0)` takes it away).
* **Punishment hook**: a summons, aid or progress refused while the Crown's opinion is below -50 records a warning (`crown.warnings`, event `CR_WARNING`).
  **TODO (2c)**: after the first warning the next refusal sends the punitive army; paying the overdue tribute turns it back.
* **Computer villages** (ai.rs `answer_crown`): send tribute whenever the stores hold it, serve a summons while twice the soldiers asked are at home, else pay scutage when the
  chest holds it and 80 more, else refuse; pay an aid with 50 coins to spare; always lodge the progress.
* **Interface**: the Crown card in the town hall (opinion and reasons, title eligibility, tribute and "Send the tribute", the waiting demand, the licence with Buy, soldiers on
  service, the market with Sell / Buy / Trade for the licence buttons); the demands in the decision box with their prices; Crown events in the log. Agent tools `crown`,
  `crown_trade`, `buy_licence` (needs `confirm`), demands through `decide`; MCP mirrors in `mcp/` (browser bridge, guardrails, the headless engine's `crown` / `licence` actions).
* **Not built in 2a**: carts to the Crown are not drawn on the map (they have no village to walk to; 2b gives them the Royal March); the opinion thresholds for "better prices
  and the royal company" (60+) beyond the treaty price, royal marriage, grants of charters by the Crown, arbitration, and the punitive army.

**Phase 2b as built (December 2026): the Royal March.** `RULES_REVISION` 12 (a cart's time to the Crown is now worked out from the real road); `SYNC_PROTOCOL` unchanged
(no command changed shape). The Crown is now a place.

* **The map** (`terrain.rs`, `royal_march.rs`): `X_MAX` = 3000; y stays ±1200 (`terrain::on_map`). `land_ext` wraps the old land function: west of `JOIN` (1000) it *is*
  the old land, and further east the March may only raise ground where the old land is below 1 (blended over old heights 0..1), so every old height of 1 or more is
  bit for bit what it was (tests: `the_old_land_is_unchanged_bit_for_bit` for five seeds, `sites_deposits_and_wild_places_do_not_move`; sites, deposits, neutral places,
  mineshafts and tunnels read the old land directly). The March (`royal_march::March`, a pure function of the seed, cached) is an oval landmass round x 2360 with hills and
  mountains away from the city and the road; the **land bridge** leaves the old land where it reaches furthest east (searched per seed on rows within 240 of y = 0, solid for
  200 units inland), about 90 wide, low (rising gently from the old shore to about 5.6) and graded where the road runs; the **river** rises in the north-east hills, bends
  round the north of the city and crosses the neck at (1838, 0) on its way to the southern sea, with banks above its level; the road crosses it on the **royal bridge**
  (`March::deck`). The city stands on a plateau (13) with the town's terrace at 16.5 inside r 222, falling away as a glacis. `RIVER_NX` x `RIVER_NY` (1681 x 961) river grid.
* **Navigation** (`march.rs`): the grid is 1680 x 960 cells (`NX` x `NY`); the old map's 960 columns are built behind the loading screen as before (`nav_build_step`), the
  March's 720 only the first time a route looks at one (`east_part`, built in one go, the same on every peer). The royal bridge's deck is a corridor over the river (like a
  tunnel), so armies and the king's road cross it. A test routes an army from the home site over the land bridge and the royal bridge to the city gate for two seeds.
* **Fog of war**: `FOG_NX` x `FOG_NY` = 105 x 60 cells of 40; a snapshot with the old 60 x 60 map is widened on load (`widen_fog`; the state hash counts cells seen, so it is
  unchanged). Bounds checks (`MAP_LIMIT` 3300, raid distances, routes) use `on_map`.
* **The royal city** (`royal.rs`, `World::royal_city(seed)`, wasm `World.new_royal_city`): a world of its own at (2300, 0), laid out from the seed alone by hand-written code
  (no planner), 1758 buildings, in about 0.2–0.4 s native: the moat (304 pieces at r 268, fed by a canal from the river bend), the outer wall at r 250 (the top tier with
  rampart, crossbows, guns, hoarding and banners) with a tower every five pieces (about 38 units) and three gatehouses (a gate between two towers behind a drawbridge: west on
  the king's road, north-east, south-east), the lists, the inner wall at r 212 on the town's terrace (3.5 higher), gates turned off the outer ones, the royal town (houses on
  five rings, markets at the gates, a cathedral on its square, barracks, storehouses, wells, a courthouse, a hospital, a chapel, streets from the gates and a ring street),
  the castle on its hill (`levels` disc r 94 at 27), a dry neck ditch (Lower Ground pieces) towards the west gate, a lower outer curtain at r 84 (the top tier on the west arc
  as a shield wall) and a higher inner curtain at r 62, twin towers at every gate, the palace castle (town hall, top tier) and the keep. At the royal bridge a bridge-head fort
  (a gate, walls and four towers). Towers stand off the wall line at mid-slot, so they work whether towers are wall-run nodes or not. Test: the same city every time, every
  building but the earthworks, water and roads on dry ground, the moat wet, the neck ditch dry and deep, the hill above the terrace above the lists. It never builds and is not stepped (siege, repairs and the garrison are 2c).
* **Travel**: `crown_distance` = (the way overland to where the king's road leaves the old land x 1.15 + the road's real length + the outer wall's radius) x `KINGS_ROADS`
  (0.33: paved royal roads and post-horses), about 1.5 to 4 days at caravan speed, as before (tested for every site of three seeds: the further from the bridge, the longer). `crown_service_flat` lists soldiers on the Crown's campaign for the page.
* **The page**: the ground grid is 1681 x 961 vertices (`NVX` x `NV`); the old map loads as before, the March a few seconds after the game opens (`Terrain.loadEast`:
  its chunks, river water and the sea's hole for its river; it is open sea until then). The water and wall-grime shaders read the wide height texture; the camera ranges to
  x 2970; the minimap and the realm map are 7 : 4 with the March and its fog. The royal city is a `Village` named "the Royal City" (gold), its models made a slice at a time;
  it is listed first in the village list (with Visit) and drawn on the maps, but is no target in the army form. Carts, envoys and the summoned soldiers (a standard and their
  ranks, out and home) walk to it on the travellers' road: overland to the head of the king's road (straight, as the core counts that leg), then the road itself.
* **Not built in 2b**: trees on the March (the forest is the old map's), ships on its sea, ferries to its coast, the water gate, and everything of 2c.

#### 3.4.1 What it is

* A `World` of its own, like the computer villages of PvE mode (docs/PVE.md): the same buildings, walls, towers, garrisons and battle rules, laid out by hand-written code
  (3.4.7), not by the AI's build planner. Its controller (`Crown`, next to `Ai` in ai.rs, kept out of the village's `World` hash like `Ai`) only answers, demands, repairs and
  defends. It never places a building after the start.
* **Its stores refill every day** from the royal lands (a fixed income of grain, coin, iron and so on), up to a cap. That is what it trades from and what pays for its repairs.
  Nothing it does depends on how big it gets, because it does not get bigger.
* **The garrison is fixed**: **2000 or more** soldiers of the top tiers (decided), with every upgrade, plus the archers in its towers and crossbowmen and guns on its walls. Dead soldiers are
  replaced from a **royal reserve** (3.4.5), not trained.

#### 3.4.2 What it demands

Its demands use the existing `choice` machinery (new kinds `CH_SUMMONS`, `CH_AID`, `CH_PROGRESS`, `CH_TRIBUTE`), so the UI and the steward already know how to show and
auto-answer them. Its daily rolls are hashes of (seed, village, day), as in wilds.rs, never draws from the village's random stream.

* **Tribute** (new, the main one): every season, goods by title (a Lord 40 grain; a Duke 300 grain, 60 iron, 100 coin), **sent by cart** to the royal city. It counts as paid when
  the carts arrive (the caravan machinery), so the road and its dangers matter. Late is better than never: the opinion loss grows with each day overdue.
* **Summons to the host** about once a season from Baron upwards: "Send N soldiers for 40 days" (Baron 10, Count 20, Duke 40). The army marches to the royal city and goes off
  on campaign for 40 days (soldiers away, paid by you, back with experience and a share of the plunder), or pay **scutage** (2 coins a soldier-day), or refuse (opinion -30,
  honour -15).
* **Aids**: once in a while an aid (the king's ransom, the prince's knighting, the princess's wedding), a fixed sum by title.
* **The royal progress**: the king's visit (Bergfried has the same event). Lodging the court costs grain, meat and coin; a good feast (a plaza, a keep, full stores) gives opinion
  +20 and renown, a poor one -10. Turning the king away counts as a felony risk.
* **Grants and justice**: titles and charters (3.3); arbitration between its vassals; the **licence to crenellate** (decided: in). Stone walls above tier 1, stone towers and the keep need a
  licence. It can be **bought** from the Crown (coin, cheaper with high Crown opinion), **traded** for (a cart of goods the Crown wants: iron, stone, grain), or **granted** free
  as a reward (a title, a summons answered with distinction). A liege player can grant licences to his own vassals, and so trade them for service or goods. Building without
  one is possible, but gives a "Crown suspicion" modifier (-2 Crown opinion a day while the unlicensed walls stand) and is a reason the Crown may give for its punitive army.
* **Punishment** (this makes it a hard power): a village that refuses demands while Crown opinion is below -50 is warned once, and then a **royal punitive army** marches on it
  (strength by title, about 1.5 times a raid of that village's size, with siege engines from Count upwards). It burns, takes a tribute's worth of loot and goes home. It does not
  try to wipe the village out. Paying the overdue tribute while the army is on the road turns it back (like `bribe`, at a fixed price).

#### 3.4.3 The relationship

The Crown keeps an opinion of each village with reasons, exactly as 3.2 describes: tribute paid on time, summons answered, aids, feasts, gifts (envoys work as with any village),
attacks on its vassals, and honour. Thresholds:

| Crown opinion | What it means |
|---|---|
| 60 and up | titles granted when the renown is there; better prices; a royal company comes when you are raided and ask for help; a royal marriage becomes possible (very expensive, large lasting bonus) |
| 0 to 60 | normal demands, normal prices |
| -50 to 0 | higher tribute, worse prices, more refused trades, no grants |
| below -50 | embargo on everything but tribute, a warning, then the punitive army |

#### 3.4.4 Trading with the Crown (carts, decided by rules)

Trade with the Crown uses the existing caravans: the goods travel on carts on the road and are decided **when they arrive**. The Crown answers by fixed rules, so it can be
worked out the same on every peer from the village's own history:

* It **buys** what it lacks and **sells** what it has to spare. Each good has a target stock in its stores. Below the target it buys, and the further below, the better it pays.
  Above the target it sells, and the further above, the cheaper. There is a **daily quota** for each good, so it cannot be drained or flooded.
* It **accepts** a cart if all of these hold:
  * Crown opinion is above -50 (tribute is always accepted).
  * You are not at war with it.
  * There is no unpaid tribute older than 10 days (then it takes the tribute part only).
  * The good is one it buys today and is within the quota.
  * The price asked is no more than its price for that good × (1 + opinion/200).
* Otherwise it **refuses**, and the carts come home with their goods (the existing `refuse` path) and a reason in the report.
* **Payment** travels back on a return cart of coin, or of the goods bought, so a long road is a real cost and a raid on the road is a real risk.
* An alliance-level opinion (60+) gives the treaty price (like a trade pact). A royal **market charter** granted by the Crown lets you sell more of a good a day.

#### 3.4.5 Defeating it (hard), and repairs

* **Repairs**: when no battle has touched it for `CROWN_QUIET` (about 3 minutes), every damaged wall, tower and gate gets back `CROWN_MEND`% of its hit points a minute (about
  10%), rubble is rebuilt piece by piece (a breach closes in about 10 minutes), and the garrison is refilled from the royal reserve at about 20 soldiers a minute. The reserve
  refills slowly (a few soldiers an hour, up to its cap). A siege that stops loses everything it gained.
* **A siege that keeps going stops the repairs**: an army camped within reach of its walls (a siege camp, see Bergfried's "siege camps" in 5.2) counts as a battle in progress
  for the repair rule, and an army on its road also stops supplies from coming in, which halves the reserve's refill. So the way to win is a long, supplied siege with several
  armies, siege engines, sapping, towers and ladders, and allies, not one big rush.
* **Winning** means taking the **citadel** (the keep at the heart, 3.4.7). The outer rings can fall and the king still holds out. When the keep falls the king is taken, and the
  victor chooses:
  * **Ransom**: a very large sum in coin and goods, the Crown restored but humbled (demands paused for a year, opinion reset to 0).
  * **Take the crown**: the victor becomes **King**. Every other village of this world that held from the Crown now holds from the victor (in their own worlds, through a
    journey that tells them: they may accept or **defy**, 3.5). The royal city stays as it is, repairs itself and pays its daily income to the new king.
* **Losing**: armies that break against it come home with what is left; Crown opinion -60 and a punitive army are certain.

**Phase 2c as built (December 2026): the siege of the Crown.** The rules are in `crates/game-core/src/siege_crown.rs` (tests in `siege_crown_tests.rs`, fuzzing in
`tests/hostile_input.rs`); `RULES_REVISION` 13, `SYNC_PROTOCOL` 8 (the `crown` op has new kinds that builds of 7 refuse); snapshot layout L (a block after K with the war
with the Crown, the royal city's siege and the weight of each battle unit; layout K saves load with no war and hash as before).

* **Where it is fought.** The royal city's own world (`World.new_royal_city`, local on every page) now carries a `RoyalSiege` (hashed, layout L) and is stepped with the
  village (`royal_watch` then `royal_step` every tick; its `royal_tick` runs only the battle, the drawbridges, the next wave and the quiet-time repairs, never the economy).
  An army goes in like an attack on a village whose owner is away: it marches to the ring in front (`royal_front`), and when it stops there the village's own world records
  only what an attack records: its soldiers leave as the contingent `SIEGE_TAG` (-2) (`crown_assault`, the `crown` op kind 3, which also starts the war: `war_begins(CROWN)`,
  honour -25 without a defiance, the Crown's opinion -80 or worse, unless a war with it is already under way), the survivors come home with the usual `return` (tag -2,
  no loot), and the end of the siege is `crown` kind 4 (0 lost, 1 ransom, 2 the crown). Paying off the punitive army is kind 5.
* **Seven stages, ring by ring**: the outer bridge wall, the inner bridge wall, the bridge-head fort, the outer wall, the inner wall, the castle, the keep (each with an
  anchor: its gate and the way out of it, captured when the city is laid out). Each is a battle of its own; the stages behind are numbers (`STAGE_GARRISON` = 160, 200,
  200, 520, 440, 360, 280: 2160 men). The attackers form up `FRONT` units out from the stage's gate (60, 60, 26, 62, 20, 34, 36); the stage's own posts are manned from
  its garrison (archers on its towers, three a tower, and a crossbowman on each stone wall piece, nearest the front first, at most `POSTS_MAX` 36, one man each as on any
  village's walls); only the stage's batteries fire, the six nearest the front (`ROYAL_BATTERIES`: with a gun on every piece of the city a 300-man army was wiped out by
  the walls alone). When the stage's last man is down and its garrison is spent the stage falls (`CR_STAGE` event) and the survivors go straight on to the next stage's
  front; after the keep the king is **captive** and the city waits for the victor's choice (`royal_resolve`). An assault ends when the attackers are all down or gone,
  after `ROYAL_BATTLE_SECS` (600 s) at one stage, or when nobody has fallen, fled or lost a building for `STALL_SECS` (60 s: only engines left, or posts nobody can reach).
* **Weighted soldiers**: `Unit::weight` (not serialised with the unit: the layout-L block carries the weights, only when one is above 1). A body of weight w has w times
  the hit points and damage (`unit_stat`), counts as w men in the dead, the fled, the report and the reserve (`Unit::men`); `battle_weights` and `battle_men` tell the page.
  Only the Crown's soldiers are weighted: `ROYAL_WEIGHT` 4 in the waves and the punitive army. The posts are one man each.
* **Waves**: at most `FIELD_BODIES` (250) royal bodies on the field (1000 men). When fewer than `WAVE_AT` (90) are left a new wave of up to 250 marches out of the stage's
  gate in a column of six and forms up in front of it (men-at-arms, spearmen, archers and knights in a fixed pattern). So a ring of 520 men is two waves, and no fight ever
  has more than 250 royal bodies.
* **Repairs and the reserve** (all in ticks of the royal world, from the battle and the camp only): `touched` is the last tick a fight or a siege camp touched the city.
  After `CROWN_QUIET` (90 ticks, 3 minutes) of quiet: every `MEND_EVERY` (30 ticks, a minute) each damaged piece gets `CROWN_MEND` (10%) of its hit points back and
  `GARRISON_REFILL` (20) men go from the reserve to the garrisons (the stage in front first); every `REBUILD_EVERY` (30) ticks the first ruin that can be rebuilt is (the
  Crown's stores are topped up to pay for it); every `RETAKE_EVERY` (120 ticks, 4 minutes) the Crown takes back a fallen stage. A breach of ten pieces closes in about ten
  minutes. The reserve (`RESERVE_CAP` 2000, full at the start) refills `RESERVE_REFILL` (40) men a day, half that while one of the attacker's armies stands within
  `ROAD_REACH` (40) of the king's road. A **siege camp** is an army of the attacker within `CAMP_REACH` (160) of the ring in front: while one stands nothing is repaired or
  refilled. The page tells the royal world both each tick (`royal_watch(camp, road)`), from its own field armies.
* **Winning**: `crown_siege_end(1)` (ransom): `RANSOM` = 3000 coin, 2000 grain, 600 iron, 800 stone, 200 tools, by cart (`crown.returns`, 500 a cart); the Crown restored
  (nothing owed, punitive army called off, every reason of its opinion dropped and the old feeling set so the opinion is 0), no demands, tribute or progress for
  `RANSOM_PAUSE_DAYS` (40, a year). `crown_siege_end(2)` (single player only, see below): `crown_siege.king`; the title Duke if lower; the licence; the Crown makes no
  demands any more and pays `ROYAL_INCOME` every day (120 coin, 150 grain, 20 iron, 40 stone); the royal world is the king's (`royal_set_king`, again after a reload) and no
  target. **Losing** (`crown_siege_end(0)`): the reason `OP_REBELLION` -60 for 120 days and the punitive army sets out. The page counts a siege lost when an assault ends with
  the Crown holding and no army of ours camps before the ring or marches on it, or when a siege is open with neither for a minute.
* **The punitive army** (in the village's world, `crown_siege.punitive`, hashed): a refusal while the Crown's opinion is below -50 is a warning; the next sends it (and a lost
  siege sends it at once). Its strength is `bandit_force(0.5)` x 1.5 (`PUNITIVE_X100`) in men, as weighted soldiers (men / 4, at least 3 spearmen and 2 archers), with a
  catapult and a ram per title step from Count up; it sets out from the royal city and takes `crown_ticks()` to arrive (the travellers draw it on the king's road, `JK.PUNITIVE`);
  it attacks like a raid (`begin_battle` from the head of the king's road, tag `CROWN`), its soldiers weighted and equipped (`EQUIP_MASK`), and its plunder is at most what
  is owed or a season's tribute (at least 40 coin), which pays what is owed. While it is on the road, paying what is owed (or the season's tribute) plus a fine
  (`PUNITIVE_FINE` 60/120/200/300 coin by title) turns it back. No dice: a raid's own rolls are its only randomness.
* **Balance (measured, seed 7, `explore_assault`)**: an army of 300 (100 spearmen, 60 archers, 80 swordsmen, 40 knights, 10 catapults, 10 rams) without studies loses at
  the outer bridge wall (kills 136 of its 160); with the armoury's studies it takes the outer bridge wall and breaks on the inner one (171 royal men down). The Crown's
  soldiers have padded armour, spear drill, masonry and drill manuals (`ROYAL_TECH`), not every study. Taking the city therefore needs a dozen such assaults kept up with a
  siege camp between them (or the garrisons refill), about what the plan asked for: defeatable, but quite hard.
* **Performance** (`bench_royal_wave`, ignored: a full wave of 250 weighted bodies, 937 men, against 293 attackers at the outer bridge wall, release build): 10.8 ms a tick
  on average, worst tick 18 ms; `bench_battle_walls` (manned) on the same machine 9.9 ms a tick, so the royal fight costs about 1.1 times the worst village fight. The
  royal city's `after_change` skips the moat water (141 ms on its 330 pieces) unless a moat piece came or went, and its roads during a fight.
* **The page** (`main.ts`): the Crown card has a "War with the Crown" part (the punitive army and the button that pays it off; the ring in front with its garrison, the
  waves, the reserve, repairing / under siege / under assault; "March on the royal city" for the selected armies, behind a warning that spells out the felony and the
  cost); the battle banner counts men (`battle_men`) and names the ring; weighted bodies close to the camera bring a comrade, far from it every other one is drawn
  (`render/army.ts`); the royal city is saved with the village (IndexedDB, only when it is not as built). Agent tools `crown_siege` and `attack_crown` (fenced like an attack:
  `allow_attack=1` and `confirm_attack`), mirrored in `mcp/`.
* **Departures from the plan**: the bridge walls are fought before the fort; stages fall back one at a time in quiet (not all at once); "take the crown" does not yet make
  other villages hold from the victor (there is no homage between villages until phase 4), and is single player only: in multiplayer each player besieges their own copy of
  the city and only a ransom can be taken (docs/archive/MULTIPLAYER-BROWSER.md). Losing does not keep a lost siege's gains: they are lost to the repairs. Battle orders are not offered in the
  royal city (the assault goes in ring by ring).

#### 3.4.6 Where it is: making the map bigger on one side

The map is the square [-1200, 1200] on both axes (`terrain::HALF`). Villages sit on the inner land (a rounded square of 70% of that), and the outer ring is coast and sea. There
is no room for a city of this size far from the players without touching the land they already have. The plan:

* **Extend the map to the east only**, to x = +3000 (a new `X_MAX`; y stays ±1200). Up to x = 1200 the land function is **unchanged**, so every existing world, save and seed
  keeps exactly the land it has now. Beyond the old coast a new landmass, **the Royal March**, rises out of the sea. It joins the old land by a **land bridge with a river and a
  fortified bridge** (the only dry road, a choke point for armies), and its coast can also be reached by ferry.
* The royal city stands at about (2300, 0), roughly 2300 units from the first village site and at least 1400 from the farthest one, on a hill above a river bend: the river
  feeds its moats and its harbour. Caravans need several days to get there (journey speeds are tuned for that distance), and an army a long march.
* What has to learn the new bounds: the terrain and river grids (`RIVER_VERTICES`, rendering in chunks so the new land costs nothing until you look at it), the navigation
  grid (`march::nav_static`, built for the new strip only when an army or cart first needs it), the fog of war (`FOG_N` × a wider strip, with a snapshot migration), the
  minimap, camera bounds and the realm map. Village sites (`terrain::sites`) do not change.

*Land bridge defences (added after the owner asked):* two walls cross the land bridge from water to water (at 40% and 85% of the way from the old land to the
neck, where it is narrow, about 90 wide), each with a gatehouse on the king's road and towers at the shores and every few pieces (`royal_barrier` in royal.rs). The royal
city's palace pad was also fixed so the castle stands on its hill instead of in a pit. These walls belong to the royal city's world: a player's army marching over the bridge
in its own world is not stopped by them until the siege rules of phase 2c bring the Crown's works into a battle.

#### 3.4.7 The royal castle: laid out like the strongest late-medieval fortresses

**What the research says**:

* **Concentric castles** (Krak des Chevaliers after its 13th-century rebuilding, Beaumaris, Belvoir) have two or more curtain walls. The **outer one is lower, so the inner one can
  shoot over it**. On flat ground the plan is a regular square (Beaumaris); on a hill the walls follow the contours (Krak, Margat). The weak side, where siege engines can stand,
  gets the strongest works.
* **The Theodosian Walls** of Constantinople, the strongest city walls of the Middle Ages, were a triple line from the outside in: a **wide moat** (about 20 m wide and up to 7 m
  deep), an **outer wall** with a walk, a **terrace**, and a much **taller inner wall** with nearly a hundred towers. Each line rose above the one in front of it.
* **Gates** were the weak point, so they got the most work. Flanking towers, a **bent entrance**, a heavy door and one or two **portcullises**, **murder holes** in the passage roof,
  and **machicolations** along the parapets for dropping stones and hot liquids on anyone at the foot of the wall.
* From general history (not checked in this research round): Carcassonne has a double curtain with the **lists** (a killing ground) between the two walls; Malbork is three
  castles in a row (outer, middle and high castle), each to be taken in turn; Caerphilly used **artificial lakes**.

**The layout, from the outside in** (built only from pieces the game already has: stone walls of the top tier with ramparts, crossbowmen, guns and hoarding; towers with crossbows
and guns; gates; drawbridges; moats; the Castle compound; the keep):

| Ring | Radius (about) | What stands there | Model |
|---|---|---|---|
| Approach | 260–400 | cleared ground, one road up a slope (no cover for siege camps close in), the fortified bridge on the river | glacis |
| 1. Outer moat and town wall | 250 | a wide wet moat fed by the river; a stone wall at full tier with a tower every ~40 units; three gatehouses, each with a barbican, drawbridge and bent entrance | Theodosian moat and outer wall |
| The lists | 220–250 | open ground between the walls: attackers who get over the first wall are under fire from both | Carcassonne |
| 2. Inner town wall | 215 | taller, ramparts, crossbowmen and guns on every piece, hoarding; behind it the royal town (houses, markets, cathedral, barracks: real buildings that can burn) | Theodosian inner wall |
| 3. The castle | 90 | on a raised hill (earthworks raise it ~12, so every defender has the high ground, 5.2 item 1); a **dry neck ditch** where the hill meets the town; a **shield wall** facing the town gate; a concentric castle: a lower outer curtain and a higher inner curtain with round towers; a twin-towered gatehouse with two portcullises and murder holes | Krak, Beaumaris |
| 4. The citadel | 30 | the keep (a tall Bergfried): the last refuge and the win condition | Bergfried |
| Water gate | | a harbour on the river behind the castle with its own chained water gate | |

**2000+ soldiers without killing performance** (decided: waves, not every soldier drawn, fewer but stronger soldiers). The battle has a cap of 300 soldiers a side today
(lib.rs `begin_battle`). The plan:

* **Fewer, stronger bodies.** A royal soldier in the battle stands for several men (`weight`, e.g. 4): he has `weight` times the hit points and deals `weight` times the
  damage, and his loss counts as `weight` men in the reports and the reserve. 2000 men are about 500 bodies. The rules stay the same for everyone; only the Crown's soldiers
  carry a weight above 1.
* **Waves.** At most about 250 royal bodies are on the field at once. The rest wait in the barracks of each ring (counted, not simulated). When the field falls below a
  threshold, the next wave marches out of the nearest gate. Wall and tower garrisons are posts, as today, and cost little.
* **Ring by ring.** An assault is fought one ring at a time. The rings behind wait as numbers, and come in only when the ring in front falls.
* **Not all drawn.** The page draws every body near the camera and thins the far ones (one drawn figure for several bodies, the same idea as the march's crowd rendering),
  with banners that show the true numbers.
* Measured with the existing perf bench (perf_bench.rs and the web perf scripts) before the rest of 2c is built: a full wave against a big player army must keep the tick
  under its budget.

Sources for the castle layout: [Concentric castle (Wikipedia)](https://en.wikipedia.org/wiki/Concentric_castle), [Krak des Chevaliers (Wikipedia)](https://www.wikipedia.com/wiki/Hisn_al-Akrad),
[Linear castle (Wikipedia)](https://en.wikipedia.org/wiki/Linear_castle), [Concentric castles (Castles and Manor Houses)](https://castlesandmanorhouses.com/types_05_concentric.htm),
[Theodosian Walls (World History Encyclopedia)](https://worldhistory.org/Theodosian_Walls/), [The Theodosian Walls (The Byzantine Legacy)](https://www.thebyzantinelegacy.com/theodosian-walls),
[Triple walls of Constantinople (War History Online)](https://www.warhistoryonline.com/history/development-awe-inspiring-triple-walls-constantinople.html),
[Van Millingen, *Byzantine Constantinople* (Project Gutenberg)](https://www.gutenberg.org/ebooks/61475), [Murder hole (Wikipedia)](https://EN.wikipedia.com/wiki/Murder_hole),
[Machicolation (Designing Buildings)](https://www.designingbuildings.co.uk/wiki/Machicolation), [How to defend a medieval castle (History UK)](https://www.history.co.uk/articles/how-to-defend-a-medieval-castle),
[The gatehouse (PBS NOVA)](https://www.pbs.org/wgbh/nova/lostempires/trebuchet/gatehouse.html).

#### 3.4.8 Multiplayer

* Every page simulates the Crown locally from the world name, as it does the PvE villages, so every player has it from the start.
* Its **relationship with each village** (opinion, demands, tribute owed, honour) lives in that village's own `World` and changes only through that village's own signed
  commands (paying, answering, sending carts, attacking). So every peer sees the same Crown attitude towards each player.
* Its **physical state** (damage, garrison, stores) is shared only once it can be made a function of every player's signed commands that touch it (attacks and trades, ordered
  by tick and player key). Until then (first version) each player besieges their own copy, and "taking the crown" is single-player only. Because it repairs fast, two copies
  rarely look different for long.

### 3.5 Homage between players (and computer villages)

A village can become the **vassal of another village** instead of holding directly from the Crown.

**Making the bond** (each step a signed command of the side that acts; the offer travels as a journey):

1. `journey_start(JK_HOMAGE, liege_tag, terms)`: the would-be vassal sends a procession. Terms: service days per year (default 40), soldiers per summons, castle-guard yes/no, and
   whether it is **liege homage** (only possible if the vassal leaves the Crown or its current liege: that is a break, see below) or **simple homage**.
2. On arrival the liege's page shows the offer; the liege accepts with `homage_accept {tag, terms}` (its own world records `Bond {tag, VASSAL, terms}`), or refuses.
3. The acceptance travels back (journey `JK_HOMAGE_ACK`); the vassal's world records `Bond {liege, LIEGE, terms}`. Both now see each other as liege/vassal. A lord may also
   **invite** a village to do homage (the same thing started from the other side).

**What the vassal owes** (counted in the vassal's own world, reported to the liege through the existing message channel and checked by the liege's world when the soldiers arrive):

* **Service**: when the liege sends a **summons** (`summon {tag, soldiers, days}`; a message, plus a journey so it takes time), the vassal answers by sending an army as **guests**
  (the machinery of docs/ALLIES.md stage 1, which already moves soldiers into another world through two signed commands). The days served are counted by the host (the liege) per
  vassal per year. Up to the agreed days it is service; beyond that the liege must pay wages or release them.
* **Castle-guard**: soldiers stationed as guests in the liege's towers for the agreed time.
* **Scutage** instead of service: a caravan of coin (the caravan machinery, kind gold).
* **Aids** on the three occasions (when the liege is raided and loses a battle: "ransom"; when he gains a title: "knighting"; when he makes a marriage: "dowry").
* **Relief** when the vassal's title rises (a share of a day's tax).
* **Consent to marry**: a vassal's marriage with a third village needs the liege's consent (a message the liege answers); marrying without consent is a slight (-20 opinion), not a
  break.

**What the liege owes:**

* **Protection**: when a vassal is attacked and asks (`ask {kind: 1}`, which exists), the liege is expected to send soldiers or come in person within N days. Ignoring the call is a
  **failure of lordship**: honour -10, and the vassal gains the right to defy without dishonour.
* **Justice**: two of his vassals at war: the liege can **arbitrate** (`arbitrate {a, b, ruling}`; both receive it). A vassal who ignores a ruling commits a slight, then a felony.
* **Maintenance**: the liege pays the wages of service beyond the agreed days, and a vassal that has served well can be rewarded with land (a fief, 3.7) or a title.
* **No unjust demands**: summoning more than the agreed days, or aids outside the three occasions, costs the liege honour and gives the vassal grounds to refuse.

**What the bond gives** (so it is worth it):

* The vassal: protection, the liege's better title opens charters, trade at alliance prices with the liege and all his other vassals, the **liege's peace** (two vassals of the same
  liege cannot start a battle with each other without defiance, as with non-aggression today).
* The liege: soldiers without wages for the agreed days, scutage income, renown (+10 per vassal, more per titled vassal), a voice that third parties respect (his vassals' attackers
  get -20 opinion with him).

**Breaking the bond:**

* **Defiance** (`defy {tag}`, a journey `JK_DEFY`): the formal renunciation. It ends the bond in both worlds when it arrives, and war may follow after `DEFY_DAYS` (3) days. It costs
  honour only if the other side had done no wrong (-10); after a failure of lordship or an unjust demand it costs nothing.
* **Felony**: a vassal who attacks his liege without defiance, refuses three summons in a year, or ignores arbitration commits felony. The liege may then **declare forfeiture**:
  the vassal's title is revoked in the liege's eyes (the vassal's world drops one title when the journey arrives, unless the vassal has meanwhile defied: a race the history
  decides), and every other vassal of that liege gains a -20 modifier towards the felon. Forfeiture gives the liege a **lawful war** (no honour cost, no third-party anger).
* **Escheat**: a vassal village that is abandoned (its player gone for good, or a computer village destroyed) returns to its liege: the liege gains its renown share and its fief.

**Rear-vassals.** A vassal may have vassals of his own. "The vassal of my vassal is not my vassal": a rear-vassal owes nothing to the top liege, and in a war between liege and
vassal the rear-vassal follows his own lord. Under **liege homage** (France after the 12th century, England by law) the top liege's claim comes first; this is a game option per
world ("Liege homage to the Crown comes first": on by default).

### 3.6 Marriage, kin and the household

* **Marriage** stays a journey, but becomes an agreement with terms: a **dowry** (goods sent as a caravan by the bride's side), the liege's **consent** if either side is a vassal,
  and it creates **kinship**: the two villages, and anyone married to either, are kin.
* **Kin** cannot attack each other without defiance (as with the liege's peace), defend each other when asked (expected, honour +5 if done), and their opinion floor is 20 (the
  present marriage floor).
* **Hostages and wards**: a peace after a war can include a **hostage** (a hero or a few soldiers kept as guests in the victor's village for the peace's length). Breaking the
  peace while a hostage is held kills the hostage (honour -20). This gives peace treaties teeth.
* **The household**: the hero becomes the lord's **heir**; the lord's household (steward, marshal, chaplain, reeve) are the existing roles (the steward, the reeve who proposes
  focus) given names in the UI. No dynasty simulation: villages do not die of old age.

### 3.7 Fiefs on the map: land that is held

Today the land outside the village is only camps, lairs, abbeys and mineshafts. Add **manors** (Bergfried's regions with a Manor House or a Tower House are the same idea):

* An outlying **manor site** is a neutral place (terrain::neutrals gains kind 6) with a field area. A lord claims it by clearing the camp near it and building a **manor house**
  (economy: grain or wool income per day, needs workers on loan) or a **tower house** (defence: a garrison that watches the wilds, as a watchtower does now, and stops camps
  coming back within its reach).
* A lord can **enfeoff a knight** with a manor (`enfeoff {site}`): the manor stops paying income and instead gives a **knight's service**: a mounted knight and 4 men-at-arms who
  join every summons and defend the manor for free. That is the core trade-off of feudalism in one choice: coin now, or soldiers owed.
* Fiefs can be **granted to vassals** (players): a lord gives a manor site to a vassal (`grant_fief`), who then holds it from him. Taking it back without felony is unjust
  (honour -15).
* Manors can be **raided and taken** by other lords; holding one is a **claim** (casus belli) for its former holder.

### 3.8 The manor: free tenants and villeins

Villagers today are one pool with one happiness. Split the workforce into **free tenants** and **villeins** (a share, not individuals; `villein_pct`, starts at 70%).

*Decided: the middle way.* The rules use the share. The client gives each named villager a status drawn from a hash of the villager's id and the share (so the number shown villein matches the share, and a villager keeps their status unless freed or the share changes). Events about flight, manumission and revolt name a villager of the right status.

* **Week-work**: villeins work the demesne (the lord's farms and workshops) without wages; the share of farms that are **demesne** is a decree (`demesne_pct`). Demesne output goes to the
  lord's stores; tenant farms feed the villagers and pay **rent** in coin (more tax, less grain in the stores).
* **Boon-work** at harvest: a decree "call the boon-work" doubles harvest speed for three days and costs happiness among villeins.
* **Dues**: merchet (a coin when a villager marries: births give a little gold), heriot (a death gives a little gold or a beast), **mill and oven fees** (a bakery and a mill earn a toll).
  Each due is a decree you may levy or waive.
* **Custom**: the dues and services in force on day 10 become the **custom of the manor**. Raising any above custom costs extra happiness per step (on top of today's decree costs),
  and each raise is remembered as a grievance that only fades slowly. Lowering them is free and remembered as a good lord.
* **The manor court** (the Courthouse): holds court every week, fines income (a little gold a villager), settles grievances (each court day removes one grievance), and is where
  **manumission** happens (free a share of villeins for coin each; free tenants are 10% more productive and pay rent instead of service).
* **Flight**: villeins run away when happiness is low (today's "one leaves a day" becomes villeins first) to a **chartered town** (a village with the market charter) nearby: that
  village gains them as newcomers. A lord can demand their return (a journey; the town's lord decides).
* **After the plague** (plague.rs): labour becomes scarce. For a season after a plague, villeins ask for **commutation** (service to rent) and free tenants for higher wages. A choice:
  grant (happiness up, demesne output down), or impose a **Statute of Labourers** (wages capped, grievances up). Grievances above a threshold plus high taxes and a plague start a
  **peasants' revolt** event: a band of rebels (a raid from inside, tag 0, weak soldiers) that wants its demands met; meeting them ends it without blood.

This ties the manor straight into rules that already exist (happiness, decrees, plague, Courthouse, bakery, pace of workplaces) and makes the lord's position in the realm and in the
village the same question: how much can you take before people resist?

**Phase 3 as built (December 2026): the manor.** The rules are in `crates/game-core/src/manor.rs` (tests in `manor_tests.rs`, fuzzing in `tests/hostile_input.rs`
op 48, a replay case in `tests/replay_sync.rs`); the page side is `web/src/manor.ts` (tests in `web/tests/manor.test.mjs`). `RULES_REVISION` 14, `SYNC_PROTOCOL` 9 (new
peer op `manor`, journey kind 10, realm decrees 6-9). The snapshot gains layout M (`FLWORLDM`, one block appended); layouts A to L still load, with a fresh manor whose custom
is fixed the next day (so a village saved before the manor has nothing above custom). The manor is mixed into the `core` hash part.

* **Villeins and free tenants.** `villein_pm` (per mille, starts at 700). Births and deaths keep the share; manumission, flight and runaways given back move
  it. The page names villagers by a hash of their id and the village (`villeinsAmong`): the number shown as villeins matches the share exactly, and only those
  nearest the line change when it moves. The villager list shows each one's status; events about flight, a revolt, a return and manumission name one of the right status.
* **Week-work (decree 6, demesne 0-3, steps of 25%).** Each step: farms and workshops +8% pace (times the villein share), rent (the tax) −8%, −2 happiness among the villeins
  (times the share). Free tenants: +1% pace for each tenth of the share freed below 70%.
* **Boon-work (decree 8, summer and autumn).** Farms twice as fast for 3 days, −8 happiness (times the share). One a year is custom; a second the same year counts as a
  step above custom.
* **Dues (decree 7, a mask).** Merchet 5 coins a birth and heriot 8 a death (times the villein share), mill and oven fees 0.35 coin a day from every villein for each
  staffed waterwheel or bakery. Happiness −2, −3, −2, −2 (times the share). They go into the tax ledger.
* **Custom.** Fixed on day 10 from what is in force. Every step above it (a demesne step or a due) costs −3 happiness and a grievance every 5 days; raising it adds a grievance at
  once. Grievances cost −2 happiness each (at most −24), at most 30; one fades every 10 days. Bringing the burden below the lowest so far makes a good lord: +3 for 20 days.
* **Manor court (the Courthouse).** Sits every seventh day: fines a coin for every 4 people, settles one grievance. Manumission (decree 9) frees a tenth of the people (at least
  one, at most the villeins) for 12 coins each, once a week.
* **Flight.** The daily leaving for unrest now takes a villein first (a free tenant leaves only when no villeins are left); and with 8 or more grievances a villein runs every
  other day while happiness is below 60. Runaways wait until the page finds a chartered town (the nearest village with the market charter, within 1500): `manor` op 1 records
  where they went; the town's page checks that on its copy of the source and takes them in as newcomers (op 2); a computer town takes them in at once. The lord sends a bailiff
  (journey `JK_RECLAIM` = 10, envoy speed, for at most as many as are in that town). On arrival the town's lord answers in its Manor section: give them back (op 3; the source
  takes them back as villeins with op 4, after checking op 3 on its copy of the town) or keep them (op 5; opinion reason 23 "You kept their runaway villeins", −15 for
  60 days). A computer town gives them back while its relation with the lord is 0 or better.
* **After the plague.** For a season after a plague the labourers ask (choice 9): grant (week-work commuted to rent for good, half the demesne's pace bonus; the free tenants
  get a coin a day for every 5 of them for the season; a good lord), a Statute of Labourers (3 grievances, −4 happiness for the season), or ignore (1 grievance; the timeout).
* **The peasants' revolt.** Grievances 8 or more, high taxes, a plague or its season, at least 15 people: rebels (a fifth of the villeins, at least 4, at most half the people)
  rise inside the village as a battle with tag 0 at half strength, ringed round the hall, with demands (custom restored, normal taxes, commutation, a tenth freed). Choice 10:
  meet them (the demands are applied and the rebels walk off without a blow, through the bribe mechanism; bribes are refused otherwise during a revolt), or fight. Crushed:
  half the grievances go. If the rebels win they plunder the stores.

*Balance (measured by `one_step_above_custom_pays_at_first_and_costs_in_the_long_run`).* Two copies of the same contented village of 30 with a working bakery; one levies
the oven fee the day after the custom was fixed without it. One step above custom gives +16 coins after 5 days (+43 at best); the raise falls behind from day 48 and is −54
after 60, with 7 grievances. The target in section 4 is met. The mill and oven fees were raised from 0.25 to 0.35 to make the short run pay.

*Departures and open issues.*
* Computer villages keep their own manor (it is in every world) but the page does not place *their* runaways in towns: theirs wait.
* Runaways go only to towns that are online or run by the computer; a town that is offline when they set out gets them recorded on the source's side only.
* Free tenants' diligence counts only the share freed below the starting 70%.
* Dues are booked as tax in the ledger, not as a line of their own.
* The demesne is a pace and rent trade, not a separate pool of the lord's farms (the plan's "demesne output goes to the lord's stores" is folded into the pace).

### 3.9 The Church

* The **tithe** to an abbey exists. Add a **bishop**: an abstract power like the Crown (tag `-2`) whose opinion rises with the tithe, chapels and piety charter.
* **Truce of God** (option): no battle may be *started* by a village on its world's Sunday (every seventh day) without the bishop's opinion falling (-20) and honour -5.
* **Excommunication**: a village that makes war without defiance on kin or on a vassal of the bishop can be excommunicated (bishop opinion below -60): its chapels give no
  happiness, and other villages' opinion of it drops -15 while it lasts. Penance (a large gift) lifts it.

### 3.10 The computer villages

ai.rs already plays diplomacy through the same calls. Add:

* An AI that is weaker than a neighbour by a margin **offers homage** to it (one of the PvE villages becomes the player's vassal if the player is strong, or the player's liege if not).
* AI vassals answer summons if their honour and opinion are high, ask for protection when raided, and **defy** when their liege fails them.
* AI lieges summon, grant titles and arbitrate with simple fixed rules.

### 3.11 UI (web/src/main.ts and ui/)

* **The realm view**: a tree of bonds: the Crown at the top, its tenants-in-chief, their vassals, with titles, honour and the state of each bond (obligations met, owed, broken).
* **Village card**: opinion with reasons (3.2), honour, the bond and its terms, kin, what is owed each way, and the actions that are possible now (homage, invite, summon, demand aid,
  arbitrate, defy, forfeit), each with a short line saying what it will cost in honour and opinion **before** you do it.
* **Obligations bar**: under the clock, a small strip with what you owe (a summons due in 3 days, an aid asked) and what you are owed.
* **The manor panel** in the realm/decrees window: villeins and free tenants, the demesne share, dues in force against custom, grievances, the court's next day.
* **Agent tools** (agent.ts): `realm`, `homage`, `summon`, `defy`, `arbitrate`, `enfeoff`, `manor` mirror the commands so the agent tests can drive it.

### 3.12 Determinism, saves and the network

* New state in `World`: `bonds`, `opinions`, `honour`, `crown` (Crown opinion, next summons day, pending demand), `manor` (villein share, demesne share, dues, custom, grievances),
  `fiefs`. All of it hashed (`state_hash`), in the snapshot (new snapshot layout), and validated on load like `Realm::valid`.
* Every new command is checked field by field in web/src/net/validate.ts and fuzzed by `hostile_input` (numbers from a peer are checked before they are used).
* Crown and bishop rolls are hashes of (seed, village, day), never draws from the village's random stream, so old histories replay the same until the rules revision changes.
* Each phase bumps `RULES_REVISION`; the phases that add commands bump `SYNC_PROTOCOL` (older builds are asked to reload, as docs/archive/MULTIPLAYER-BROWSER.md describes).
* Old saves: relations convert to one "old feelings" modifier with the old value (fades as today); every titled village becomes a Crown tenant-in-chief with its title granted; the
  manor starts at today's behaviour (custom = no dues, all farms tenant farms) so nothing changes until the lord chooses to.

---

## 4. Order of work

Each phase is playable on its own and ends with tests (core unit tests in a new `feudal_tests.rs`, replay sync, `npm test`, `test:demo`).

| Phase | What | Why first | Size |
|---|---|---|---|
| **1. Opinion and honour** | 3.2: modifiers with reasons, honour, the breakdown in the UI; defiance (`JK_DEFY`) before war, "war without defiance" penalty; third parties react | Everything else writes into opinion and honour | M |
| **2a. The Crown, without the map** (built, see "Phase 2a as built") | 3.3, 3.4.2–3.4.4: titles granted by the Crown, tribute, summons with service or scutage, aids, the royal progress, Crown opinion, trade by cart with rule-based answers (the Crown is off the map edge at first) | Gives a single player the whole loop of obligation | M |
| **2b. The Royal March** (built, see "Phase 2b as built") | 3.4.6–3.4.7: the map extended to the east, the land bridge, the royal city and castle laid out ring by ring; the Crown becomes a place carts and armies travel to | The overlord must be a place you can see | L |
| **2c. Siege of the Crown** (built, see "Phase 2c as built") | 3.4.5: fast repairs, the siege camp rule, the royal reserve, ring-by-ring assault and waves above the battle cap, ransom or take the crown; the punitive army | The hardest fight in the game; needs battle work and perf checks | L |
| **3. The manor** (built, see "Phase 3 as built") | 3.8: villeins and free tenants, demesne, dues, custom, grievances, manor court, flight, post-plague commutation, peasants' revolt | Deepens the city builder; independent of multiplayer | L |
| **4. Homage between villages** | 3.5: bonds in both worlds, summons as guests, scutage caravans, aids, protection, arbitration, felony and forfeiture; AI vassals and lieges (3.10) | Needs phases 1–2; builds on docs/ALLIES.md stage 1 | L |
| **5. Fiefs and knights** | 3.7: manor sites, manor house / tower house, enfeoffing knights, granting fiefs | Bergfried-style region play; needs phase 4 for grants to players | M |
| **6. Marriage, kin, hostages** | 3.6 | Rounds out the web of bonds | S |
| **7. The Church** | 3.9 | Optional flavour with teeth | S |
| **8. Claiming the crown** | 3.3 King | End game for a big multiplayer world | M |

### Phase 4–8 implementation on this branch

* The Feudal realm in the town hall lists known villages, titles, honour, bonds, obligations and the bishop. The clock marks open obligations. The agent bridge exposes
  `realm`, `homage`, `summon`, `arbitrate` and `enfeoff`.
* Homage offers, acknowledgements, summons and settlements use a travelling dispatch ledger. The page reads arrived dispatches from its copy of the other village and
  signs its own receipt. Heralds and coin carts use the world map. Coin carts occupy caravan capacity and can be robbed. Service uses guest armies. A signed restart escheats a vassal’s grant. Temporary disconnections leave the grant in place.
* Cleared camps are eligible manor sites. A Manor House loans a worker for grain, a Tower House watches the surrounding camps, and a knight's fee supplies a knight and
  four retainers. A vassal can receive a fief from its lord. A force of at least 15 can contest an enemy's fief at the site, and a garrison of that size holds it.
* Marriage consent uses an exchange of heralds. A married house can send a gold dowry, and a peace can be backed by pledged soldiers. Kin and fellow vassals share a peace.
* The bishop reacts to abbey tithes, chapels, the piety charter and Sunday hostilities. Vassals with a piety charter can do homage to the bishop. Excommunication removes chapel happiness and lowers other villages' opinions until penance.
  A vassal can choose whether the Crown's claims take precedence over a local lord's summons during rebellion.
* A multiplayer Duke can choose the crown after winning the existing royal siege with three vassals, including two Counts. After the keep falls, the claimant must defeat two loyalist counterattacks. Single-player siege outcomes follow the existing rules.
* State uses snapshot layout N, rules revision 19 and sync protocol 14. Layouts through M still load without feudal bonds or holdings. Recent defiance, war and marriage arrivals now use the same signed receipt path as homage dispatches.

### Balance targets

* A Baron who answers every Crown summons with soldiers should lose about as much as one week's wages a season; scutage should cost a bit more than serving, so serving is the
  thrifty choice and scutage the convenient one.
* A knight's fee (enfeoffed manor) should be worth about 70% of the manor's income in soldiers' wages saved, so coin stays tempting.
* Raising dues one step above custom should gain more than it costs in the short run and lose in the long run (grievances, flight).
* Breaking an oath must never be the efficient play by default: the honour loss should cost more in prices and offers over 30 days than the oath saved.

---

## 5. Bergfried: castle building and terrain, what is relevant

*Bergfried* is a medieval castle builder by solo developer Jonas Quidsinski (Quid Pro Games), announced on 7 June 2026. What is known from its Steam page, press release, devlogs and
player discussion:

* **Organic building on an irregular grid** that follows the terrain (hills, cliffs, ridges), with the option of geometric layouts.
* **The keep is the heart** of the castle (an earlier version made the palas, then holding the bailey, the win condition).
* **Towers, gatehouses, troops on the ramparts**; enemies set up **siege camps**.
* **Regions** on the map, each developed with a **Manor House** (economy) or a **Tower House** (defence); a devlog on painting the map.
* **Group-based combat** "like Total War, on a smaller scale", with a **tactical pause**; archers, crossbowmen, spearmen, men-at-arms, knights.
* **Events**: market day, tournaments, the **king's visit**.
* A **free building** mode.
* Players asked for less **terrain flattening** and noticed **long retaining walls** on hills and cliffs.

Sources: [Bergfried on Steam](https://store.steampowered.com/app/3247960/Bergfried/), [press release (gamespress)](https://www.gamespress.com/), the Steam devlog
"Combat Groups and Painting the Map", [Crosspad Gaming preview](https://crosspadgaming.com/), Steam community discussions. Castle terms:
[Bergfried (Wikipedia)](https://Www.Wikipedia.org/wiki/Bergfried), [Shield wall (castle) (Wikipedia)](https://en.Wikipedia.com/wiki/Shield_wall_(castle)),
[Zwinger (Wikipedia)](https://Www.wikipedia.org/wiki/Zwinger), [Marksburg model (deutsche-burgen.org)](https://deutsche-burgen.org/modelle/marksburg/marksburg_bau_en.htm),
[Hohennagold Castle (neck ditch)](https://vectree.io/c/hohennagold-castle), [Keep (Wikipedia)](https://www.Wikipedia.org/wiki/Keep).

### 5.1 What we already have (no need to copy)

Walls with ramparts and wall walks that give range, towers with crossbows and guns, gates, drawbridges, moats that fill with water, the walled Castle compound with barbican and inner
gate, siege towers, ladders and sapping, companies that fight as blocks (our "combat groups"), crossbowmen and knights, level-ground and raise/lower tools, painting the ground,
the noble's visit with a feast. Bergfried has nothing on economy, trade, multiplayer or diplomacy at our depth.

### 5.2 Upgrades worth taking (best value first)

0. **Building that feels natural and fast** (the owner's main point about Bergfried). Bergfried's line tool shows the **connected outline of the building** while you draw, not a box
   per piece, and the same goes for stairs and towers in free building. **Done for the wall pen** (December 2026): walls and fences show a see-through run joined piece to piece,
   as tall and thick as what will stand and stepping with the ground; moats and rivers show the band they cut; green can be laid, red cannot (tools/assets/src/render/pen.ts).
   **The rest is done too** (December 2026):
   * towers and gates dropped onto a wall run **snap onto it**: they take the place of the wall piece nearest the pointer (pulled down, then the new building placed where it
     stood, turned along the run; main.ts `wallSnap`), and a see-through wall shows the runs closing up to the tower's face or the gate's pillars. A tower standing in the line
     of a wall is now a node of the run in the core (wallnet.rs: a tower joins wall and gate pieces within `TOWER_REACH` 7.2, never another tower; RULES_REVISION 11) and in the
     drawn wall (wallgraph.ts, walls.ts), so the wall really closes up to it and nobody slips past. Such a tower is drawn as its top alone (platform or walkway, parapet and roof at their usual heights; buildings.ts `tower` with `inWall`) on a solid block of the wall it joins (the highest tier's masonry, a little wider than the wall, up to the platform floor `TOWER_FLOOR`; walls.ts, wallgraph.ts `wallTowers`), so it keeps its height and rises above the wall; posted archers stand on the platform as before. A tower standing alone keeps its old look. Render only: the core's tower rules are unchanged. The check is the build's own: `World.can_place_replacing` answers what
     `place` would say right after the demolition (the ground without the piece's heap, its refund in the stores);
   * the wall designer's stairs brush shows a ghost of the flight on the piece under the pointer (and along a drag) on the village side, green or red, from the same step
     geometry the wall draws (walls.ts `stairGhost`, STEP_RUN, the landing at the wall walk);
   * houses, farms and gardens drawn with the pen show a see-through footprint box per building (the size of the single ghost model's bounding box, turned by the piece's
     heading) instead of posts;
   * the pen's preview is the batch's answer: `World.place_batch_check` checks each piece with the pieces before it in the stroke standing and paid for (one too close to an
     earlier piece is red, so are those the stores run out before). What it does not foresee: the ground an earlier piece of the stroke heaps up or levels (a later piece's slope
     check sees the ground as it is now). The preview is rebuilt only when the stroke's pieces change.
   * Still open for item 7: a tower cannot stand on the piece right beside a gate (the gate's footprint and the tower's overlap at the wall's spacing of 6), so a gatehouse with
     two flanking towers needs a placement rule of its own (a tower beside a gate allowed closer, or a gatehouse option on the gate).

1. **High ground matters in battle.** Today only the wall walk gives height (battle.rs: `elev`, `WALL_HEIGHT_RANGE`); the natural ground does not. Add: archers and crossbowmen
   shooting downhill reach further (+range per unit of height difference, capped), soldiers fighting uphill deal less damage, and marching uphill is slower (the march already reads
   height for roads; members and battle movement do not). This makes a castle on a hill worth building, which is the whole point of a *Höhenburg*. Deterministic, cheap: one
   `height_at` per shooter per target choice. **Phase A.**
2. **Walls that follow the slope instead of flattening it.** Bergfried's players complained about flattening and long retaining walls. Our walls stand on pieces that are joined into
   runs (wallnet.rs); let a run **step** with the ground (each segment keeps its own base height, the wall walk steps up or down; soldiers on the walk follow the steps) instead of
   asking the player to level the hill first. Placement already rejects steep ground (`max_slope`, lib.rs); relax it for walls with stepping. **Phase A.**
   **Checked (December 2026): this already holds, no rule change was needed.** The wall's `max_slope` is 2.4 (fence 2.6, gate 2.2: rise over the piece's width, about 67
   degrees), so walls are not refused on moderate or even steep slopes. Each piece stands level on the highest of its five samples and heaps earth under its low side
   (`placement_height`, the wall pad in `height_layers`), the drawn run (walls.ts `segment`) puts its top at the wall's height above the ground at every metre, and the wall walk
   is measured from each piece's own ground (battle.rs `wall_walk_height`), so a run steps down a hill piece by piece. The pen's ghost steps the same way. A core test pins it
   (wallsnap_tests.rs: a run laid across a hillside of 1.5 to 4 per 6 units is accepted, its pieces stand at their own heights and the run is unbroken).
3. **The keep as the last refuge and the win condition of a siege.** We have a `KEEP` building. Make it the **Bergfried**: when the outer walls fall, defenders fall back to the
   keep; the raid is only won when the keep is taken (or the time runs out). Today a raid ends when the field is won. Gives the inner castle meaning and ties into the feudal plan
   (holding the keep = holding the fief). **Phase B.**
4. **Shield wall (Schildmauer).** A wall option: thicker, taller, much more hit points, only on the side facing the main approach (the side of the castle where the ground is level
   or higher). Natural for spur castles on a ridge. A new tier/option of WALL, not a new building. **Phase B.**
5. **Neck ditch (Halsgraben) and dry ditches.** A moat piece that is **not filled** with water (a dry ditch) cut across a ridge: stops siege towers and rams like a moat, but can be
   crossed by infantry slowly and gives the defenders on the wall above a height bonus (item 1). We already have LOWER and MOAT; a dry-ditch option on MOAT is small. **Phase B.**
6. **Zwinger (outer ward).** A lower outer wall in front of the main curtain, with the space between as a killing ground. We already allow two wall rings; make it a recognised
   pattern: towers and walls in the inner ring get +range over an outer ring within N units (they shoot over it), and attackers between the two rings take a morale penalty.
   On a hillside the Zwinger wall doubles as a retaining wall (the stepping from item 2 makes this visible). **Phase B.**
7. **Gatehouse with flanking towers.** A gate that snaps two towers on its sides (already on our ROADMAP "Wall editor improvements"). The towers protect the gate (attackers at the
   gate are shot from both sides). **Phase B.** *Started (December 2026):* towers and gates dropped onto a wall run snap onto it and the wall closes up to them (item 0); a
   tower in the line of a wall is part of the run in the core. Not yet: a tower right beside a gate (refused today, the footprints overlap) and the protection bonus.
8. **Regions with a Manor House or a Tower House.** Exactly the fiefs in 3.7: take it as phase 5 of the feudal plan.
9. **Tournaments and market day.** Events that fit the feudal plan: a **tournament** (a decision; costs coin, gives renown, knights gain experience, vassals' opinion rises if they are
   invited, a chance for the hero to be wounded) and a **market day** (a weekly decree: the market sells at better prices and draws newcomers, villeins lose a work day). **Phase C.**
10. **Tactical pause.** We have pause for the whole game but not a battle-only "pause and give orders" with companies; worth checking how the single player battle UI handles it now.
    For multiplayer it cannot stop the world; a slow-motion order mode for single player only. **Phase C, single player only.**
11. **Enemy siege camps.** Our raids form up and attack. A raid that **camps** before the walls (tents, a camp you can sally out to burn, and a siege that waits for engines) fits big
    raids and the Warlord. **Phase C.**

### 5.3 What not to take

* A free-building "decorative" mode separate from the game: our dev panel's level tool and the test hall cover it.
* Removing the economy for a pure castle sandbox: our strength is the whole village.

---

## 6. Open questions for the owner

1. *(Answered)* The Crown is a real kingdom far to the east that does not grow, demands and trades, can punish with an army and can be defeated with difficulty. Garrison: 2000+, in waves, with weighted soldiers and not all drawn (3.4.7).
2. *(Answered)* Licence to crenellate: in. It can be bought or traded (3.4.2).
3. *(Answered: the middle way)* The rules run on a share of villeins, and the villager view shows a status (villein or free) on the villagers you click, kept consistent with the share; events name them ("Wat the miller ran away to the town"). See 3.8.
4. Claiming the crown (phase 8): wanted at all?
