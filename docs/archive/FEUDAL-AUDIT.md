# Feudal implementation audit

This audit covers [the feudal plan](../FEUDAL-PLAN.md) and the five-day tutorial in [PR #166](https://github.com/TijsDeBelie/flanders/pull/166). Phase numbers refer to the order of work in the plan.

## Coverage against the plan

| Area | Implemented | Gaps and departures |
|---|---|---|
| 1. Opinion, honour and rank | Reasoned opinions, decay, honour, defiance, lawful war, old opinion migration, and rank eligibility from renown. The Crown and lieges can grant ranks above Lord. | A new village starts at Lord. The neighbour and shared-enemy opinion reasons are absent. A third-party human village sees the aggressor's public honour. Third-party computer villages hear a separate treachery modifier. The lawful-war waiting period is one day after defiance, as recorded in the phase notes. |
| 2a. Crown obligations and trade | Tribute and carts, service and scutage, aids, royal progress, rank grants, market and licence to crenellate. Crown demands can be deferred by other decisions. | The original design also calls for royal marriage and Crown arbitration. Charters follow title eligibility and the village's existing charter choices. |
| 2b–2c. Royal March and siege | Extended map, bridge and city, tiered fortifications, battle waves, siege repairs, punitive army, ransom and a crown outcome. | The physical city is local to each player. Some fortifications use a scripted royal layout. The list of field armies ordered to assault the city is held in the page, so an en-route army can lose its assault order on reload even when its movement is restored. |
| 3. The manor | Tenant status, demesne, customs and dues, court, manumission, grievances, flight, post-plague bargaining and revolt. Core tests cover these systems and their snapshot state. | The short- and long-run balance of raising dues still needs campaign measurements. |
| 4. Homage and AI | Two signed local records, heralds, guest armies, scutage and aid carts, protection, relief, consent, arbitration, defiance, felony, forfeiture and grant escheat after a verified restart. Human players can summon and arbitrate. AI neighbours can offer and accept homage, answer summons, seek and send protection, grant ranks and defy. | The service allowance is charged on arrival for the requested period. Castle-guard uses guests near a tower. Relief is a flat amount per title level. Rejected over-limit demands can be detected by the recipient, but there is no automatic sender-side honour penalty for an attempted invalid demand. Felony does not broadcast the specified condemnation to all fellow vassals. Permanent abandonment without a signed restart and automated AI arbitration are missing. AI feudal dealings are centred on the local player. |
| 5. Fiefs and knights | Cleared camps can become manor or tower houses. Manors pay grain, towers watch the area, and a knight's fee supplies a knight and four retainers. Player grants, reclamation and capture are supported. | Sites reuse cleared camps, yield grain only, and use fixed proximity and force thresholds for watching and capture. A knight's fee supplies troops once. There is no separate per-summons knight retinue or realm-wide land registry. |
| 6. Marriage, kinship and hostages | Marriage brings a two-sided relationship and indirect kinship. A vassal can request consent, a married house can send a gold dowry, and a peace can hold soldier hostages. | Dowry is a separate transfer rather than an agreed marriage term. The consent dispatch does not name a prospective spouse. Kinship is used for opinion and peace. The full kin-only military aid and honour loop and hero hostages are missing. |
| 7. The Church | Bishop and homage to the bishop, tithe, piety, Sunday hostilities, excommunication and penance. | Verify the balance of overlapping religious and feudal obligations through a longer campaign. |
| 8. Claiming the crown | A Duke with three vassals, including two Counts, can pursue a claim after taking the city and must survive two loyalist counterattacks. Players can see the claimant through replayed village state. | City ownership is not globally adjudicated. Multiple qualifying worlds can independently establish kingship and collect royal income. The UI chooses a single displayed holder, and that display does not impose shared succession or resolve competing claims. |
| Interface and onboarding | Crown, realm and manor panels, diplomacy actions, agents, five staged tutorial days, a Gameplay override, and a searchable medieval glossary. | The clock strip shows an obligation count. Bilateral amounts and deadlines are not always exposed there. |
| Saves and sync | Layout N stores feudal state, with migration paths for earlier village layouts. Signed dispatch receipts, field validation and state hashes support deterministic village replay. The audit changes use rules revision 19 and sync protocol 14. | The separate royal checkpoint is version-bound. The audit covers same-version save paths and deterministic replay. It does not certify competing live multiplayer coronations, low-end rendering performance or the seasonal balance targets. |

## Bugs corrected in the audit

* Defiance, war and marriage news lives in a bounded dispatch ledger, so a recipient can read recent arrivals from the sender's history after reconnecting. Receipt IDs protect against duplicate delivery. This replaces the live notice for those events.
* The host consumes the summons once enough guests arrive. Late scutage or a refusal cannot also settle the same summons. Scutage carts at maximum distance can now reload, and computer guest armies can return to their own village after their service.
* A Tower House retains its kind when granted to a vassal. A grantor's record of a granted fief cannot be raided separately from the holder's copy.
* A pending punitive army waits for its battle to start. Every royal assault can trigger the Sunday penalty, subject to the existing daily limit. The player's army waits outside the city during a separate local battle, and the captive-king decision can reopen from a same-version checkpoint.
* The regular royal tick uses scalar queries for ownership and siege state. The page checks rival monarchs every ten ticks. Camp watch checks reuse the list of neutral sites already fetched for that update.

## Castle-building proposals in section 5

The wall pen previews connected runs. Towers and gates snap onto runs, walls step with terrain, and high ground affects combat. The royal castle has fixed examples of a dry ditch, layered walls and twin towers. The broader building and siege roadmap still includes a regular keep fallback and siege objective, shield-wall and dry-ditch building options, Zwinger combat rules, a player-built flanking gatehouse, tournaments and market days, tactical pause or slow motion, and enemy siege camps.

## Performance checks

The native release benches on the audit machine gave these results with the other local tests paused during measurement.

| Workload | PR baseline | After the fixes |
|---|---:|---:|
| Busy village with 204 buildings, calm tick | 0.055 ms | 0.056 ms |
| Busy village, battle tick | 3.105 ms | 3.155 ms |
| Royal wave with 250 royal bodies and 293 attackers, mean tick | 13.56 ms | 12.95 ms |
| Royal wave, worst of 40 measured ticks | 28.40 ms | 24.12 ms |

The royal wave ended with the same state hash in both runs. The existing 60 ms stress assertion passed in isolation and failed while several builds and test suites shared the two available CPUs. A separate Node/Wasm microbenchmark on a 1,780-building royal city measured the full status call in tens of microseconds and the scalar holder query below a tenth of a microsecond. These timings cover core simulation and the queried Wasm functions. Rendering and large live rooms still need their own measurements.

## Test results

The audit revision passed the native suite (596 unit tests, 10 ignored), 12 replay tests, two hostile-input tests, 529 web tests, and 94 Wasm demo tests. The following Crown editor revision also passed its Royal March suite (10 tests, three ignored), including checks that a draft changes the real castle and its siege anchors. The production web build and TypeScript checks passed. The review still leaves the design gaps in the coverage table open.
