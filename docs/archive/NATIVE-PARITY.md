# Native game: parity with the browser

The browser game (`web/`) is the reference. The native game (`crates/flanders-bevy`) must have the same screens, menus, options and keys,
styled the same way. It may add things (graphics presets, updates, iroh multiplayer); it drops only what no longer applies to a desktop game.
Checked against the browser on 2026-12-24. `[x]` done natively, `[ ]` missing, `[~]` partly there.

The [prerelease audit and implementation checklist](NATIVE-PARITY-AUDIT.md) records the current parity work.

## Look

- [x] Fonts: IM Fell English (SC) for titles, Alegreya Sans for the interface (`ui_fonts.rs`).
- [x] Colours: the browser's wood, paper, ink and gold (`style.css` `:root` → `construction.rs` constants).
- [ ] One shared style module for both: panel, sheet (paper dialog), pill, tab, chip, card, primary and danger buttons, pressed state.
- [x] Vignette at the screen edges (Bevy's `Vignette` post-process in the browser's warm brown).

## Layout

| Browser | Native now | To do |
|---|---|---|
| Top bar: brand with day, season and clock, feudal dues, treasury, vitals (villagers, soldiers, sick, happiness, workforce), speed, Home, battle bell, Online, Help, Settings | Done (`topbar.rs`): brand with day, season and clock (its note tells what winter will ask) and the feudal obligations; treasury with one pill for all food, a daily rate and a note per store (who makes it, who uses it, why a building is idle); vitals with workforce; speed, Home, Play together with the number of players, Settings; ? help. The battle notice folds with Hide and Show in place of the bell | — |
| Right-hand ledger with tabs Build, Military, Village, Stock, Selected; H hides it | Done: one ledger, open beside the game, tabs Build, Military, Village, Stock, Realm, › folds it, ‹ brings it back; Embassy from the Village pane and P | — |
| Minimap card "REALM", click to travel, N hides; Map / Reach / Deposits buttons | Done: REALM card, click the caption to fold it, Map / Reach / Deposits buttons; N folds it | — |
| Full-screen world map (M) | Done: the village map large, click to travel, Esc closes; the realm map beside it, with every settlement, armies and deposits | — |
| Goals card, collapsible | Done: header folds it, O too | |
| Toasts and chronicle | One short line at a time beside the ledger, a bell in the top bar with the latest tidings and what the village asks (`bell.rs`), and the whole chronicle in the Village pane | Quieter |
| Right-click context menu | Done for buildings, ruins, armies (halt, home, split, merge, enter the place), open land (march each army here) and a neighbour's village | — |
| Tooltips on everything | Notes on the top bar, map buttons, battle orders and the main building actions (`tooltip.rs`) | Notes on the remaining buttons |
| Village border, a gold line on the ground | Done (`map_layers.rs`) | — |

## Panels

### Build
- [x] Categories, search, cards with costs, R rotates, Esc cancels, line strokes.
- [x] Ground tools (`ground_tools.rs`, `paint_map.rs`): levelling to a chosen height with a preview of the new ground, planting groves, and painting the ground (paths and areas) with their brushes, areas and prices.
- [x] Placement ghost: see-through building, ground ring green or red, rings on what is in the way, reason beside the pointer; brush reach ring. A gate or tower shows the wall that closes up to it, and rings lie on water and bridge decks.
- [x] The pen: Line, Path, Rectangle, Square, Circle, Ellipse, Triangle, Hexagon, Octagon for walls, fences, moats, rivers and rows of houses, farms and gardens, with every piece previewed green or red: the wall with its stakes, the fence, the ditch with its water, the row of houses (`stroke_ghost.rs`), and the price of what can be laid.
- [x] Number keys 1 … 9 and their badges on the cards.
- [x] "/" focuses the search; result count; empty state with "Search all categories"; words match the starts of words, inside the chosen category, as in the browser.

