# Security notes

Flanders has no server. What there is to protect is the computer it runs on, the players' villages, and the honesty of a game between friends. This page says who could attack what, what stops them, and what does not. It describes the native game (`crates/flanders-bevy`); the browser game was retired in December 2026, and its notes are in the history of this file.

## Who can attack what

| Attacker | Goal | Defence |
|---|---|---|
| Somebody without an invite | Get into a room | A room is an iroh-gossip topic made from the world's name and the version of the rules, and one gets in through the address of a member. Both are in the invite. The world's name works as a password, so an invite is something to give to friends only. |
| Another player in the room | Speak as someone else | Every message is signed with its sender's key for this room (`seal` and `open` in `net.rs`). A message without a good signature is dropped. |
| Another player in the room | Repeat what someone else said earlier | Every message has a number that is the time it was sent. What was heard before, or is more than 20 seconds behind the newest from that sender, is dropped (`Watch` in `net.rs`). So is everything more than three hours from the clock of this computer, also for somebody who has only just joined. Of somebody who was silent and lost their place in a full list, the last number is still remembered. Soldiers, goods and letters have numbers of their own besides, and each is carried out once (`peers.rs`). |
| Another player in the room | Choke the game with messages | 40 messages a second for each sender, with 160 at once; at most 60 KB each; at most 64 senders are watched and 24 members remembered. When that list is full, members of the room take the place of strangers, and newcomers that of whoever has been silent for a minute (`Guard` in `net.rs`). |
| Another player in the room | Make somebody send their whole village all the time | Whoever lacks one asks for it, and nobody sends a whole one again within three seconds because of that. Villages through a relay go no faster than three quarters of what it lets through (`net/villages.rs`). |
| Another player in the room | Send a village that stops the game | A village comes in pieces of a limited number and size. `world_restore` refuses one with values the rules cannot use, `out_of_proportion` one with more in it than any real village, and `crates/game-core/tests/damaged_village.rs` damages villages in thousands of places to see that nothing gets through that crashes or hangs the game. `tests/hostile_input.rs` does the same with the commands. |
| Another player in the room | Fool the reader | Names and chat lose their control characters, invisible characters and those that turn the direction of writing (`chat::clean`), and have a greatest length. |
| Another player in the room | Get goods or soldiers from nothing | Soldiers that come home are never more than were sent. Goods are paid for once, and never above the highest price there is. See also "What is trusted" below. |
| Somebody between GitHub and the player | Slip in another program or other art | Updates and asset packs have a list with the size and SHA-256 of what belongs to them, signed with the project's key (Ed25519). The public half is built into the game. An update is checked when it has been downloaded and again before it is installed. A list cannot name files outside its own folder. |
| A dependency | Bring in bad code | `cargo audit` and `npm audit` on every pull request, Dependabot every week, lock files in the repository. |

## What is trusted

- **A village is what its owner says it is.** Nobody referees. Somebody who changes their own game can have any village that the rules allow, with full stores and many soldiers, and their soldiers win accordingly. What they can do to *your* village stays within the rules: your own game works out every fight at your walls. Play with people you trust.
- **Players see each other's internet address.** That is how they reach each other without a server. The game listens on one port that follows from the player's key, so that an invite keeps working.
- **The relays** (from the makers of iroh) help where no direct way is found. They see which addresses talk with each other, and cannot read what is said.

## What is kept on the computer

- `native-network.key` in the settings folder says who you are in a room. Whoever has it can speak as you. On Linux and macOS only you can read the file; on Windows it is protected like everything in your user folder.
- Saves and settings hold nothing secret. A damaged save is refused and never crashes the game.
- The signing key for updates and asset packs is only a secret of the GitHub repository.

## The server for agents

The MCP server in `mcp/` lets a program play a village of its own, with the game's rules and without the game. It is separate from the game and off unless somebody starts it. It opens no port: it only talks with the program that started it, and writes only the save file it was given.

## Not solved

- **Windows warns about the installer**, because it is not signed: that needs a certificate that costs money. The release workflows sign with one as soon as the secrets `WINDOWS_CERTIFICATE` and `WINDOWS_CERTIFICATE_PASSWORD` exist (`crates/flanders-bevy/installer/sign.ps1`).
- Somebody with the invite can pretend to be many players and fill a room, and in the first moments after you joined repeat what was said there in the last three hours. Goods, soldiers and letters still count once.
- A player cannot be put out of a room. Start a new one, with a new invite, without them.
