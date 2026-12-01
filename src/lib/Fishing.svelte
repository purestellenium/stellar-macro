<script lang="ts">
  import { api, type Config, type Status } from "$lib/api";
  import { Switch } from "$lib/components/ui/switch";
  import { Label } from "$lib/components/ui/label";
  import { Button } from "$lib/components/ui/button";
  import * as Dialog from "$lib/components/ui/dialog";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import CircleDollarSign from "@lucide/svelte/icons/circle-dollar-sign";
  import Crown from "@lucide/svelte/icons/crown";
  import Backpack from "@lucide/svelte/icons/backpack";
  import Repeat from "@lucide/svelte/icons/repeat";
  import Fish from "@lucide/svelte/icons/fish";
  import FishOff from "@lucide/svelte/icons/fish-off";
  import FishingHook from "$lib/Hook.svelte";
  import Square from "@lucide/svelte/icons/square";
  import Keyboard from "@lucide/svelte/icons/keyboard";
  import MapPin from "@lucide/svelte/icons/map-pin";
  import Timer from "@lucide/svelte/icons/timer";

  let {
    status,
    config = $bindable(),
    save,
  }: { status: Status | null; config: Config | null; save: () => void } = $props();

  const f = $derived(status?.fishing);
  let error = $state("");
  let busy = $state(false);
  let now = $state(Date.now());

  $effect(() => {
    if (!f?.on) return;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  // every run since the app opened, this one included
  const elapsed = $derived.by(() => {
    const ms = (f?.ran_ms ?? 0) + (f?.started_at ? Math.max(0, now - f.started_at) : 0);
    if (!ms) return "—";
    const s = Math.floor(ms / 1000);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const pad = (n: number) => String(n).padStart(2, "0");
    return h ? `${h}:${pad(m)}:${pad(s % 60)}` : `${m}:${pad(s % 60)}`;
  });

  // fishing clicks and presses keys, so it can't start in clickless mode
  let askClickless = $state(false);

  async function toggle() {
    if (!f?.on && config?.clickless) {
      askClickless = true;
      return;
    }
    busy = true;
    error = "";
    try {
      status = await api.setFishing(!f?.on);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function leaveClickless() {
    if (!config) return;
    askClickless = false;
    config.clickless = false;
    try {
      // saved now, not after the usual delay, so fishing can start straight away
      await api.saveConfig($state.snapshot(config));
    } catch (e) {
      error = String(e);
      return;
    }
    await toggle();
  }

  const counters = $derived([
    [Fish, "Caught", f?.caught ?? 0],
    [FishOff, "Got away", (f?.failed ?? 0) + (f?.lost ?? 0)],
    [Timer, "Time", elapsed],
  ] as const);

  const locked = $derived(!!f?.on);
</script>

{#snippet toggle_row(id: string, Icon: typeof Fish, label: string, checked: boolean, set: (v: boolean) => void, disabled = false)}
  <Label for={id} class="h-7 gap-2.5 font-normal {disabled ? 'opacity-50' : ''}">
    <span class="flex items-center gap-2"><Icon class="text-muted-foreground size-3.5" />{label}</span>
    <Switch
      {id}
      {checked}
      {disabled}
      onCheckedChange={(v) => {
        set(v);
        save();
      }}
    />
  </Label>
{/snippet}

<div class="flex min-h-0 flex-1 flex-col gap-3">
  <div class="grid grid-cols-3 gap-2">
    {#each counters as [Icon, label, value] (label)}
      <div class="panel flex min-w-0 items-center gap-2.5 px-3 py-2">
        <Icon class="text-muted-foreground size-4 shrink-0" />
        <div class="min-w-0">
          <div class="text-muted-foreground text-[11px] leading-tight">{label}</div>
          <div class="truncate text-sm font-medium tabular-nums">{value}</div>
        </div>
      </div>
    {/each}
  </div>

  {#if config}
    <!-- Selling -->
    <div class="panel px-3 pt-2.5 pb-3">
      <div class="mb-2 flex items-center">
        <span class="eyebrow">Selling</span>
        <button
          class="text-muted-foreground hover:text-foreground ml-auto flex cursor-pointer items-center gap-1 text-xs underline-offset-2 hover:underline"
          title="The walks to Captain Flarg and back, as editable text files"
          onclick={() => api.openRoutes()}
        >
          <FolderOpen class="size-3.5" /> Routes
        </button>
      </div>
      <div class="grid grid-cols-2 gap-x-6 gap-y-2.5">
        {@render toggle_row("fish-sell", CircleDollarSign, "Auto-sell", config.fish_sell, (v) => (config!.fish_sell = v), locked)}
        {@render toggle_row("fish-vip", Crown, "VIP gamepass", config.fish_vip, (v) => (config!.fish_vip = v), locked || !config.fish_sell)}
        {@render toggle_row("fish-full", Backpack, "Sell when full", config.fish_sell_full, (v) => (config!.fish_sell_full = v), locked || !config.fish_sell)}
        <!-- always takes its space, so the panel doesn't jump when it shows -->
        <label class="flex h-7 items-center gap-2 text-sm {config.fish_sell_full ? 'invisible' : ''} {locked || !config.fish_sell ? 'opacity-50' : ''}">
          <Repeat class="text-muted-foreground size-3.5" />
          Sell every
          <input
            type="number"
            min="1"
            class="border-input bg-background text-foreground h-6 w-14 border px-2 text-sm tabular-nums outline-none focus:border-ring"
            value={config.fish_sell_every}
            oninput={(e) => {
              config!.fish_sell_every = Math.max(1, Math.floor(Number(e.currentTarget.value) || 1));
              save();
            }}
            disabled={locked || !config.fish_sell || config.fish_sell_full}
          />
          catches
        </label>
      </div>
    </div>
  {/if}

  <div class="mt-auto flex flex-col gap-1.5">
    {#if f?.on}
      <div class="flex items-center gap-2 text-[13px]">
        <span class="bg-primary size-1.5 shrink-0 animate-pulse"></span>
        <span class="truncate">{f.state || "Fishing"}</span>
        <span class="text-muted-foreground ml-auto flex shrink-0 items-center gap-1 text-xs"><Keyboard class="size-3.5" />F3 to stop</span>
      </div>
    {:else}
      <p class="text-muted-foreground flex items-center gap-2 text-xs">
        <MapPin class="size-3.5 shrink-0" />
        <span class="truncate">Walks to a fishing spot for you. Keep Roblox in front; F3 stops it instantly.</span>
      </p>
    {/if}
    {#if error}<p class="text-destructive text-xs">{error}</p>{/if}
    <Button variant={f?.on ? "secondary" : "default"} disabled={busy} onclick={toggle}>
      {#if f?.on}<Square /> Stop fishing{:else}<FishingHook /> Start fishing{/if}
    </Button>
  </div>
</div>

<Dialog.Root bind:open={askClickless}>
  <Dialog.Content class="max-w-sm gap-4 p-5" showCloseButton={false}>
    <Dialog.Header>
      <Dialog.Title>Turn off clickless mode?</Dialog.Title>
      <Dialog.Description>
        Fishing moves your mouse and presses keys in Roblox, so it can't run in clickless mode.
      </Dialog.Description>
    </Dialog.Header>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (askClickless = false)}>Cancel</Button>
      <Button onclick={leaveClickless}><FishingHook /> Turn off and fish</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