### Military (browser `pane-army`)
- [x] Training, and what each field army is doing (marching at the pace of its riders, felling trees, waiting for materials and so on).
- [x] Armies on the map (`field.rs`, `field_art.rs`, `field_pointer.rs`, the browser's `field.ts` and `armycamp.ts`): tents and fires in camp, the marching column with its banner, the dotted route and its destination flag, click and double-click to select, a note under the pointer, the route shown before the order is given.
- [x] Stats row with veterans, troops in training and away; field armies listed with their troops (click to select), Tab selects the next army.
- [x] Allow automatic bridge shortcuts (toggle).
- [x] Muster box: per troop counts (−5 − + +5), Muster, Everyone (F).
- [x] Army studies at the Library with their locks and costs (Study buttons in the Military pane), the Library's own Selected page (village and army studies), Open the Library button.
- [x] Split in two, split off chosen counts per kind (the split box in the Military pane), split by pace (T), merge with the nearest (J; marches over and joins when far).
- [x] Wild places: send an army in (native since f7c13ad).
- [x] Join-up orders: an army sent to merge from afar marches over and joins when it gets there (follows twice at most).

### Village (browser `pane-village`)
- [x] Steward status: stores and risks, Food supply / Winter supplies / Workers / Visit market / Find a ruin buttons. Resume village while paused. While away (window in the background, or two minutes untouched) the village waits or the steward minds it for up to a day, stopping for trouble; a report on return, the clock held until resumed.
- [x] Stats: villagers, housing, sick, workforce, buildings, border radius.
- [x] Winter sheet; Workers sheet with totals, Auto-assign all, the filters (All, Problems, Understaffed, Paused, Set by hand) and orders (By kind, Most short, Most workers), Auto / Pause all per kind, and every workplace with −, +, Auto, its workers and what it is doing; its name looks at it on the map. Missing: per-row sliders (− and + instead).
- [x] Health and death care, housing and storage bars.
- [x] Your flag (designer, flown on the buildings), Neighbours, Chronicle.

### Stock (browser `pane-stock`)
- [x] Where it comes from, where it goes (flows per resource): folding sheet in the Stock pane; click a resource row to pick it.
- [x] Stock reserves (grain, firewood): folding sheet with −50/−10/+10/+50.
- [x] Resource table with steady per-day rates, production chains.
- [x] Market (buy with gold): the stalls in a selected market's pane, +10 / +50 / All, emergency tools, restock time, as `marketHtml`.

### Selected (browser `pane-sel`)
- [~] Native building card: tier name as in the browser (Hut, Cottage, …), Upgrade, Repair, Demolish (asks first, says the refund) as paper sheet buttons, market stalls, workers, field mode, gate.
- [x] Villagers: up to 260 articulated walkers from the residents and staff (`villagers.rs`, `figure.rs`), on the core's walking routes, faster on better roads; hand carts of goods to the storehouse, one or two workers at work at every staffed building, a bucket brigade to fires, indoors during battles, builders' crews at damaged buildings, ruins and the paving front of roads. hunters out after game on their shift (stalk, aim, shoot an arrow, carry the kill back). Named villagers (the browser's names and specialists), listed in the Village pane's Villagers sheet with Follow (the camera goes with them; moving it stops). The population pill opens it. Search by name or workplace.
- [x] Effects (`effects.rs`, the browser's `fx.ts`): flames, a leaning column of smoke and sparks from every fire, flickering light from the nearest, dust where stones land, trails behind stones and fire arrows, water and steam from the bucket brigade. Chimney smoke from working buildings (the model export marks each chimney with a `smoke` node). Slam and collapse dust, the warlord's horn ring, sparks where bolts strike, blood specks where blows land, embers off an enraged boss.
- [x] Travellers (`travellers.rs`, the browser's `journey.ts` and `travellers.ts`): every journey between villages walks the chained road as its procession (caravans of carts, couriers, peace and alliance parties, envoys, the wedding carriage, heralds of war and defiance, the Crown's summons and punitive army, bailiffs), robbers round a waylaid caravan, a caption over each; the `road` start panel shows one of every kind.
- [x] New players' guide in 21 steps and a lesson a day (`tutorial.rs`).
- [x] Morning mist over the low ground and the water (`mist.rs`).
- [x] Birds (`birds.rs`, the browser's `birds.ts`): flocks crossing the sky round the camera by day in a loose V, dark over land and gulls over water, beating their wings and gliding; they roost at night.
- [x] Animals (`wildlife.rs`, the browser's `wildlife.ts` and `animalmodels.ts`): deer, boar, rabbits and wolves in the woods round the village (wolves hunt the smaller game), sheep, cows, chickens and pigs about farms, houses, pastures and sties; grazing, wandering, fleeing people, walking, trotting and galloping with their own strides.
- [x] Soldiers: foot soldiers, archers, crossbowmen, militia and knights on horses are the same articulated figures (walking, striking in battle) in the village's gold or the attackers' red; catapults and rams keep their models.
- [x] Figure surfaces: a woven cloth texture on Low and Medium; on High and Ultra Poly Haven's linen, wool, leather and iron (`figure-*` sets of `tools/assets/bevy-textures.mjs`) with normal and roughness maps.
- [x] Ruins: charred rubble where buildings stood (merged per material, as the browser's), click to select, the ruin's page with Rebuild and its cost.
- [x] Full details as `updateSelection`: category and tier eyebrow, tier name, description, condition bar (red when low or burning), garrison (+, −, Fill, Empty), gate doors, field soil and modes, smokehouse, workers (−, +, Auto, Pause, Same for all), status and production cycle bar, residents, road warning, Repair and Upgrade sections with costs (short resources in red), Demolish with the refund.
- [x] Rally point for barracks and castle, crossbowmen on walls, wall tools, the roads panel, the drawbridge with its state, the forester's zones and the embassy. The manor, bishop and fiefs are on the Realm pane.
- [x] The barracks' lord: "A lord to lead you" (150 coins), then the lord's name, level and experience.
- [x] Selected page: production per day now and at the next tier (with the work pace), "After the upgrade" gains, and the design options (or Upgrades) with their price, tier lock and what blocks them.
- [x] Upgrades (`upgrades.rs`): one sheet with a picture of the next tier, its price, what is missing and what blocks it.
- [x] The manor (`manor_page.rs`, the browser's `manorHtml`): villeins and free tenants, the custom, the demesne in four steps, the dues, boon-work, the court, grievances, the revolt's demands, and a bailiff for each town with runaways.
- [x] The Crown (`crown_page.rs`): the king's opinion and every reason for it, the tribute with its due date, titles, warnings, soldiers on his campaign and what needs a licence.
- [x] The king's market (`crown_market.rs`): his prices and quotas, and carts sold for gold, for goods or for the licence.
- [x] Wild places (`wild.rs`, `wild_page.rs`): the places as models on the map, and their page.
- [x] Town hall: the realm (decrees, title, charters, focus, pay), as in `realmHtml()` (the manor and crown cards are on the Realm pane).

- [x] Moving parts (`moving_parts.rs`, `tools/assets/bevy-reference.ts` names them): mill wheels and sails turn, slowly when nobody works there; castle doors shut while there is a battle; boats at a jetty rock. Mill races, jetties, boats and piles fit the height of the water and the ground at their place, also in the placement ghost.
- [x] Dust and a short shake of the camera when a building goes up, is upgraded or is pulled down (`landing.rs`), the heavier the building the harder.
- [x] The name over the villager you follow (`follow_label.rs`).
- [x] Bridges are one textured shape each for wood and stone, with those an army has built or is building (`scene.rs` `spans`). A soldiers' bridge lies above the water of its own river; both games used to start from the height of the sea, so a half-built one over a high river was under water.
- [x] Sounds: the warhorn when a raid is seen and when a warlord leads the attack, a slam, a soft tick on buttons, and a building's own weight when it is placed.

## Dialogs and screens

- [x] The title screen (`title.rs`): a moving painting with the ways into a game (continue, new game, load, play together), your name, the graphics quality and the settings. No village is loaded behind it; a choice shows the loading screen, and the cover lifts once the village is complete (`opening.rs`). `--skip-start-screen` starts on the loading screen; `--title-script` goes through the pages and photographs them.
- [x] What the browser's intro sheet offers: Your name (kept in the native settings, shown over your town hall by `hall_label.rs`), Single player, Play together, Settings and controls, version. The World list is a list of saved villages natively. The Esc menu goes back to the title.
- [x] Title over the town hall: your name and the hall's tier name, once the camera draws back.
- [~] Flag designer in the Village tab ("Your flag": pattern, emblem, three colours, roof tiles, random), recorded as the village's style and flown on the buildings' flag poles. The clay roofs take the chosen tile colour. The other cities' flags are on the Embassy, the same ones as in the browser. Missing: on the start screen.
- [~] Settings with tabs Display, Sound, Gameplay, Controls, Data & network, About, Testing tools (native screen with Display, Sound, Gameplay, Controls, Data & updates, Testing tools, About; keys can be changed, backups exported and imported; Display has the World switches: trees, smoke, villagers, googly eyes, miniature. Horses keep their own eyes):
  - Display: full screen, interface size, graphics preset (native extra), the browser's display options (`settingsui.ts`).
  - Sound: master volume slider, sound on/off, mute in the background.
  - Gameplay: when you step away (pause or let the steward work).
  - Controls: key table with rebinding, reset keys.
  - Data & network: backup export and import (native import exists), world and storage.
  - About: release notes (`release_notes.rs` reads the browser's own `releasenotes.ts`), version, updates (native extra).
  - [~] Testing tools: fill stores, villagers, plague, soldiers, the showcase village (`showcase.rs`, with every villager and soldier lined up before the gate; native extra: the figures lineup), level ground at height 5, fires, terrain, raids. The model village, the building lineup and the test hall window are there too. Missing: a height field for levelling, a full reset of all villages at once, adding to one chosen store.
- [x] Help (F1 or ?): "Your first five days" lessons and the medieval dictionary with search, as in the browser. Medieval words in the pages, letters and the guide are underlined (`terms.rs`): pointing at one says what it means, a click opens the dictionary there, and the entries point to each other. The words come from `crates/flanders-bevy/texts/realm-glossary.json`, which both games read.
- [~] Confirm dialog in the browser's style (Esc / Cancel / beside the sheet: no; Enter: yes): used for Demolish; to follow for the other destructive actions as they come over.
- [x] Play together (native iroh panel replaces the browser's shared-world dialog: invite instead of link).
- [x] Restart dialog (Settings > Data & updates > Start again): blockers, what is lost and what stays, `World::restart` on the same ground, the old village kept once and brought back. (No typed confirmation phrase: the paper confirm sheet asks instead.)
- [x] Command screen during a battle (K): both sides' strength, each troop type's men, health and morale, fleeing and rallied, and our companies (click to select, Shift adds).
- [x] The battle on the field (`battle_view.rs`): siege works, the boss, health bars, order pins and army plates; the notice with both sides' numbers, the clock, the raid's objective and its buttons, also for your own attack on a neighbour, with Retreat (`raid_alert.rs`).
- [x] The fight itself (`fight.rs`, one drawing for the player's village and every other place): blows, flinches, falls and rallies, comrades beside a soldier who stands for several, rafts and boats on the water, catapults that wind and throw, rams that swing. Soldiers who run from the field leave no body.
- [x] Ladders, crossings, siege towers, sapping sheds and rafts are of boards and beams with the wood texture and hides (`joinery.rs`).
- [x] Companies (`companies.rs`, the browser's companyui.ts): select by clicking a soldier, a plate, a kind in the bar or a command-screen row; right-click marches (or attacks the enemy company clicked), right-drag forms a line with the places shown; the bar's Hold (L), Attack, Fall back, Hold fire (O), Double rank (U), Aggressive, Defensive, Clear; a plate over every company, goal labels and routes for the selected. A dragged rectangle selects several (`selection_box.rs`). The orders for troop groups are buttons with notes, beside their keys.
- [~] Performance monitor (F3, `perf.rs`): frame-time graph, fps and 1% low, percentiles, scene counts, a saved report; the corner counter coloured as in the browser. Missing: the automatic cost profiler.
- [x] Photo mode (F9, `photo.rs`): the interface hidden, a bar with the light of any hour, the miniature blur, Save picture (to Pictures) and Back to the game.

## Keys

A key can be changed in Settings > Controls. The native game reads the place of a key on the keyboard, so W A S D is Z Q S D on an AZERTY keyboard without a setting.

| Action | Browser | Native |
|---|---|---|
| Move the camera | W A S D, Z Q, arrows; Shift faster | W A S D (by place), arrows; Shift faster |
| Turn | X, E, Home, End | Q or X, E, Home, End |
| Tilt | Page Up / Down | Page Up / Down |
| Zoom | + − and the wheel | + − and the wheel, towards the pointer |
| Move by the ground | Drag | Middle button, or Shift and drag |
| Rotate building / search buildings / choose a building | R / `/` / 1 … 9 | R / `/` / 1 … 9 |
| Pen: finish / undo a corner | Enter / Backspace | Enter / Backspace |
| Cancel / pause | Esc / Space | Esc / Space (full stop steps one tick while paused) |
| Deposits / coverage / help | V / C / F1 | V / C / F1 |
| Next army / halt / home / merge / split by pace | Tab / G / B / J / T | Tab / G / B / J / T with an army selected; without one, G is the Realm pane and B the Build pane |
| Battle, with companies selected: hold / hold fire / double rank | L / O / U | L / O / U; without a selection H, J, V and L order whole troop groups |
| Side panel / full map / minimap | H / M / N | H / M / N |
| Command screen | K | K |
| Full screen / photo / performance | F11 / F9 / F3 | F11 / F9 / F3 |

Native extras: I tidings, P Embassy, O goals, F10 graphics, Shift+F11 sound off or on, Alt+`[` and Alt+`]` volume, Ctrl+S save.

## One world

The two computer neighbours and the royal city stand in the player's own world, at their real places, as in the browser. The camera flies there; no second window is needed.

- [x] Land (`land.rs`): the ground, water, trees and grass of the other settlements join the player's own.
- [x] Buildings, walls, roads, flags and names of the neighbours and the royal city, built and upgraded as they grow (`lands.rs`).
- [x] Their people, guards, armies, siege works and shots (`lands_people.rs`). Their farm animals, crops, lamps, fires, ruins, harbours and roadside things too, for the villages near the camera. Pointing at one of their buildings or armies says whose it is. Not yet there: moving town gate doors.
- [x] The king's road goes through the gates and the city walls are closed (`royal.rs`, `royal_tests.rs`): both games.
- [x] An arrow to raiders out of sight, with a camera that follows them (`foe_arrow.rs`).
- [x] Beside the roads (`roadside.rs`): trees, hedges, flower beds, benches, lanterns and stalls, at the browser's own places, and the paid road designs. Portals of mountain tunnels (`tunnels.rs`).
- [x] On the walls (`wall_fittings.rs`, `garrison.rs`): ivy, braziers, banners and the garrison, with archers and crossbowmen at their posts; guards on patrol and soldiers at the drill yard.
- [x] What a battle leaves (`remains.rs`) and paths worn into the grass (`wear.rs`).

## Native additions to keep

- An end screen (`ending.rs`). The rules know two victories, the crown of the realm and every bandit camp and lair cleared, and they never end a village: the hall can burn but not disappear, and hunger stops at two people. The browser says the second victory in one line of news and has no screen for either. The native game shows a page for both victories, and one for a fallen village: a burnt-out hall and fewer than ten people, or fewer than five people without soldiers or food, for two days. (Fifteen villages left alone all reached it, between day 8 and day 44.) The page only advises: the player can go on, begin again on the same ground or return to the start screen. The shared rules are unchanged.
- After the browser's seventeen goals, the goals card goes on with the two victories.
- The bell (`bell.rs`, I): nothing larger than a line stands over the village by itself. A question of the village, or an offer of another player, waits behind the bell, which turns gold and rings. Its number counts only such questions and bad news; for other tidings it has a dot. A battle is one strip that unfolds ("More"), and the orders of the companies stay folded until "Orders" is pressed.
- The upgrade page (`selected.rs`): how the building looks now and at the next tier, the names of all its tiers, what it is there for in large type, the other gains with a bar, and the price with a tick or how much is short. The pictures are taken in the game itself (`portraits.rs`, `tools/portraits.py`) and stored with the program (`assets/portraits`); take them again when the models change.
- A village opens step by step (`discovery.rs`). A new village can build a house, a farm and a woodcutter's hut; the other 48 kinds, their goods, the pages of the side panel and the figures in the top bar open as the village grows. Each kind has conditions (so many of a building, so many people, a better hall, or a need such as a raid, a fire or sickness) and a day on which it opens whatever happens, so nobody can get stuck. What is known is kept beside the save (`<save>.known`). A save from before this, or without that file, has everything open; a village that is pulled down and begins again also discovers again. Every village has everything open when "Everything open from the start" is on (New game page, Settings, foot of the Build page). The rules know nothing of it.
- "From Hut to Castle" (`growth_tree.rs`), a page with all buildings: six branches and five ages, with what each building needs and leads to. What is not open yet is a faded picture.
- The guide (`tutorial.rs`): 21 first lessons that each wait for the player to do the thing, "Show me where" (a ring on a good spot, or a gold frame on the part of the screen that is meant), and lessons on the realm afterwards.
- The benevolence of the crown (`crown.rs` in the rules, `crown_help`): on its first day a village that runs out of food, wood, planks, stone, tools or gold is offered a cart of goods for nothing, three times at most. The rules function is shared; only the native game asks for it.
- The pages of the side panel are grouped in cards (`page.rs`), and what concerns the neighbours has a page of its own.
- A few things that the player is not told about (`jests.rs`). They are looks and lines only.
- Achievements (`achievements.rs`): 28 of them, kept on the computer over all villages, with a small card when one is earned and a page in the game menu and on the start screen. They change nothing in the rules.
- New computer villages (`campaign.rs`): a computer lord never rebuilds a burnt hall, so its village can fall, often to bandits. In the browser the ruin stays for the rest of the game. Natively it stands empty for four days, treaties and bonds with it end, and then another lord founds a new village from nothing on another site.

Graphics presets (F10), the iroh Play together panel, signed updates, the Esc game menu (save, new village, quit), `--room`/`--join`.

## Different on purpose

- Graphics come as presets with groups (textures, shadows, vegetation, water, effects, physics, people). The browser's separate switches for contact shadows, glow, tree detail and draw distance are part of them.
- Help from a computer ally: the browser has an "Ask for help" button that computer lords never answer. The native game leaves it out. "Call my soldiers home" works at once.
- Worker rows have − and + instead of a slider.
- While the game is paused and untouched it draws ten times a second instead of holding the picture still, and wakes at the first key or movement of the mouse (`settings.rs`).
- Play together uses invitations between native games (iroh). It does not connect with the browser's shared world.
- A room starts from nothing for everybody: whoever opens or joins one founds a new village for it and goes on with that one the next time. A village that grew up alone never enters a room. In a game alone nothing about rooms is shown; the way in is on the start screen.
- Players in a room are neighbours (`campaign/players.rs`, `peers.rs`, `lobby.rs`): visits, caravans, treaties the other player answers, war, attacks, help between allies, and a chat (`chat.rs`). Each player's computer decides about their own village and sends the whole village now and then; goods, soldiers and offers go as numbered deeds that are sent again until the other side has saved them. The browser replays the orders of the others instead. There are no computer lords in a room.
- Time in a room goes as fast as the slowest player wants, and does not stop while another player's soldiers fight in the village. Whoever is away cannot be traded with or attacked. Nobody's village waits because its player looks at another window or only watches: with others in the room it stops after five minutes, and goes on by itself afterwards. Letters between players take minutes, not a quarter of an hour, and an offer waits half a day for its answer.

## Still open

- Play between the browser and the native game.
- The automatic cost profiler of the performance monitor, and the browser's automation bridge.
- The building test hall's design combinations and roof colours.
- The flag designer on the start screen.
