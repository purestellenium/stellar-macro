<h1 align="center"><img src="./src-tauri/icons/icon.png" alt="logo" height="30" />  stellar macro</h1>
<h3 align="center">the all-in-one Sol's RNG macro.</h3>

<p align="center"><i>biomes, auras, merchants, fishing, and more - in one small exe.</i></p>

<div align="center">
  <img alt="GitHub Downloads (all assets, all releases)" src="https://img.shields.io/github/downloads/purestellenium/stellar-macro/total">
  <img alt="GitHub Release" src="https://img.shields.io/github/v/release/purestellenium/stellar-macro">
  <img alt="GitHub License" src="https://img.shields.io/github/license/purestellenium/stellar-macro?color=orange">
</div>

<br />

<p align="center">
  <img src="./.github/assets/welcome.png" alt="stellar macro's welcome screen" width="49%" />
  <img src="./.github/assets/status.png" alt="stellar macro's Status tab" width="49%" />
</p>

<br />

## What is this?
An all-in-one Sol's RNG macro that's light where it can be and doesn't need calibrating.

- **Alerts don't watch the screen.** Your biome, aura and connection come from the Roblox client's log, and merchant visits from Roblox's cache. Alerts alone use almost no CPU and work with Roblox in the background. **Clickless mode** keeps the macro to just these.
- **Playing for you does read the screen.** Fishing, auto merchant, auto pop, biome items, daily rewards and auto rejoin click buttons and walk your character, so they look at the game: colours for the fishing bar and dialogue buttons, and text read with OCR for shop items, the Biome Selector and Captain Flarg. These need the Roblox window in front while they run.
- **No calibration.** Screen positions are worked out from your Roblox window's size and your Windows display scaling.

## Features
- **Biome alerts**: sends each biome to a Discord webhook, set per biome to Off, Message or Ping. Glitched, Dreamspace and Cyberspace always ping `@everyone`, with a screenshot of the game.
- **Aura & connection alerts**: hear about it when your equipped aura changes, or when you're disconnected, kicked or Roblox closes.
- **Merchant alerts**: every visit from Mari, Jester and Rin.
- **Live status & stats**: current biome, aura and connection with an activity feed, and biomes seen and fish caught per day.
- **Auto fishing**: fishes, and walks to Captain Flarg to sell when the bag is full.
- **Auto pop**: uses the potions you choose when a biome you choose starts.
- **Auto merchant**: teleports to Mari or Jester and buys what's on your list, with a screenshot of their shop.
- **Biome items**: uses the Biome Selector, Strange Controller and Biome Randomizer whenever they're off cooldown.
- **Auto rejoin**: reopens your private server after a disconnect or crash.
- **Anti-AFK & daily rewards**: jumps now and then, and claims your daily rewards.
- **Clickless mode**: never touches your keyboard or mouse, and alerts still work.
- **Automatic updates**: stellar macro updates itself from GitHub Releases.

## Installation
Grab the [latest release](https://github.com/purestellenium/stellar-macro/releases/latest) and run the installer. A short setup asks for your Discord webhook and private server link, then press **Start**.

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
- `src-tauri/src/rejoin.rs`: auto rejoin
- `src-tauri/src/fishing/`: everything that clicks or reads the screen: fishing and selling (`mod.rs`, `trip.rs`, `route.rs`), auto merchant (`shop.rs`), items and potions (`items.rs`, `chores.rs`, `selector.rs`), screen positions (`layout.rs`, `boxes.rs`), colour checks (`vision.rs`) and OCR (`ocr.rs`)
- `src/routes/+page.svelte`: the window (shadcn-svelte)

## Acknowledgements
Merchant detection, fishing and the default fishing routes are ported from [MMacro](https://github.com/ManasAarohi1/MMacro) (GPL-3.0). Text in the game is read with PaddleOCR's models (Apache-2.0) via [oar-ocr](https://github.com/GreatV/oar-ocr); they're downloaded on first use, not bundled.

## Contributing
As always, PRs welcome!

## License
GPL-3.0-only. See [LICENSE](LICENSE).
