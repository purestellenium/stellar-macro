# stellar macro

the all-in-one Sol's RNG macro - with biomes, auras, merchants, fishing, and more.
One small exe, no calibration.

It reads the Roblox client's log instead of the screen, so it uses almost no CPU and works
whatever your resolution or window size.

## Features

- Biome alerts to a Discord webhook, set per biome to Off, Message or Ping
- Aura alerts when your equipped aura changes
- Disconnect, kick and Roblox-closed alerts
- Glitched, Dreamspace and Cyberspace always ping `@everyone`, with a screenshot of the game
- Merchant alerts for every visit from Mari, Jester and Rin
- Live status: current biome, aura and connection, with an activity feed and session biome counts
- Auto fishing, selling to Captain Flarg when the bag is full
- Auto pop: uses chosen potions when a chosen biome starts
- Auto merchant: teleports to Mari or Jester and buys what's on your list, with a screenshot of their shop
- Biome Selector, Strange Controller and Biome Randomizer, used whenever they're off cooldown
- Clickless mode: never touches your keyboard or mouse, and alerts still work
- Anti-AFK jumps and daily reward claiming
- Updates itself from GitHub Releases

## Setup

1. Run `stellar-macro.exe`. A short setup asks for your Discord webhook and private server link.
2. Press **Start**.

Settings are saved in `%APPDATA%\StellarMacro\config.json`.

## Development

Needs Rust and Bun.

```
bun install
bun run tauri dev                    # run with hot reload
bun run tauri build --no-bundle      # release exe in src-tauri/target/release
cd src-tauri && cargo test           # backend tests
cargo test real_logs -- --ignored --nocapture   # replay your own Roblox logs
```

- `src-tauri/src/parse.rs`: log line → game event
- `src-tauri/src/logs.rs`: finds and follows the newest Roblox log
- `src-tauri/src/engine.rs`: game state, live status, alerts
- `src-tauri/src/webhook.rs`: Discord posts
- `src-tauri/src/config.rs`: settings and the biome list
- `src-tauri/src/merchant.rs`: merchant detection through Roblox's cache
- `src/routes/+page.svelte`: the window (shadcn-svelte)

## License

GPL-3.0-only. See [LICENSE](LICENSE). Merchant detection, fishing and the default fishing routes are ported from
[MMacro](https://github.com/ManasAarohi1/MMacro) (GPL-3.0). Text in the game is read with PaddleOCR's models (Apache-2.0)
via [oar-ocr](https://github.com/GreatV/oar-ocr); they're downloaded on first use, not bundled.
