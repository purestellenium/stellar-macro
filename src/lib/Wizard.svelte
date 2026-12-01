<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import { backOut } from "svelte/easing";
  import { pan } from "$lib/motion";
  import { THEMES, applyTheme, currentTheme } from "$lib/themes";
  import { api, WEBHOOK_RE, title, type BiomeInfo, type Config, type MerchantInfo, type Notify } from "$lib/api";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Label } from "$lib/components/ui/label";
  import * as RadioGroup from "$lib/components/ui/radio-group";
  import { Switch } from "$lib/components/ui/switch";
  import Check from "@lucide/svelte/icons/check";
  import Send from "@lucide/svelte/icons/send";
  import ArrowRight from "@lucide/svelte/icons/arrow-right";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Info from "@lucide/svelte/icons/info";
  import Play from "@lucide/svelte/icons/play";

  let {
    config = $bindable(),
    biomes,
    onfinish,
  }: { config: Config; biomes: BiomeInfo[]; onfinish: (start: boolean) => void } = $props();

  const STEPS = ["welcome", "webhook", "server", "pings", "control", "merchants", "buy", "theme", "done"] as const;
  /** The steps that ask for something, shown as progress dots. */
  const ASKS = ["webhook", "server", "pings", "control", "merchants", "buy", "theme"] as const;
  /** The steps this time round: what to buy only with auto merchant on. */
  const steps = $derived(STEPS.filter((s) => s !== "buy" || (config.auto_merchant && !config.clickless)));
  const asks = $derived(ASKS.filter((s) => steps.includes(s)));

  let step = $state(0);
  let theme = $state(currentTheme());
  function pickTheme(id: string) {
    theme = id;
    applyTheme(id);
  }
  let dir = $state(1);
  let test = $state<"" | "sending" | "ok" | string>("");
  let serverError = $state<string | null>(null);
  let serverChecked = $state("");
  let preset = $state<"all" | "rare">(
    !config.setup_done || Object.entries(config.biomes).some(([n, v]) => v === "message" && n !== "NORMAL")
      ? "all"
      : "rare",
  );

  /** What the macro does with your mouse and keyboard, each with its own switch. */
  const HANDS = [
    ["auto_rejoin", "Auto rejoin", "Rejoins your server after a disconnect or crash."],
    ["anti_afk", "Anti-AFK", "Jumps every 10 minutes so you aren't kicked for idling."],
    ["daily_rewards", "Daily rewards", "Claims them after joining and at the daily reset."],
  ] as const;

  let merchants = $state<MerchantInfo[]>([]);
  api.merchants().then((m) => (merchants = m)).catch(() => {});
  /** What a merchant's alert is when switched on here: what it was, or its usual. */
  const usual = (name: string): Notify => (name === "Jester" ? "ping" : "message");
  const alertOn = (name: string) => (config.merchants[name] ?? "off") !== "off";
  function setAlert(name: string, on: boolean) {
    config.merchants = { ...config.merchants, [name]: on ? usual(name) : "off" };
  }
  /** What each merchant sells, as named in the shop, and what's picked to start with. */
  const SELLS: Record<string, { items: string[]; starter: string[] }> = {
    Mari: {
      items: ["Void Coin", "Lucky Penny", "Gear A", "Gear B", "Mixed Potion", "Lucky Potion", "Lucky Potion L",
        "Lucky Potion XL", "Speed Potion", "Speed Potion L", "Speed Potion XL", "Fortune Spoid I",
        "Fortune Spoid II", "Fortune Spoid III"],
      starter: ["Void Coin", "Lucky Penny", "Fortune Spoid III"],
    },
    Jester: {
      items: ["Oblivion Potion", "Heavenly Potion", "Potion of Bound", "Strange Potion I", "Strange Potion II",
        "Random Potion Sack", "Stella's Star", "Stella's Candle", "Rune of Wind", "Rune of Frost",
        "Rune of Rainstorm", "Rune of Hell", "Rune of Galaxy", "Rune of Corruption", "Rune of Nothing",
        "Rune of Everything", "Merchant Tracker"],
      starter: ["Oblivion Potion", "Heavenly Potion"],
    },
  };
  const buying = (merchant: string, item: string) => !!config.buy[merchant]?.some((b) => b.name === item);
  function toggleBuy(merchant: string, item: string) {
    const list = config.buy[merchant] ?? [];
    const next = buying(merchant, item) ? list.filter((b) => b.name !== item) : [...list, { name: item, amount: null }];
    const { [merchant]: _, ...rest } = config.buy;
    config.buy = next.length ? { ...rest, [merchant]: next } : rest;
  }
  /** Auto merchant switched on: a starter list for anyone without one. */
  function setAuto(on: boolean) {
    config.auto_merchant = on;
    if (!on) return;
    for (const [name, { starter }] of Object.entries(SELLS)) {
      if (!config.buy[name]?.length) config.buy = { ...config.buy, [name]: starter.map((i) => ({ name: i, amount: null })) };
    }
  }

  const HEADINGS = {
    theme: "How should it look?",
    webhook: "Where should alerts go?",
    server: "Where can people join you?",
    pings: "What should you hear about?",
    control: "Can it use your mouse and keyboard?",
    merchants: "Which merchants?",
    buy: "What should auto merchant buy?",
  };
  const DESCRIPTIONS = {
    theme: "Pick a theme. You can change it any time in Settings.",
    webhook: "Paste a Discord webhook. Alerts are posted to its channel.",
    server: "Paste your private server link. It goes on every biome alert.",
    pings: "You can change any biome later in the Biomes tab.",
    control: "Only while the macro or fishing runs. Pausing stops every click and key press.",
    merchants: "Get an alert when they arrive. You can change this later.",
    buy: "As many as it can of each. Set amounts in the Items tab.",
  };
  const HELP = {
    webhook: "Edit Channel → Integrations → Webhooks → New Webhook → Copy Webhook URL",
    server: "Sol's RNG page → Servers → your private server → Copy link",
  };

  const current = $derived(steps[step]);
  /** Steps with a single field: info on top, the field under it. The rest go side by side. */
  const stacked = $derived(current === "webhook" || current === "server" || current === "buy");
  const webhookOk = $derived(WEBHOOK_RE.test(config.webhook_url.replace(/\s/g, "")));
  const serverOk = $derived(!!config.private_server && serverChecked === config.private_server && serverError === null);
  const canNext = $derived(current === "webhook" ? webhookOk : current === "server" ? serverOk : true);
  const loud = (b: BiomeInfo) => b.locked || b.default === "ping";
  /** The biome shown in the sample alert on the last step. */
  const sample = $derived(biomes.find((b) => b.locked) ?? biomes[0]);

  let checkTimer: ReturnType<typeof setTimeout>;
  $effect(() => {
    const url = config.private_server;
    clearTimeout(checkTimer);
    if (!url.trim()) {
      serverError = null;
      serverChecked = "";
      return;
    }
    checkTimer = setTimeout(async () => {
      serverError = await api.checkPrivateServer(url);
      serverChecked = url;
    }, 250);
  });

  function go(delta: number) {
    if (delta > 0 && !canNext) return;
    dir = delta;
    step = Math.min(steps.length - 1, Math.max(0, step + delta));
  }

  async function sendTest() {
    test = "sending";
    try {
      await api.testWebhook(config.webhook_url, config.discord_user_id);
      test = "ok";
    } catch (e) {
      test = String(e);
    }
  }

  function finish(start: boolean) {
    for (const b of biomes) {
      const v: Notify = b.locked ? "everyone" : preset === "rare" && !loud(b) ? "off" : b.default;
      config.biomes[b.name] = v;
    }
    config.setup_done = true;
    onfinish(start);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key !== "Enter" || (e.target as HTMLElement)?.tagName === "BUTTON") return;
    e.preventDefault();
    if (current === "done") finish(true);
    else go(1);
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="relative flex h-full flex-col overflow-hidden">
  <!-- top bar: progress, only while asking -->
  <div class="flex h-10 shrink-0 items-center px-4">
    {#if asks.includes(current as (typeof ASKS)[number])}
      <div class="absolute left-1/2 flex -translate-x-1/2 gap-1.5" transition:fade={{ duration: 150 }}>
        {#each asks as s (s)}
          <div
            class="h-1.5 transition-all duration-300
              {s === current ? 'bg-primary w-5' : steps.indexOf(s) < step ? 'bg-primary w-1.5' : 'bg-muted w-1.5'}"
          ></div>
        {/each}
      </div>
    {/if}
  </div>

  <div class="grid min-h-0 flex-1 overflow-hidden">
    {#key step}
      <section
        class="col-start-1 row-start-1 flex min-h-0 flex-col items-center justify-center overflow-y-auto px-8"
        in:pan={{ from: dir }}
        out:pan={{ from: -dir }}
      >
        {#if current === "welcome"}
          <img src="/icon.png" alt="" class="mb-4 size-14" in:scale={{ start: 0.6, duration: 600, easing: backOut }} />
          <h1 class="text-3xl font-bold">stellar <span class="text-primary">macro</span></h1>
          <p class="text-muted-foreground mt-2.5 max-w-md text-center text-sm leading-relaxed">
            the all-in-one Sol's RNG macro - with biomes, auras, merchants, fishing, and more.
          </p>
          <div class="mt-6">
            <Button size="lg" onclick={() => go(1)}>Get started <ArrowRight /></Button>
          </div>
          <p class="text-muted-foreground mt-3 text-xs" in:fade={{ delay: 600, duration: 300 }}>Takes about a minute</p>

        {:else if current === "done"}
          <h1 class="flex items-center gap-3 text-3xl font-semibold tracking-tight">
            <span
              class="bg-primary text-primary-foreground flex size-8 items-center justify-center"
              in:scale={{ start: 0.3, duration: 500, delay: 250, easing: backOut }}
            >
              <Check class="size-5" strokeWidth={2.5} />
            </span>
            You're all set
          </h1>
          <p class="text-muted-foreground mt-2 text-center text-sm">
            Keep stellar macro open while you play. Next time {title(sample.name)} shows up, you'll get this:
          </p>

          <div class="mt-4 grid w-full max-w-xl grid-cols-[minmax(0,1fr)_12rem] items-center gap-5">
          <!-- what an alert looks like in Discord -->
          <div>
            <div class="text-muted-foreground mb-1 text-xs">@everyone</div>
            <div class="bg-card border-border flex border">
              <div class="w-1 shrink-0" style="background:{sample.color}"></div>
              <div class="flex min-w-0 flex-1 gap-3 p-3">
                <div class="min-w-0 flex-1">
                  <div class="text-muted-foreground text-[11px]">just now</div>
                  <div class="text-base font-semibold">Biome Started - {title(sample.name)}</div>
                  <div class="text-muted-foreground mt-0.5 text-xs">Previous: <b class="text-foreground">NORMAL</b></div>
                  <div class="bg-muted mt-2 inline-flex rounded px-2 py-0.5 text-xs font-medium">Join server</div>
                </div>
                <img
                  src="/biome/{sample.name.replace(/ /g, '_')}.png"
                  alt=""
                  class="size-14 shrink-0 rounded object-cover"
                  onerror={(e) => ((e.currentTarget as HTMLImageElement).style.display = "none")}
                />
              </div>
            </div>
          </div>

          <ul class="text-muted-foreground list-disc space-y-1.5 pl-4 text-xs leading-relaxed">
            {#if !config.clickless}
              <li>Keep Roblox open, not minimised. Behind other windows is fine.</li>
              <li>F3 stops fishing. Pausing stops every click and key press.</li>
              <li>Clickless mode (alerts only) is at the bottom of the main screen.</li>
            {:else}
              <li>Clickless mode is on: alerts only. Its switch is at the bottom of the main screen.</li>
              <li>Fishing, auto merchant and items need it off.</li>
            {/if}
          </ul>
          </div>

        {:else}
          <!-- what and why on the left, the options on the right (or above and below, for one field) -->
          <div
            class={stacked
              ? `flex w-full flex-col ${current === "buy" ? "gap-3" : "max-w-md gap-6"}`
              : "grid w-full grid-cols-[11rem_minmax(0,1fr)] items-center gap-6"}
          >
            <div class="flex flex-col">
              <h1 class="{stacked && current !== 'buy' ? 'text-2xl' : 'text-xl leading-tight'} font-semibold tracking-tight">{HEADINGS[current]}</h1>
              <p class="text-muted-foreground {stacked ? 'mt-1.5' : 'mt-2 leading-relaxed'} text-sm">{DESCRIPTIONS[current]}</p>
              {#if !stacked && current in HELP}
                <p class="text-muted-foreground mt-3 flex min-w-0 gap-1.5 text-xs leading-relaxed">
                  <Info class="mt-px size-3.5 shrink-0" />
                  <span>{HELP[current as keyof typeof HELP]}</span>
                </p>
              {/if}
            </div>

            <div>
              {#if current === "webhook"}
                <div class="flex gap-2">
                  <Input
                    placeholder="https://discord.com/api/webhooks/..."
                    spellcheck="false"
                    autofocus
                    bind:value={config.webhook_url}
                    oninput={() => (test = "")}
                    aria-invalid={!!config.webhook_url && !webhookOk}
                  />
                  <Button variant="outline" onclick={sendTest} disabled={!webhookOk || test === "sending"}>
                    {#if test === "ok"}<Check />{:else}<Send />{/if}
                    {test === "sending" ? "Sending..." : "Test"}
                  </Button>
                </div>
                <p class="mt-2 min-h-4 text-xs">
                  {#if test === "ok"}
                    <span class="text-emerald-600 dark:text-emerald-400">Sent. Check the channel.</span>
                  {:else if test && test !== "sending"}
                    <span class="text-destructive">{test}</span>
                  {:else if config.webhook_url && !webhookOk}
                    <span class="text-destructive">Not a Discord webhook URL.</span>
                  {/if}
                </p>

              {:else if current === "server"}
                <Input
                  placeholder="https://www.roblox.com/share?code=..."
                  spellcheck="false"
                  autofocus
                  bind:value={config.private_server}
                  aria-invalid={!!serverError && serverChecked === config.private_server}
                />
                <p class="mt-2 min-h-4 text-xs">
                  {#if serverOk}
                    <span class="text-emerald-600 dark:text-emerald-400">Looks right.</span>
                  {:else if serverError && serverChecked === config.private_server}
                    <span class="text-destructive">{serverError}.</span>
                  {/if}
                </p>

              {:else if current === "control"}
                <div class="flex flex-col gap-2 {config.clickless ? 'opacity-50' : ''}">
                  {#each HANDS as [key, head, body] (key)}
                    <Label for="w-{key}" class="items-start gap-2.5 font-normal">
                      <Switch id="w-{key}" class="mt-px" bind:checked={config[key]} disabled={config.clickless} />
                      <span class="flex flex-col gap-0.5">
                        <span class="text-sm">{head}</span>
                        <span class="text-muted-foreground text-xs leading-relaxed">{body}</span>
                      </span>
                    </Label>
                  {/each}
                </div>
                <Label for="w-clickless" class="mt-3 items-start gap-2.5 border-t pt-3 font-normal">
                  <Switch id="w-clickless" class="mt-px" bind:checked={config.clickless} />
                  <span class="flex flex-col gap-0.5">
                    <span class="text-sm">Clickless mode</span>
                    <span class="text-muted-foreground text-xs leading-relaxed">
                      Alerts only. Fishing, auto merchant and items need it off.
                    </span>
                  </span>
                </Label>

              {:else if current === "merchants"}
                <div class="flex flex-col gap-1.5">
                  {#each merchants as m (m.name)}
                    <Label for="m-{m.name}" class="gap-2.5 font-normal">
                      <span class="size-2 shrink-0" style="background:{m.color}"></span>
                      <span class="w-14 text-sm">{m.title}</span>
                      <Switch id="m-{m.name}" checked={alertOn(m.name)} onCheckedChange={(v) => setAlert(m.name, v)} />
                    </Label>
                  {/each}
                </div>
                <Label for="w-auto" class="mt-3 gap-2.5 border-t pt-3 font-normal {config.clickless ? 'opacity-50' : ''}">
                  <Switch id="w-auto" checked={config.auto_merchant} onCheckedChange={setAuto} disabled={config.clickless} />
                  <span class="text-sm">Auto merchant</span>
                </Label>
                <p class="text-muted-foreground mt-1.5 text-xs leading-relaxed">
                  {#if config.clickless}
                    Needs your mouse and keyboard, so it's off in clickless mode.
                  {:else}
                    Uses a Merchant Teleporter when Mari or Jester arrives and buys what you pick{config.auto_merchant ? " next" : ""}.
                  {/if}
                </p>

              {:else if current === "buy"}
                <div class="flex flex-col gap-2">
                  {#each Object.entries(SELLS) as [name, { items }] (name)}
                    {@const m = merchants.find((x) => x.name === name)}
                    <div>
                      <div class="mb-1 flex items-center gap-1.5 text-xs font-medium">
                        <span class="size-2 shrink-0" style="background:{m?.color ?? 'currentColor'}"></span>{name}
                      </div>
                      <div class="flex flex-wrap gap-1">
                        {#each items as item (item)}
                          <button
                            class="flex h-6 items-center gap-1 border px-1.5 text-xs transition-colors
                              {buying(name, item) ? 'border-primary bg-accent text-accent-bright' : 'text-muted-foreground hover:bg-accent'}"
                            aria-pressed={buying(name, item)}
                            onclick={() => toggleBuy(name, item)}
                          >
                            {#if buying(name, item)}<Check class="size-3" />{/if}{item}
                          </button>
                        {/each}
                      </div>
                    </div>
                  {/each}
                </div>

              {:else if current === "theme"}
                <div class="grid grid-cols-3 gap-1.5">
                  {#each THEMES as t (t.id)}
                    <button
                      class="flex items-center gap-2 border px-2.5 py-1.5 text-left text-xs transition-colors
                        {theme === t.id ? 'border-primary text-accent-bright bg-accent' : 'text-muted-foreground hover:bg-accent'}"
                      onclick={() => pickTheme(t.id)}
                    >
                      <span class="ring-foreground/40 flex size-4 shrink-0 ring-1" style="background:{t.palette.bg}">
                        <span class="m-auto size-2" style="background:{t.palette.accent}"></span>
                      </span>
                      <span class="truncate">{t.name}</span>
                    </button>
                  {/each}
                </div>

              {:else if current === "pings"}
                <RadioGroup.Root bind:value={preset} class="grid gap-2">
                  {#each [["all", "All biomes", "A message for every biome; rare ones ping."], ["rare", "Rare only", "Just the rare biomes, with pings."]] as [value, head, body] (value)}
                    <Label
                      for={value}
                      class="has-[[data-state=checked]]:border-primary has-[[data-state=checked]]:bg-accent flex cursor-pointer flex-col items-start gap-0.5 rounded-lg border px-3 py-2 font-normal transition-colors"
                    >
                      <span class="flex items-center gap-2 text-sm font-medium">
                        <RadioGroup.Item {value} id={value} />{head}
                      </span>
                      <span class="text-muted-foreground text-xs leading-relaxed">{body}</span>
                    </Label>
                  {/each}
                </RadioGroup.Root>
                <div class="mt-3 flex flex-col gap-1.5">
                  <Label for="uid" class="text-xs">
                    Discord user ID <span class="text-muted-foreground font-normal">(optional, for pings)</span>
                  </Label>
                  <Input
                    id="uid"
                    inputmode="numeric"
                    placeholder="Leave empty to get messages instead"
                    bind:value={config.discord_user_id}
                  />
                </div>
              {/if}
              {#if stacked && current in HELP}
                <p class="text-muted-foreground mt-4 flex min-w-0 gap-1.5 text-xs leading-relaxed">
                  <Info class="mt-px size-3.5 shrink-0" />
                  <span>{HELP[current as keyof typeof HELP]}</span>
                </p>
              {/if}
            </div>
          </div>
        {/if}
      </section>
    {/key}
  </div>

  <!-- the same place on every step after the welcome: Back left, forward right -->
  <div class="flex h-14 shrink-0 items-center gap-2 px-6">
    {#if step > 0}
      <Button variant="ghost" class="text-muted-foreground" onclick={() => go(-1)}><ArrowLeft /> Back</Button>
    {/if}
    <div class="ml-auto flex items-center gap-2">
      {#if current === "done"}
        <Button variant="ghost" onclick={() => finish(false)}>Not yet</Button>
        <Button onclick={() => finish(true)}><Play /> Start macro</Button>
      {:else if current !== "welcome"}
        <Button disabled={!canNext} onclick={() => go(1)}>Next <ArrowRight /></Button>
      {/if}
    </div>
  </div>
</div>
