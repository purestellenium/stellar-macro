<script lang="ts">
  import { onMount, tick, type Component } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api, title, choiceName, WEBHOOK_RE, type MerchantInfo, type BiomeInfo, type Config, type FeedItem, type Notify, type Status } from "$lib/api";
  import { Button } from "$lib/components/ui/button";
  import { Badge } from "$lib/components/ui/badge";
  import { Input } from "$lib/components/ui/input";
  import { Label } from "$lib/components/ui/label";
  import { Switch } from "$lib/components/ui/switch";
  import { ScrollArea } from "$lib/components/ui/scroll-area";
  import * as Tabs from "$lib/components/ui/tabs";
  import * as Select from "$lib/components/ui/select";
  import { THEMES, applyTheme, currentTheme, themeById, type Theme } from "$lib/themes";
  import * as ToggleGroup from "$lib/components/ui/toggle-group";
  import Wizard from "$lib/Wizard.svelte";
  import Items from "$lib/Items.svelte";
  import Credits from "$lib/Credits.svelte";
  import Heart from "@lucide/svelte/icons/heart";
  import Footprints from "@lucide/svelte/icons/footprints";
  import Gift from "@lucide/svelte/icons/gift";
  import FlaskConical from "@lucide/svelte/icons/flask-conical";
  import CircleAlert from "@lucide/svelte/icons/circle-alert";
  import Download from "@lucide/svelte/icons/download";
  import * as Dialog from "$lib/components/ui/dialog";
  import Bell from "@lucide/svelte/icons/bell";
  import Package from "@lucide/svelte/icons/package";
  import SlidersHorizontal from "@lucide/svelte/icons/sliders-horizontal";
  import { drift, pan, reduced, setReduced } from "$lib/motion";
  import Gauge from "@lucide/svelte/icons/gauge";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Fishing from "$lib/Fishing.svelte";
  import FishingHook from "$lib/Hook.svelte";
  import Play from "@lucide/svelte/icons/play";
  import Square from "@lucide/svelte/icons/square";
  import Pause from "@lucide/svelte/icons/pause";
  import Send from "@lucide/svelte/icons/send";
  import Check from "@lucide/svelte/icons/check";
  import Activity from "@lucide/svelte/icons/activity";
  import BellOff from "@lucide/svelte/icons/bell-off";
  import MessageSquare from "@lucide/svelte/icons/message-square";
  import AtSign from "@lucide/svelte/icons/at-sign";
  import Megaphone from "@lucide/svelte/icons/megaphone";
  import Lock from "@lucide/svelte/icons/lock";
  import Store from "@lucide/svelte/icons/store";
  import Settings from "@lucide/svelte/icons/settings";
  import CloudSun from "@lucide/svelte/icons/cloud-sun";
  import Astroid from "@lucide/svelte/icons/astroid";
  import Gamepad from "@lucide/svelte/icons/gamepad-2";
  import Wifi from "@lucide/svelte/icons/wifi";
  import FileText from "@lucide/svelte/icons/file-text";
  import Link from "@lucide/svelte/icons/link";
  import Server from "@lucide/svelte/icons/server";
  import RotateCcw from "@lucide/svelte/icons/rotate-ccw";
  import MousePointerBan from "@lucide/svelte/icons/mouse-pointer-ban";
  import Compass from "@lucide/svelte/icons/compass";
  import Palette from "@lucide/svelte/icons/palette";

  const NOTIFY: { value: Notify; label: string; Icon: Component }[] = [
    { value: "off", label: "Off", Icon: BellOff },
    { value: "message", label: "Message", Icon: MessageSquare },
    { value: "ping", label: "Ping you", Icon: AtSign },
  ];
  const FEED_ICON: Record<FeedItem["kind"], Component> = {
    macro: Play,
    log: FileText,
    roblox: Gamepad,
    biome: CloudSun,
    aura: Astroid,
    connection: Wifi,
    merchant: Store,
    fishing: FishingHook,
    afk: Footprints,
    daily: Gift,
    pop: FlaskConical,
    chore: CircleAlert,
    select: Compass,
    item: Package,
  };

  // Underlined tabs; the active one in the accent.
  const TAB = "flex-none px-0 after:h-px after:bg-primary data-active:text-accent-bright";

  let theme = $state(currentTheme());
  // app.html paints from the colours saved last time; refresh them in case a palette changed since
  applyTheme(currentTheme());
  const themeInfo = $derived(themeById(theme));

  let status = $state<Status | null>(null);
  let config = $state<Config | null>(null);
  let biomes = $state<BiomeInfo[]>([]);
  let merchants = $state<MerchantInfo[]>([]);
  let tab = $state("status");
  // Which way the pages slide: to a tab further right, the new page comes from the right.
  const ORDER = ["status", "alerts", "fishing", "items", "settings", "credits"];
  let dir = $state(1);
  let shown = "status";
  function turnTo(next: string) {
    dir = ORDER.indexOf(next) >= ORDER.indexOf(shown) ? 1 : -1;
    shown = next;
  }
  let reducedMotion = $state(reduced());
  let error = $state("");
  // a newer version on GitHub, if the updater found one
  let update = $state<string | null>(null);
  let updating = $state(false);

  async function installUpdate() {
    updating = true;
    error = "";
    try {
      await api.installUpdate(); // closes and restarts the app when it works
    } catch (e) {
      error = String(e);
      updating = false;
    }
  }
  let testState = $state<"" | "sending" | "ok" | string>("");
  let now = $state(Date.now());

  // Biomes tab: the locked @everyone biomes go last, since they can't be changed.
  const alertBiomes = $derived([...biomes.filter((b) => !b.locked), ...biomes.filter((b) => b.locked)]);

  const halves = <T,>(list: T[]): [T[], T[]] => {
    const mid = Math.ceil(list.length / 2);
    return [list.slice(0, mid), list.slice(mid)];
  };
  const biomeColumns = $derived(halves(alertBiomes));
  let biomesOpen = $state(false);
  // "11 alerting · 3 ping @everyone"
  const biomeSummary = $derived.by(() => {
    if (!config) return "";
    const on = biomes.filter((b) => (config!.biomes[b.name] ?? "message") !== "off").length;
    const everyone = biomes.filter((b) => b.locked).length;
    return `${on} of ${biomes.length} send alerts · ${everyone} always ping @everyone`;
  });
  const merchantColumns = $derived(halves(merchants));

  const colorOf = (name: string | null) => biomes.find((b) => b.name === name)?.color ?? "#ff69b4";
  // The current biome's colour, tinting the Biome card.
  const tint = $derived(status?.biome ? colorOf(status.biome) : null);

  const uptime = $derived.by(() => {
    if (!status?.started_at) return "";
    const s = Math.max(0, Math.floor((now - status.started_at) / 1000));
    const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
    return h ? `${h}h ${m}m` : `${m}m ${s % 60}s`;
  });

  const counts = $derived(
    Object.entries(status?.biome_counts ?? {})
      .filter(([n]) => n !== "NORMAL")
      .sort((a, b) => b[1] - a[1]),
  );

  const webhookOk = $derived(!!config && WEBHOOK_RE.test(config.webhook_url.replace(/\s/g, "")));

  onMount(() => {
    let unlisten: (() => void) | undefined;
    let unlistenUpdate: (() => void) | undefined;
    (async () => {
      api.updateAvailable().then((v) => (update = v));
      unlistenUpdate = await api.onUpdate((v) => (update = v));
      [biomes, merchants, config, status] = await Promise.all([
        api.biomes(),
        api.merchants(),
        api.getConfig(),
        api.getStatus(),
      ]);
      unlisten = await api.onStatus((s) => (status = s));
      // The window starts hidden (tauri.conf.json): show it once this has drawn with the
      // settings in, so there's no blank flash and no main screen before the setup wizard.
      await tick();
      requestAnimationFrame(() => getCurrentWindow().show());
    })();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => {
      unlisten?.();
      unlistenUpdate?.();
      clearInterval(timer);
    };
  });

  // Save shortly after any settings change.
  let saveTimer: ReturnType<typeof setTimeout>;
  function save() {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(async () => {
      if (!config) return;
      try {
        const saved = await api.saveConfig($state.snapshot(config));
        config.webhook_url = saved.webhook_url;
        config.discord_user_id = saved.discord_user_id;
      } catch (e) {
        error = String(e);
      }
    }, 400);
  }

  /** Start, or pause (alerts stop, the app stays open). */
  async function setRunning(on: boolean) {
    if (!status) return;
    error = "";
    try {
      clearTimeout(saveTimer);
      if (config) await api.saveConfig($state.snapshot(config));
      status = await api.setRunning(on);
    } catch (e) {
      error = String(e);
      if (on) tab = "settings";
    }
  }

  /** Stop: closes the app (saying so on Discord first if it was running). */
  let quitting = $state(false);
  async function quit() {
    quitting = true;
    clearTimeout(saveTimer);
    try {
      if (config) await api.saveConfig($state.snapshot(config));
    } catch {}
    await api.quit();
  }

  // Private server link check for the Settings tab.
  let serverError = $state<string | null>(null);
  $effect(() => {
    const url = config?.private_server ?? "";
    const t = setTimeout(async () => (serverError = url.trim() ? await api.checkPrivateServer(url) : "Required"), 250);
    return () => clearTimeout(t);
  });

  async function finishSetup(start: boolean) {
    if (!config) return;
    theme = currentTheme(); // picked during setup
    try {
      config = await api.saveConfig($state.snapshot(config));
      tab = "status";
      if (start) status = await api.setRunning(true);
    } catch (e) {
      error = String(e);
    }
  }

  async function rerunSetup() {
    if (!config) return;
    if (status?.running) status = await api.setRunning(false);
    config.setup_done = false;
  }

  async function test() {
    if (!config) return;
    testState = "sending";
    try {
      await api.testWebhook(config.webhook_url, config.discord_user_id);
      testState = "ok";
    } catch (e) {
      testState = String(e);
    }
  }

  const time = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
