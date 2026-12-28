# Playing together

How players of the native game (`crates/flanders-bevy`) find each other and stay together. Who could do harm, and what stops them, is in `SECURITY.md`. The network of the retired browser game is in `archive/MULTIPLAYER-BROWSER.md`.

## A room

There is no server. A room is a name (`1337-0011aabb`: the seed of the land and eight random signs), and everybody who knows that name and one member can come in. That is what an invite holds.

- **Everybody's own computer runs their own village**, and nobody else's does. The others see a copy of it.
- **A room does not end.** Each player's save keeps the room's name and how to reach the members (`save_library::set_members`), and each player keeps the same key. When everybody leaves and comes back another day, they find each other without a new invite, whoever comes first. A village stands still while its player is away.
- **Whoever comes in for the first time founds a new village**, so nobody brings a head start. Whoever has a village in that room already gets that one back, also with the old invite.

## Files

| File | What it does |
|---|---|
| `net.rs` | The connection: rooms, signed messages, calling members, relays. Runs on a thread of its own. |
| `net/villages.rs` | How a village goes over the line: whole now and then, and only what changed in between. |
| `net/trials.rs` | Measurements over the real internet (see below). |
| `lobby.rs` | Coming in: who is there, and which site is free. |
| `peers.rs` | What players say to each other: greetings, letters, chat. |
| `together.rs` | The game's side: listens, speaks, and shows the page. |
| `together/computers.rs` | Computer lords, who are members of the room like everybody else. |

## Finding each other

The library is [iroh](https://iroh.computer): a player is called by key, straight when that is possible (it asks the router for a port, with UPnP, NAT-PMP or PCP, and makes a way through NAT), and through a relay over HTTPS when it is not. Messages spread through the room with iroh-gossip.

1. The network starts when the player opens the page for playing together, so the relay is found by the time they press a button (`lobby::warm_up`).
2. Joining calls the member of the invite **at once**. It does not wait for our own relay: a friend may be reachable without it.
3. An invite is only shown once our relay is known, or after 8 seconds without one. Without the relay in it, it would work at home only.
4. A player always listens on the same port, worked out from their key (`port_of`). So an address of yesterday is still right, also on a network without internet.
5. Members who are not connected are called again after 2 seconds, then every 4 seconds for a minute, then every 12. Each call is a fresh one: a call that is not answered repeats itself after 1, 3, 7 and 15 seconds, and somebody who comes online just after such a moment would wait long.
6. When the line to the room itself breaks, the game goes in again through everybody it knows.

Somebody is taken to have left after 20 seconds of silence (`peers::SILENCE`), or at once when they close the game.

## A place for a new village

A newcomer listens for a second, picks a free site, says so, and waits 1.6 seconds for objections. When two pick the same site at the same moment, the smaller id keeps it. The members pass on who chose what (`Hello::claimed`), because a newcomer is silent while their village is founded.

## Villages

A village is 24 to 50 KB when it is packed. It goes to the others every 10 seconds, and every 2 seconds in a battle. A relay lets about 48 KB a second through for each player, so whole villages kept everything else waiting.

- The first one goes whole. After that only what changed goes, compared with the last whole one: 0.4 to 7 KB. A whole one goes again after two minutes, and as soon as the changes are more than a third of it.
- Every message with changes carries the number of the village it is about and a fingerprint of the result. Whoever does not have that village, or gets something else, asks for a whole one.
- Pieces are 10 KB, and through a relay they go at three quarters of what it lets through, so that letters and chat pass between them. A newer village takes the place of one that still waits.
- Games before 0.2.1-rc.22 cannot read changes. They do not say `changes` in their greeting, and as long as one of them is in the room, everybody sends whole villages.

## Measuring

`net/trials.rs` measures all this over the real relays. It only runs when asked:

```
cargo test -p flanders-bevy net::trials -- --ignored --nocapture
```

`lan` is without relays, `public` as in the game, and `far` through a relay only, as behind a firewall that lets nothing else through. `FLANDERS_TRIAL` names a folder with saved villages for the trials that need them.

What it gave on 28 December 2026, in seconds, with all players on one computer:

| | before | now |
|---|---|---|
| A guest hears the host (`public`) | 3.4 | 0.1 |
| The same through a relay only (`far`) | 1.3 | 0.3 |
| Heard again after the other game crashed (`public`) | 3.4 | 0.1 |
| The host comes later than the guest (`public`) | 3.7 to 4.8 | 0.1 to 1.1 |
| Everybody left, and comes back (`public`, `lan`) | not measured | 0.1 |
| A village at war, on the line | 30 KB | 1 to 7 KB |

Letters while a village at war goes the same way every two seconds, all through a relay:

| | before | now |
|---|---|---|
| 1 guest | half within 0.1 s, all within 1.1 s | half within 0.02 s, all within 0.05 s |
| 3 guests | half of them lost, the others after 5 s | all arrive, half within 0.02 s, all within 0.5 s |
| 5 guests | more than half lost, the others after 10 s | all arrive, half within 0.02 s, all within 0.9 s |

The numbers before are with a village of 50 KB.
