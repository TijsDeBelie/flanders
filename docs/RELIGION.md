# Religion and the Holy Isle

A second power beside the Crown, in the west where the Crown is in the east.

## The Holy Isle

* A rock in the sea west of the old map (`holy_isle.rs`), round `HOLY_ISLE`. The map now runs from `X_MIN` to `X_MAX`. Nothing of the old land changes: every height of 1 or more stays as it was.
* A long **causeway** joins it to the coast, where the old land reaches furthest west. Pilgrims, priests and offerings take it.
* The city (`holy_city.rs`) is a `World` of its own, like the royal city, made from the seed alone: a harbour town with a wall on the lowest terrace, streets of houses on the terraces above,
  and on the top a bastion that carries the **cathedral**, the largest building in the game.
* It is holy ground: no army marches on it and nobody builds there. (Armies cannot leave the old map in the west: the walking grid ends there.)

## Faith (`faith.rs`)

* **Faith** is a good of its own, beside the stock. It comes in every day from chapels, wayside shrines, priests at home and territories where a missionary has been. It pays for powers.
* **Priests** are ordained at a chapel (as many as the chapels have room for). A priest at home brings faith; a priest sent out as a **missionary** brings a territory to the faith and then comes back.
* **The Church asks** for goods every few days, at random, worked out from the seed, the village and the day (no draws from the village's own luck). In time: faith and standing go up. Refused or too
  late: both go down.
* **Heaven and hell** is one scale from -100 to 100. Good deeds go up, bad deeds go down, and it slowly returns to the middle. High up the village is blessed, far down it is cursed.
* **Powers** are asked for with faith: blessings for the own village, and wrath against another one: lightning, fire from heaven, a plague. Wrath always costs standing. A village that was struck is
  left alone for some days, and so is a young one. A village under holy protection turns the next wrath away.
* **Events** of the Church come along with the other village events (`happenings.rs`).

## Between villages

Wrath is the deed of one village and happens in another. Against a computer lord it is carried out at once (`campaign`). In a room it travels as a `Deed` (`peers.rs`), and the village that is struck
works out the rest itself, as with an attack.
