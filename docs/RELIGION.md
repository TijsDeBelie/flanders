# Religion and the Holy Isle

A second power beside the Crown, in the west where the Crown is in the east.

## The Holy Isle

* A rock in the sea west of the old map (`holy_isle.rs`), round `HOLY_ISLE`. The map now runs from `X_MIN` to `X_MAX`. Nothing of the old land changes: every height of 1 or more stays as it was.
* A long **causeway** joins it to the coast, where the old land reaches furthest west. Pilgrims, priests and offerings take it.
* The city (`holy_city.rs`) is a `World` of its own, like the royal city, made from the seed alone: a harbour town with a wall on the lowest terrace, streets of houses on the terraces above,
  and on the top a bastion that carries the **cathedral**, the largest building in the game.
* It is holy ground: no army marches on it and nobody builds there. (Armies cannot leave the old map in the west: the walking grid ends there.)

## Faith (`faith.rs`)

* **Faith** is a good of its own, beside the stock. It comes in every day from chapels (2 for each tier), priests at home (2 each) and territories where a missionary has been. It pays for powers. A village keeps at most 500.
* **Priests** are ordained at a chapel (as many as the chapels have room for). A priest at home brings faith; a priest sent out as a **missionary** brings a territory to the faith and then comes back. Each errand takes a territory one
  step further: he preaches (1 faith a day), builds a shrine (2) or a church (4). One priest looks after three territories.
* **The Church asks** for goods every few days, at random, worked out from the seed, the village and the day (no draws from the village's own luck). In time: faith and standing go up. Refused or too
  late: both go down. It asks every five to ten days, and gives four days for it.
* **Heaven and hell** is one scale from -100 to 100. Good deeds go up, bad deeds go down, and it slowly returns to the middle. High up the village is blessed, far down it is cursed.
* **Powers** are asked for with faith: blessings for the own village, and wrath against another one: lightning, fire from heaven, a plague. Wrath always costs standing. A village that was struck is
  left alone for some days, and so is a young one. A village under holy protection turns the next wrath away.
* **Events** of the Church come along with the other village events (`happenings.rs`).

| Power | Faith | Needs a standing of | Standing it costs | What it does |
|---|---|---|---|---|
| Rich harvest | 40 | – | – | farms yield 30 % more for 5 days |
| Healing | 60 | – | – | heals all the sick and ends a plague |
| Holy zeal | 50 | 10 | – | soldiers fight 15 % harder for 3 days |
| Holy protection | 60 | 10 | – | turns away the next wrath, for 8 days |
| Lightning | 80 | 10 | 6 | three buildings are struck and burn |
| Fire from heaven | 160 | 25 | 12 | eight buildings beside each other burn |
| Plague | 220 | 40 | 20 | people fall ill |

No wrath strikes a village before its tenth day, nor within six days of the last one.

## What is to be seen (native)

* The Church's page (Realm tab, `church_page.rs`): the figures, the scale between heaven and hell, what the Church asks for, priests, blessings and wrath. The bar at the top of the screen has the faith and
  a small scale as soon as there is a chapel. The page of a territory shows how far it has come.
* Beside the boundary stone (`parishes.rs`): the priest and those who listen to him, then a wooden cross, a shrine and a church.
* `ships/sea.rs`: ships sail the open sea, from the strait before the Crown's land along the coasts and round the Holy Isle, and back. The lane goes from one place of call to the next (`CALLS`):
  a harbour on the coast is added there. The ships themselves (`ships/hulls.rs`) are the cog, the herring buss, the caravel, the great galley and the carrack, in their real size.
* `faith_signs.rs`: lightning out of a clear sky, burning stones and a shaft of light over a village that is blessed. The bell tells who called what down on whom.

## Between villages

Wrath is the deed of one village and happens in another. Against a computer lord it is carried out at once (`campaign`). In a room it travels as a `Deed` (`peers.rs`), and the village that is struck
works out the rest itself, as with an attack.
