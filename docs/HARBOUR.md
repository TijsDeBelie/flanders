# The Great Harbour

A walled seaport on made land before the west coast, the third great building of the world after the royal city and the
Holy Isle. It is there from the start, belongs to no village, and nobody can take it. Every village trades through it.

## The place

- **Where:** worked out per seed from the old land alone (`game-core/src/harbour_land.rs`): a stretch of the west coast,
  north or south of the causeway to the Holy Isle, with firm land behind it, open water before it and no river running
  out just there. Only ground that the old land left under the sea is raised, so older saves keep their land bit for bit.
- **Axes:** `e` from the quay inland, `n` along the quay to the south. `harbour(seed).at(e, n)` gives the map.
- **The town:** `game-core/src/harbour_city.rs`, a village of ready buildings, like the other two cities.
- **What only the harbour has:** `flanders-bevy/src/great_harbour.rs`: the quay, the warehouses with their stepped
  gables, the treadwheel crane, the Water Hall that boats sail into, the toll tower, the moles, the chain tower and the
  lighthouse, whose fire burns at night. Nine sections, each fine near by and light from afar. The stone, brick and
  wood they are made of are shared with the cathedral (`masonry.rs`).

## The ships

`flanders-bevy/src/ships.rs` with `ships/hulls.rs` (their shapes), `ships/sea.rs` (the lanes over the open sea) and
`ships/port.rs` (all that lies in the harbour):

- The lane round the Holy Isle calls here: a ship comes in between the moles, lies at the south quay for a minute and
  a half with its sails furled, and sails on.
- Some ships and boats always lie there, and a carrack stands on the stocks of the yard.
- The village's own ships have five places in the basin. They sail out when they are sent, and come in so that they
  are at their place when their voyage is over. A foreign ship lies at the north quay while she is there. Before a ship
  sets out it waits until its whole way is clear of the others.
- The tests sail every way in small steps, in several worlds: always in deep water, never against another ship.

## Trade over sea

The rules are in `game-core/src/voyages.rs`. Trade is the third power beside the Crown (war) and the Church (faith).

- **It begins with the first market.** The guild then trades with the village.
- **Ships** are bought with gold, planks and more, and wear a little on every voyage. Planks and gold repair them.

  | Ship | Holds | Speed | Good for | Rank |
  |---|---|---|---|---|
  | Herring buss | 50 | 90% | fishes, most in autumn | guest |
  | Cog | 120 | 100% | much for little | guest |
  | Caravel | 90 | 140% | fast, half the pirates | merchant |
  | Galley | 70 | 115% | fears no pirates, hunts them; bad in a storm | shipowner |
  | Carrack | 300 | 90% | the most by far, steady in a storm | alderman |

- **Voyages:** goods go to a port that wants them, and gold or something that port sells comes back. The price is agreed
  when the ship sails. Prices are the same for every village and change every three days.

  | Port | Days | Wants | Sells | Rank |
  |---|---|---|---|---|
  | Caen | 1 | planks, clay, charcoal | stone, grain | guest |
  | London | 1 | bricks, smoked fish, bread | iron ore, charcoal | guest |
  | Bergen | 2 | grain, bread, tools | smoked fish, wood | merchant |
  | Lübeck | 2 | smoked fish, bricks, stone | planks, iron | merchant |
  | Lisbon | 3 | tools, smoked meat, bricks | gold ore, tools | shipowner |
  | Venice | 4 | iron, planks, bread | tools, bricks | alderman |

- **Danger:** a storm takes part of the cargo and hurts the hull, more in autumn and twice as much in winter; a ship with a
  weak hull may sink. Pirates take most of the cargo. The guild insures cargo and half the ship for a premium.
- **Hunting pirates:** a galley wins three times in four. That brings gold and standing, and half as many pirates for six
  days.
- **Standing** grows with every voyage and makes the rank: guest, merchant (12), shipowner (35), alderman (70). A higher
  rank allows more ships (1, 2, 3, 5), farther ports, better prices and a lower premium.
- **A foreign ship** comes every six days or so and stays three. She sells one thing and buys another, the same for
  everybody, with an own amount for each village.
- **Nothing is lost for want of room:** goods that do not fit are sold on the quay, and gold that does not fit waits with
  the guild.
- **Computer lords** buy a cog or two when their stores are full, and ship what fills more than half of them.

All rolls are hashes of the seed, the village's place, the ship and the tick she sailed, so every peer of a room sees
the same, and the village's own luck is not touched. The state is saved in snapshot layout S and is part of the hash.
Orders are `{"op":"sea","kind":…,"idx":…,"x":…}` (`sea_act`).

The page is `flanders-bevy/src/harbour_page.rs` (Realm, Harbour), its orders and messages `session/voyages.rs`.
`--panel harbour` flies there, `--panel harbour-page` opens the page for a village that trades.