</script>

{#snippet notify(value: Notify, set: (v: Notify) => void)}
  <ToggleGroup.Root
    type="single"
    variant="outline"
    size="sm"
    {value}
    onValueChange={(v) => {
      if (v) {
        set(v as Notify);
        save();
      }
    }}
  >
    {#each NOTIFY as n (n.value)}
      <ToggleGroup.Item value={n.value} title={n.label} aria-label={n.label} class="px-2">
        <n.Icon class="size-3.5" />
      </ToggleGroup.Item>
    {/each}
  </ToggleGroup.Root>
{/snippet}

{#snippet swatch(t: Theme)}
  <span class="ring-foreground/40 flex size-3.5 shrink-0 ring-1" style="background:{t.palette.bg}">
    <span class="m-auto size-1.5" style="background:{t.palette.accent}"></span>
  </span>
{/snippet}

{#snippet legend()}
  <div class="text-muted-foreground flex items-center gap-3 pt-1 pb-2 text-xs">
    {#each NOTIFY as n (n.value)}
      <span class="flex items-center gap-1"><n.Icon class="size-3" />{n.label}</span>
    {/each}
  </div>
{/snippet}

{#snippet stat(Icon: Component, label: string, body: import("svelte").Snippet)}
  <div class="panel flex min-w-0 items-center gap-2.5 px-3 py-2">
    <Icon class="text-muted-foreground size-4 shrink-0" />
    <div class="min-w-0">
      <div class="text-muted-foreground text-[11px] leading-tight">{label}</div>
      <div class="truncate text-sm font-medium">{@render body()}</div>
    </div>
  </div>
{/snippet}

<div class="relative h-screen overflow-hidden">
{#if config && !config.setup_done}
  <div class="absolute inset-0" in:drift={{ y: -48, delay: 120 }} out:drift={{ y: -48 }}>
  <Wizard bind:config {biomes} onfinish={finishSetup} />
  </div>
{:else}
  <div class="absolute inset-0 flex flex-col" in:drift={{ y: 48, delay: 120 }} out:drift={{ y: 48 }}>
    <header class="flex items-center gap-2 px-4 pt-3.5 pb-2.5">
      <img src="/icon.png" alt="" class="size-5" />
      <span class="text-sm font-semibold">stellar <span class="text-primary">macro</span></span>
      <div class="ml-auto flex items-center gap-2">
        {#if update}
          <Button variant="outline" size="sm" class="h-6 gap-1.5 px-2 text-xs" disabled={updating} onclick={installUpdate}
            title="Downloads v{update}, installs it and restarts stellar macro">
            <Download class="size-3.5" />{updating ? "Updating…" : `Update to v${update}`}
          </Button>
        {/if}
        {#if status}
          <Badge variant="secondary" class="gap-1.5 font-normal">
            <span class="size-1.5 {status.running ? 'animate-pulse bg-[#57F287]' : 'bg-[#ED4245]'}"></span>
            {status.running ? uptime : "Stopped"}
          </Badge>
        {/if}
      </div>
    </header>

    {#if error}
      <div class="text-destructive bg-destructive/10 mx-4 mb-2 rounded-md px-3 py-2 text-xs">{error}</div>
    {/if}

    <Tabs.Root bind:value={tab} onValueChange={turnTo} class="flex min-h-0 flex-1 flex-col px-4">
      <Tabs.List variant="line" class="mb-1 w-full justify-between">
        <Tabs.Trigger value="status" class={TAB}><Activity /> Status</Tabs.Trigger>
        <Tabs.Trigger value="alerts" class={TAB}><Bell /> Alerts</Tabs.Trigger>
        <Tabs.Trigger value="fishing" class={TAB}><FishingHook /> Fishing</Tabs.Trigger>
        <Tabs.Trigger value="items" class={TAB}><Package /> Items</Tabs.Trigger>
        <Tabs.Trigger value="settings" class={TAB}><Settings /> Settings</Tabs.Trigger>
        <Tabs.Trigger value="credits" class={TAB}><Heart /> Credits</Tabs.Trigger>
      </Tabs.List>

      <!-- Status -->
      <div class="grid min-h-0 flex-1 overflow-hidden">
      {#key tab}
      <div class="col-start-1 row-start-1 flex min-h-0 flex-col" in:pan={{ from: dir }} out:pan={{ from: -dir }}>
      {#if tab === "status"}
      <div class="flex min-h-0 flex-1 flex-col gap-2 pt-1 text-sm">
        {#if status}
          <div class="grid grid-cols-3 gap-2">
            {#snippet auraBody()}{status?.aura ?? "—"}{/snippet}
            {#snippet alertsBody()}<span class="tabular-nums">{status?.alerts_sent ?? 0}</span>{/snippet}
            <div
              class="biome-card panel relative flex min-w-0 items-center gap-2.5 overflow-hidden px-3 py-2"
              style={tint
                ? `background: color-mix(in oklab, ${tint} 14%, var(--card)); border-color: color-mix(in oklab, ${tint} 40%, var(--border));`
                : ""}
            >
              <span class="absolute inset-y-0 left-0 w-1" style="background:{tint ?? 'transparent'}"></span>
              <CloudSun class="text-muted-foreground size-4 shrink-0" />
              <div class="min-w-0">
                <div class="text-muted-foreground text-[11px] leading-tight">Biome</div>
                <div class="truncate text-sm font-medium">{status.biome ? title(status.biome) : "—"}</div>
              </div>
            </div>
            {@render stat(Astroid, "Aura", auraBody)}
            {@render stat(Send, "Alerts sent", alertsBody)}
          </div>

          {#if counts.length}
            <div class="flex flex-wrap gap-1">
              {#each counts as [name, n] (name)}
                <Badge variant="outline" class="bg-card gap-1.5 font-normal">
                  <span class="size-1.5" style="background:{colorOf(name)}"></span>
                  {title(name)} <span class="text-muted-foreground tabular-nums">×{n}</span>
                </Badge>
              {/each}
            </div>
          {/if}

          <div class="panel flex min-h-0 flex-1 flex-col">
            <ScrollArea class="min-h-0 flex-1">
              <div class="flex flex-col py-1">
                {#each status.feed as item}
                  {@const Icon = FEED_ICON[item.kind] ?? Activity}
                  <div class="hover:bg-muted/50 flex items-start gap-2 px-3 py-1 text-[13px]">
                    <Icon class="text-muted-foreground mt-[3px] size-3.5 shrink-0" />
                    <span class="min-w-0 flex-1 break-words">{item.text}</span>
                    <span class="text-muted-foreground shrink-0 text-[11px] leading-5 tabular-nums">{time(item.at)}</span>
                  </div>
                {:else}
                  <div class="text-muted-foreground flex flex-col items-center gap-2 py-10 text-center text-sm">
                    <Gamepad class="size-5" />
                    Open Roblox and join Sol's RNG.
                  </div>
                {/each}
              </div>
            </ScrollArea>
          </div>
        {/if}
      </div>

      <!-- Alerts: biomes (in a popup), merchants, the rest -->
      {:else if tab === "alerts"}
      <div class="min-h-0 flex-1 text-sm">
        {#if config}
          <ScrollArea class="h-full">
            {@render legend()}
            <div class="flex flex-col gap-3 pb-1">
            <div class="panel flex items-center gap-3 px-3 py-2">
              <CloudSun class="text-muted-foreground size-4 shrink-0" />
              <div class="min-w-0">
                <div class="text-sm">Biomes</div>
                <div class="text-muted-foreground text-xs">{biomeSummary}</div>
              </div>
              <Dialog.Root bind:open={biomesOpen}>
                <Dialog.Trigger>
                  {#snippet child({ props })}
                    <Button {...props} variant="outline" size="sm" class="ml-auto"><SlidersHorizontal /> Edit</Button>
                  {/snippet}
                </Dialog.Trigger>
                <Dialog.Content class="w-[calc(100vw-2rem)] max-w-none gap-3 p-4 sm:max-w-none">
                  <Dialog.Header>
                    <Dialog.Title>Biome alerts</Dialog.Title>
                  </Dialog.Header>
                  {@render legend()}
                  <ScrollArea class="max-h-[260px]">
                    <div class="panel grid grid-cols-2 gap-x-5 px-3 py-0.5">
                      {#each biomeColumns as column, c (c)}
                      <div class="divide-y">
                      {#each column as b (b.name)}
                        <div class="flex items-center justify-between py-1">
                          <span class="flex items-center gap-2 text-sm">
                            <span class="size-2" style="background:{b.color}"></span>
                            {choiceName(b.name)}
                          </span>
                          {#if b.locked}
                            <span
                              class="text-muted-foreground flex h-8 items-center gap-1.5 px-2 text-xs"
                              title="Rare biome: always pings @everyone"
                            >
                              <Megaphone class="size-3.5" />@everyone<Lock class="size-3" />
                            </span>
                          {:else}
                            {@render notify(config.biomes[b.name] ?? "message", (v) => (config!.biomes[b.name] = v))}
                          {/if}
                        </div>
                      {/each}
                      </div>
                      {/each}
                    </div>
                  </ScrollArea>
                </Dialog.Content>
              </Dialog.Root>
            </div>
            <div>
              <div class="eyebrow mb-1.5">Merchants</div>
            <div class="panel grid grid-cols-2 gap-x-5 px-3 py-0.5">
              {#each merchantColumns as column, c (c)}
                <div class="divide-y">
                  {#each column as m (m.name)}
                    <div class="flex items-center justify-between py-1">
                      <span class="flex items-center gap-2 text-sm">
                        <span class="size-2" style="background:{m.color}"></span>
                        {m.title}
                      </span>
                      {@render notify(config.merchants[m.name] ?? "message", (v) => (config!.merchants[m.name] = v))}
                    </div>
                  {/each}
                </div>
              {/each}
            </div>
            <p class="text-muted-foreground mt-1.5 text-xs leading-relaxed">
              To catch every visit, tracked merchants' animations are blocked in Roblox's cache, so they stand still in
              game. Set all to Off or close the app to restore them.
            </p>
            </div>
            <div>
              <div class="eyebrow mb-1.5">Other</div>
            <div class="panel grid grid-cols-2 gap-x-5 px-3 py-0.5">
              <div class="divide-y">
              <div class="flex items-center justify-between py-1">
                <span class="flex items-center gap-2 text-sm"><Astroid class="text-muted-foreground size-3.5" />Aura equipped</span>
                {@render notify(config.aura, (v) => (config!.aura = v))}
              </div>
              <div class="flex items-center justify-between py-1">
                <span class="flex items-center gap-2 text-sm"><Wifi class="text-muted-foreground size-3.5" />Disconnects</span>
                {@render notify(config.connection, (v) => (config!.connection = v))}
              </div>
              </div>
              <div class="flex items-center justify-between self-start py-2">
                <Label for="ended" class="gap-2 font-normal"><CloudSun class="text-muted-foreground size-3.5" />Biome ended message</Label>
                <Switch id="ended" bind:checked={config.biome_ended} onCheckedChange={save} />
              </div>
            </div>
            </div>
            </div>
          </ScrollArea>
        {/if}
      </div>

      <!-- Fishing -->
      {:else if tab === "fishing"}
      <div class="flex min-h-0 flex-1 flex-col text-sm">
        <Fishing {status} bind:config {save} />
      </div>

      <!-- Items -->
      {:else if tab === "items"}
      <div class="flex min-h-0 flex-1 flex-col pt-1 text-sm">
        <Items {status} bind:config {biomes} {merchants} {save} />
      </div>

      <!-- Settings -->
      {:else if tab === "settings"}
      <div class="flex min-h-0 flex-1 flex-col gap-2 pt-1 text-sm">
        {#if config}
          <div class="panel grid grid-cols-2 content-start gap-x-4 gap-y-3 p-3">
          <div class="flex flex-col gap-1.5">
            <Label for="webhook" class="gap-1.5"><Link class="text-muted-foreground size-3.5" />Discord webhook</Label>
            <div class="flex gap-2">
              <Input id="webhook" placeholder="https://discord.com/api/webhooks/..." spellcheck="false"
                bind:value={config.webhook_url} oninput={() => { save(); testState = ""; }}
                aria-invalid={!!config.webhook_url && !webhookOk} />
              <Button variant="outline" onclick={test} disabled={!webhookOk || testState === "sending"}>
                {#if testState === "ok"}<Check />{:else}<Send />{/if}
                Test
              </Button>
            </div>
            {#if testState && testState !== "sending" && testState !== "ok"}
              <p class="text-destructive text-xs">{testState}</p>
            {:else if config.webhook_url && !webhookOk}
              <p class="text-destructive text-xs">Not a Discord webhook URL.</p>
            {/if}
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="ps" class="gap-1.5"><Server class="text-muted-foreground size-3.5" />Private server link</Label>
            <div class="relative">
              <Input id="ps" placeholder="https://www.roblox.com/share?code=..." spellcheck="false" class="pr-8"
                bind:value={config.private_server} oninput={save}
                aria-invalid={!!serverError && !!config.private_server} />
              {#if config.private_server && !serverError}
                <Check class="absolute top-1/2 right-2.5 size-4 -translate-y-1/2 text-emerald-500" />
              {/if}
            </div>
            {#if serverError && config.private_server}
              <p class="text-destructive text-xs">{serverError}.</p>
            {/if}
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="uid" class="gap-1.5">
              <AtSign class="text-muted-foreground size-3.5" />Discord user ID
              <span class="text-muted-foreground font-normal">(optional)</span>
            </Label>
            <Input id="uid" inputmode="numeric" placeholder="Needed for Ping you alerts"
              bind:value={config.discord_user_id} oninput={save} />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label class="gap-1.5"><Palette class="text-muted-foreground size-3.5" />Theme</Label>
            <Select.Root type="single" bind:value={theme} onValueChange={applyTheme}>
              <Select.Trigger size="sm" class="w-full text-sm">
                {@render swatch(themeInfo)}{themeInfo.name}
              </Select.Trigger>
              <Select.Content side="bottom" avoidCollisions={false} class="max-h-[min(13rem,var(--bits-select-content-available-height))] text-sm">
                {#each THEMES as t (t.id)}
                  <Select.Item value={t.id} label={t.name} class="py-1 text-sm">{@render swatch(t)}{t.name}</Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
          </div>
          </div>
          <div class="panel flex items-center gap-6 px-3 py-2.5">
            <span class="eyebrow">In game</span>
            <Label for="rejoin" class="gap-2 font-normal {config.clickless ? 'opacity-50' : ''}" title="Rejoin your private server after a disconnect, Roblox closing, or fishing getting stuck">
              <RefreshCw class="text-muted-foreground size-3.5" />Auto-rejoin
              <Switch id="rejoin" bind:checked={config.auto_rejoin} disabled={config.clickless} onCheckedChange={save} />
            </Label>
            <Label for="afk" class="gap-2 font-normal {config.clickless ? 'opacity-50' : ''}" title="Jumps every 10 minutes while the macro runs and isn't fishing, so Roblox doesn't kick you for idling">
              <Footprints class="text-muted-foreground size-3.5" />Anti-AFK
              <Switch id="afk" bind:checked={config.anti_afk} disabled={config.clickless} onCheckedChange={save} />
            </Label>
            <Label for="daily" class="gap-2 font-normal {config.clickless ? 'opacity-50' : ''}" title="Claims daily rewards just after midnight UK time, and after joining a server">
              <Gift class="text-muted-foreground size-3.5" />Daily rewards
              <Switch id="daily" bind:checked={config.daily_rewards} disabled={config.clickless} onCheckedChange={save} />
            </Label>
          </div>
          <div class="flex items-center gap-5">
            <Button variant="ghost" size="sm" class="text-muted-foreground" onclick={rerunSetup}>
              <RotateCcw /> Run setup again
            </Button>
            <Label for="clickless" class="ml-auto gap-2 font-normal" title="Never touches your keyboard or mouse: no fishing, auto-rejoin, anti-AFK, daily rewards or auto pop. Alerts still work.">
              <MousePointerBan class="text-muted-foreground size-3.5" />Clickless
              <Switch id="clickless" bind:checked={config.clickless} onCheckedChange={save} />
            </Label>
            <Label for="motion" class="gap-2 font-normal">
              <Gauge class="text-muted-foreground size-3.5" />Reduced animations
              <Switch id="motion" bind:checked={reducedMotion} onCheckedChange={setReduced} />
            </Label>
          </div>
        {/if}
      </div>

      <!-- Credits -->
      {:else if tab === "credits"}
      <div class="flex min-h-0 flex-1 flex-col pt-1 text-sm">
        <Credits />
      </div>
      {/if}
      </div>
      {/key}
      </div>
    </Tabs.Root>

    {#if status}
      <footer class="px-4 pt-2.5 pb-4">
        <div class="grid grid-cols-[2fr_1fr_1fr] gap-2">
          <Button disabled={status.running || quitting} onclick={() => setRunning(true)} title="Start (F1)"><Play /> Start</Button>
          <Button variant="secondary" class="hover:bg-[color-mix(in_srgb,#FEE75C_8%,var(--secondary))] hover:text-[color-mix(in_srgb,#FEE75C_55%,var(--foreground))]" disabled={!status.running || quitting} onclick={() => setRunning(false)} title="Pause (F2)">
            <Pause /> Pause
          </Button>
          <Button variant="secondary" class="hover:bg-[color-mix(in_srgb,#ED4245_8%,var(--secondary))] hover:text-[color-mix(in_srgb,#ED4245_55%,var(--foreground))]" disabled={quitting} onclick={quit} title="Close stellar macro">
            <Square /> {quitting ? "Stopping..." : "Stop"}
          </Button>
        </div>
      </footer>
    {/if}
  </div>
{/if}
</div>

<style>
  .biome-card {
    transition:
      background-color 500ms ease,
      border-color 500ms ease;
  }
</style>
