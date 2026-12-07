# Changelog

## 0.2.4 - 2026-12-07

### New
- Fishing stats add up across runs until the app closes
- When the merchant's shop doesn't open, the merchant alert comes with a screenshot of what was on screen

### Fixes
- Auto merchant tries the other camera angles when it clicks something that only looked like the merchant's dialogue (sunlit grass, a red sign): a try only counts once the shop's items can be read
- Merchant alerts say "Couldn't read the shop" instead of showing an empty stock section

## 0.2.3 - 2026-12-01

### Fixes
- Selling at Captain Flarg no longer presses Leave instead of Sell Fish: it waits for his choices to show (sunlit grass behind them could look like they were up) and doesn't press Leave after Sell Fish
- Dialogue buttons found by colour are clicked in their middle even with scenery of the same colour behind them

## 0.2.2 - 2026-11-30

### New
- Setup asks which mouse and keyboard features to use (auto rejoin, anti-AFK, daily rewards, or clickless), which merchants to hear about, and what auto merchant should buy
- Check for updates from the Credits tab
- Merchant alerts after an auto merchant visit list the stock in their own section
- Starting fishing starts the macro too

### Fixes
- Auto merchant talks to the merchant right after teleporting, and tries other camera angles if the merchant can't be seen
- Daily rewards are claimed after joining a server even if the macro was paused when you joined
- Switches are square, like the rest of the app

## 0.2.1 - 2026-11-29

### Fixes
- After anti-AFK and other jobs in Roblox, the window you were using comes back to the front
- "Used a Biome Randomizer" and "Used a Strange Controller" now come before the alert for the biome they bring

## 0.2.0 - 2026-11-29

### New
- Auto merchant: when Mari or Jester arrives, uses a Merchant Teleporter, reads their shop and buys what's on your list for them. Their arrival alert waits for the visit, then comes with a screenshot of the shop, what was in stock and what was bought
- Biome Selector: used whenever it's recharged, while the biome is Normal
- Strange Controller and Biome Randomizer now work when you aren't fishing too

### Fixes
- Fishing, the shops, the Inventory and the chat button line up at any Windows display scale (125%, 150% and so on)
- Pausing stops every mouse and keyboard action at once, including fishing and rejoining
- If Collection doesn't open, chat is hidden and it tries again
- A quick tap of F3 stops a chore, not only holding it

## 0.1.0 - 2026-11-29

The first release of stellar macro.

### Alerts
- Biome alerts to a Discord webhook, set per biome to Off, Message or Ping
- Glitched, Dreamspace and Cyberspace always ping `@everyone`, with a screenshot of the game so you can check it
- Aura alerts when your equipped aura changes
- Merchant alerts for every visit from Mari, Jester and Rin
- Disconnect, kick and Roblox-closed alerts

### Fishing
- Walks to a fishing spot and fishes for you, with no calibration
- Uses a Strange Controller and Biome Randomizer between casts, and holds off while a rare biome is up
- F3 stops it instantly

### In game
- Auto pop: pick potions and amounts for each biome, and they're used when that biome starts
- Anti-AFK: jumps every 10 minutes when you're not fishing
- Claims daily rewards just after the reset, and after joining a server
- Auto-rejoin your private server after a disconnect or Roblox closing
- Clickless mode: never touches your keyboard or mouse, and alerts still work

### App
- Reads the Roblox log instead of the screen, so it barely uses any CPU and works at any resolution
- Live status: current biome, aura and connection, with an activity feed
- Short setup for your webhook and private server link
- Updates itself from GitHub Releases
- Credits tab
