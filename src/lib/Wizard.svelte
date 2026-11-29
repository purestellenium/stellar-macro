<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import { backOut } from "svelte/easing";
  import { pan } from "$lib/motion";
  import { THEMES, applyTheme, currentTheme } from "$lib/themes";
  import { api, WEBHOOK_RE, title, type BiomeInfo, type Config, type Notify } from "$lib/api";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Label } from "$lib/components/ui/label";
  import * as RadioGroup from "$lib/components/ui/radio-group";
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

  const STEPS = ["welcome", "webhook", "server", "pings", "theme", "done"] as const;
  /** The steps that ask for something, shown as progress dots. */
  const ASKS = ["webhook", "server", "pings", "theme"] as const;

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

  const HEADINGS = {
    theme: "How should it look?",
    webhook: "Where should alerts go?",
    server: "Where can people join you?",
    pings: "What should you hear about?",
  };
  const DESCRIPTIONS = {
    theme: "Pick a theme. You can change it any time in Settings.",
    webhook: "Paste a Discord webhook. Alerts are posted to its channel.",
    server: "Paste your private server link. It goes on every biome alert.",
    pings: "You can change any biome later in the Biomes tab.",
  };
  const HELP = {
    webhook: "Edit Channel → Integrations → Webhooks → New Webhook → Copy Webhook URL",
    server: "Sol's RNG page → Servers → your private server → Copy link",
  };

  const current = $derived(STEPS[step]);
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
    step = Math.min(STEPS.length - 1, Math.max(0, step + delta));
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
  <div class="flex h-12 shrink-0 items-center px-4">
    {#if ASKS.includes(current as (typeof ASKS)[number])}
      <div class="absolute left-1/2 flex -translate-x-1/2 gap-1.5" transition:fade={{ duration: 150 }}>
        {#each ASKS as s (s)}
          <div
            class="h-1.5 transition-all duration-300
              {s === current ? 'bg-primary w-5' : STEPS.indexOf(s) < step ? 'bg-primary w-1.5' : 'bg-muted w-1.5'}"
          ></div>
        {/each}
      </div>
    {/if}
  </div>

  <div class="grid min-h-0 flex-1 overflow-hidden">
    {#key step}
      <section
        class="col-start-1 row-start-1 flex min-h-0 flex-col items-center justify-center overflow-y-auto px-10 pb-2"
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
          <p class="text-muted-foreground mt-2 text-sm">
            Keep stellar macro open while you play. Next time {title(sample.name)} shows up, you'll get this:
          </p>

          <!-- what an alert looks like in Discord -->
          <div class="mt-5 w-full max-w-sm">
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


        {:else}
          <div class="flex w-full max-w-md flex-col">
            <h1 class="text-2xl font-semibold tracking-tight">{HEADINGS[current]}</h1>
            <p class="text-muted-foreground mt-1.5 text-sm">{DESCRIPTIONS[current]}</p>

            <div class="mt-6">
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
                <RadioGroup.Root bind:value={preset} class="grid grid-cols-2 gap-2">
                  {#each [["all", "All biomes", "A message for every biome. Rare ones ping."], ["rare", "Rare only", "Just the rare biomes, with pings."]] as [value, head, body] (value)}
                    <Label
                      for={value}
                      class="has-[[data-state=checked]]:border-primary has-[[data-state=checked]]:bg-accent flex cursor-pointer flex-col items-start gap-1 rounded-lg border p-3 font-normal transition-colors"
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
            </div>

            {#if current in HELP}
              <p class="text-muted-foreground mt-4 flex min-w-0 gap-1.5 text-xs leading-relaxed">
                <Info class="mt-px size-3.5 shrink-0" />
                <span>{HELP[current as keyof typeof HELP]}</span>
              </p>
            {/if}
          </div>
        {/if}
      </section>
    {/key}
  </div>

  <!-- the same place on every step after the welcome: Back left, forward right -->
  <div class="flex h-16 shrink-0 items-center gap-2 px-6">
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
