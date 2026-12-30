# Belfry

A medieval village builder for Windows and Linux: a deterministic Rust core (`crates/game-core`), a native game on Bevy (`crates/flanders-bevy`), play with friends without a server, and an MCP server (`mcp/`) so an AI agent can play under the same rules.

## Play
Download the newest version from the [releases](https://github.com/TijsDeBelie/flanders/releases): `Belfry-Setup-x64.exe` for Windows. The game fetches its pictures and models on the first start and keeps itself up to date.

The game was called Flanders until `v0.2.1-rc.22`. The land it is set in still is, and so are the names that nobody sees while playing: this repository, the crates, the folder with saved villages and settings, and the files of an update. Older copies look for them there.

## Run it from the source
Needs Rust 1.97.1 or later:

```
cargo run --profile fast -p flanders-bevy
```

See [crates/flanders-bevy/README.md](crates/flanders-bevy/README.md) for the options, the graphics presets and how releases are made.

## The browser game is retired
The first version of the game ran in the browser. It is no longer published and no longer in this folder tree; git still has it, up to tag `v0.2.1-rc.10`, in `web/`. Comments in the code that name a file in `web/` mean that version: `git show v0.2.1-rc.10:web/src/main.ts`.

## Where everything is

| Folder | What it holds |
|---|---|
| `crates/game-core` | the rules, without a window: the same for every player |
| `crates/flanders-bevy` | the game itself; its texts are in `texts/` |
| `tools/assets` | makes the asset pack: models, textures, people and scenery |
| `tools/release` | packages a release and signs its updates |
| `mcp` | lets an AI agent play under the same rules |
| `docs` | how things work and why; `docs/archive` has old reviews and plans |
| `vendor` | a graphics library with changes of our own |

## License
Belfry is not open source: all rights are reserved. You may download and play the official releases for your own use. See [LICENSE](LICENSE). Libraries, fonts and textures by others keep their own licenses.

## Security
See [docs/SECURITY.md](docs/SECURITY.md) for the threat model, what was hardened and what is still open.

## Tests
```
cargo test --release -p game-core       # the game rules
cargo test --release -p flanders-bevy   # the native game
cd mcp && npm ci && npm test
```
The first includes a hostile-input fuzz test of every network command. CI (`.github/workflows/ci.yml`) runs all of these plus `cargo audit` and `npm audit` for the MCP server.
