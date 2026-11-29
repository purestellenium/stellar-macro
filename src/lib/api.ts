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
}

export interface FeedItem {
  at: number;
  kind: "macro" | "log" | "roblox" | "biome" | "aura" | "connection" | "merchant" | "fishing";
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
  started_at: number | null;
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
}

export const api = {
  merchants: () => invoke<MerchantInfo[]>("merchants"),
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
  onStatus: (f: (s: Status) => void) => listen<Status>("status", (e) => f(e.payload)),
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
