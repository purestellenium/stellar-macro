import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Notify = "off" | "message" | "ping" | "everyone";

export interface Config {
  webhook_url: string;
  discord_user_id: string;
  private_server: string;
  biomes: Record<string, Notify>;
  biome_ended: boolean;
  aura: Notify;
  connection: Notify;
  merchants: Record<string, Notify>;
  setup_done: boolean;
  /** Fishing: walk to Captain Flarg and sell when the bag is full. */
  fish_sell: boolean;
  /** Fishing: use the faster VIP routes. */
  fish_vip: boolean;
  /** Fishing: sell when the bag is full (on), or every `fish_sell_every` catches (off). */
  fish_sell_full: boolean;
  fish_sell_every: number;
  strange_controller: boolean;
  biome_randomizer: boolean;
  /** Rejoin after a disconnect, Roblox closing, or fishing getting stuck. */
  auto_rejoin: boolean;
  /** Jump every 10 minutes while the macro runs and isn't fishing. */
  anti_afk: boolean;
  /** Claim daily rewards after midnight UK time and after joining. */
  daily_rewards: boolean;
  /** When a biome starts, use the potions listed for it. */
  auto_pop: boolean;
  /** Never touch the keyboard or mouse: no fishing, rejoining, anti-AFK, daily rewards, auto pop or auto merchant. */
  clickless: boolean;
  /** When a merchant arrives, teleport to it and buy what's listed for it. */
  auto_merchant: boolean;
  /** Merchant name -> items to buy from them. */
  buy: Record<string, BuyItem[]>;
  /** Use the Biome Selector whenever it's recharged, while the biome is Normal. */
  biome_selector: boolean;
  /** The biome it selects. */
  selector_biome: string;
  /** Biome (upper-case game name) -> potions to use when it starts. */
  pop: Record<string, PopPotion[]>;
}

export interface PopPotion {
  name: string;
  amount: number;
}

/** One day's totals in the stats history. */
export interface StatsDay {
  biomes: Record<string, number>;
  caught: number;
  /** Got away or failed. */
  away: number;
}

export interface Stats {
  /** Days since 1970-01-01, local time. */
  today: number;
  days: Record<string, StatsDay>;
}

/** Potions auto pop can use (as named in the game). */
export const POTIONS = [
  "Heavenly Potion", "Oblivion Potion", "Godlike Potion", "Transcendent Potion", "Godly Potion",
  "Potion of Bound", "Warp Potion", "Jewelry Potion", "Zombie Potion", "Rage Potion", "Diver Potion",
  "Fortune Potion I", "Fortune Potion II", "Fortune Potion III", "Haste Potion I", "Haste Potion II",
  "Haste Potion III", "Lucky Potion", "Speed Potion", "Potion of the Dune", "Tear of the Goddess",
];
/** Most of one potion auto pop uses per biome (fishing::MAX_POP). */
export const MAX_POP = 50;

/** An item to buy from a merchant; amount null = as many as possible. */
export interface BuyItem {
  name: string;
  amount: number | null;
}

export const MAX_BUY = 10000;

export interface FeedItem {
  at: number;
  kind: "macro" | "log" | "roblox" | "biome" | "aura" | "connection" | "merchant" | "fishing" | "afk" | "daily" | "pop" | "chore" | "select" | "item";
  text: string;
}

export interface Status {
  running: boolean;
  roblox_open: boolean;
  log_file: string | null;
  biome: string | null;
  aura: string | null;
  in_menu: boolean;
  disconnected: boolean;
  started_at: number | null;
  biome_counts: Record<string, number>;
  alerts_sent: number;
  feed: FeedItem[];
  fishing: FishingStatus;
}

export interface FishingStatus {
  on: boolean;
  caught: number;
  failed: number;
  lost: number;
  /** Trips to Captain Flarg to sell. */
  trips: number;
  /** When the current run started; null when off. */
  started_at: number | null;
  /** Time fished in earlier runs since the app opened, in ms. */
  ran_ms: number;
  /** What it's doing now, e.g. "Waiting for a bite"; empty when off. */
  state: string;
}

export interface BiomeInfo {
  name: string;
  color: string;
  default: Notify;
  /** Always pings @everyone; can't be changed. */
  locked: boolean;
}

export interface MerchantInfo {
  name: string;
  title: string;
  color: string;
  /** Auto merchant can buy from them. */
  auto_buy: boolean;
}

export const api = {
  merchants: () => invoke<MerchantInfo[]>("merchants"),
  /** What auto merchant can buy, as named in the shop. */
  merchantItems: () => invoke<string[]>("merchant_items"),
  /** The biomes the Biome Selector can pick, with their Drives. */
  drives: () => invoke<[string, string][]>("drives"),
  biomes: () => invoke<BiomeInfo[]>("biomes"),
  getConfig: () => invoke<Config>("get_config"),
  saveConfig: (config: Config) => invoke<Config>("save_config", { config }),
  /** Why the link is invalid, or null if it's fine. */
  checkPrivateServer: (url: string) => invoke<string | null>("check_private_server", { url }),
  getStatus: () => invoke<Status>("get_status"),
  setRunning: (on: boolean) => invoke<Status>("set_running", { on }),
  /** Post "Macro stopped" if running, then close the app. */
  quit: () => invoke<void>("quit"),
  /** Rejects with a message if Roblox isn't open. */
  setFishing: (on: boolean) => invoke<Status>("set_fishing", { on }),
  testWebhook: (url: string, userId: string) => invoke<void>("test_webhook", { url, userId }),
  /** Opens the folder with the walking routes (written out first if missing). */
  openRoutes: () => invoke<void>("open_routes"),
  /** Opens an https link in the default browser. */
  openLink: (url: string) => invoke<void>("open_link", { url }),
  onStatus: (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload)),
  getStats: () => invoke<Stats>("get_stats"),
  /** A newer published version (e.g. "0.2.0"), if one was found. */
  updateAvailable: () => invoke<string | null>("update_available"),
  /** Check GitHub now: the newer version, or null if up to date. */
  checkUpdate: () => invoke<string | null>("check_update"),
  /** Download and install the update, then restart. */
  installUpdate: () => invoke<void>("install_update"),
  onUpdate: (f: (version: string | null) => void) => listen<string | null>("update", (e) => f(e.payload)),
};

export const WEBHOOK_RE = /^https:\/\/(ptb\.|canary\.)?discord(app)?\.com\/api\/webhooks\/\d+\/[\w-]+/;

/** Biome names as the game's log writes them, in caps ("THE RADIANT FOREST"). */
export function title(name: string): string {
  return name.trim().replace(/\s+/g, " ").toUpperCase();
}

/** Shorter names for the biome settings list: no leading "THE" ("RADIANT FOREST"). */
export function choiceName(name: string): string {
  return title(name).replace(/^THE /, "");
}
