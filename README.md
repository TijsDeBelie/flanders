# Flanders

A medieval village builder for Windows and Linux: a deterministic Rust core (`crates/game-core`), a native game on Bevy (`crates/flanders-bevy`), play with friends without a server, and an MCP server (`mcp/`) so an AI agent can play under the same rules.

## Play
Download the newest version from the [releases](https://github.com/TijsDeBelie/flanders/releases): `Flanders-Setup-x64.exe` for Windows. The game fetches its pictures and models on the first start and keeps itself up to date.

## Run it from the source
Needs Rust 1.97.1 or later:

```
cargo run --profile fast -p flanders-bevy
```

See [crates/flanders-bevy/README.md](crates/flanders-bevy/README.md) for the options, the graphics presets and how releases are made.

## The browser game is retired
The first version of Flanders ran in the browser (`web/`). It is no longer published, checked or fixed. The folder stays because the native game still takes these from it:

- texts that are built into the game (`web/src/*.json` and `web/src/releasenotes.ts`);
- the tools that package a release and sign its updates, and those that make the asset pack (`web/tools/`);
- the building models, which the asset pack exports from the old renderer (`web/src/render/`, see `.github/workflows/assets.yml`).

## Security
See [docs/SECURITY.md](docs/SECURITY.md) for the threat model, what was hardened and what is still open.

## Tests
```
cargo test --release -p game-core       # the game rules
cargo test --release -p flanders-bevy   # the native game
cd mcp && npm ci && npm test
```
The first includes a hostile-input fuzz test of every network command. CI (`.github/workflows/ci.yml`) runs all of these plus `cargo audit` and `npm audit` for the MCP server.
