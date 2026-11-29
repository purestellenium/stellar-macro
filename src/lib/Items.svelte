<script lang="ts">
  import { api, choiceName, MAX_BUY, MAX_POP, POTIONS, type BiomeInfo, type Config, type MerchantInfo, type Status } from "$lib/api";
  import { Switch } from "$lib/components/ui/switch";
  import { Label } from "$lib/components/ui/label";
  import { Button } from "$lib/components/ui/button";
  import { ScrollArea } from "$lib/components/ui/scroll-area";
  import * as Select from "$lib/components/ui/select";
  import Gamepad from "@lucide/svelte/icons/gamepad-2";
  import Shuffle from "@lucide/svelte/icons/shuffle";
  import FlaskConical from "@lucide/svelte/icons/flask-conical";
  import Plus from "@lucide/svelte/icons/plus";
  import X from "@lucide/svelte/icons/x";
  import Store from "@lucide/svelte/icons/store";
  import Compass from "@lucide/svelte/icons/compass";

  let {
    status,
    config = $bindable(),
    biomes,
    merchants,
    save,
  }: { status: Status | null; config: Config | null; biomes: BiomeInfo[]; merchants: MerchantInfo[]; save: () => void } = $props();

  const itemsOff = $derived(!!config?.clickless);

  const ITEMS = [
    { id: "strange_controller", Icon: Gamepad, name: "Strange Controller", every: "every 21 minutes" },
    { id: "biome_randomizer", Icon: Shuffle, name: "Biome Randomizer", every: "every 36 minutes" },
  ] as const;

  // biomes with potions set, in the usual biome order; and the ones that could be added
  const groups = $derived(biomes.filter((b) => config && b.name in config.pop));
  const addable = $derived(biomes.filter((b) => b.name !== "NORMAL" && config && !(b.name in config.pop)));

  function addBiome(name: string) {
    if (!config || !name) return;
    config.pop = { ...config.pop, [name]: [{ name: POTIONS[0], amount: 1 }] };
    save();
  }

  function removeBiome(name: string) {
    if (!config) return;
    const { [name]: _, ...rest } = config.pop;
    config.pop = rest;
    save();
  }

  function addPotion(biome: string) {
    if (!config) return;
    const list = config.pop[biome];
    const unused = POTIONS.find((p) => !list.some((q) => q.name === p)) ?? POTIONS[0];
    config.pop[biome] = [...list, { name: unused, amount: 1 }];
    save();
  }

  // Biome Selector: the biomes it can pick, with their Drives
  let drives = $state<[string, string][]>([]);
  api.drives().then((d) => (drives = d)).catch(() => {});
  const colorOf = (name: string) => biomes.find((b) => b.name === name)?.color ?? "transparent";
  const selectorOff = $derived(!config?.biome_selector || !!config?.clickless);

  // auto merchant: what the merchants sell, from the backend
  const buyOff = $derived(!config?.auto_merchant || !!config?.clickless);
  let shopItems = $state<string[]>([]);
  api.merchantItems().then((l) => (shopItems = l)).catch(() => {});

  function addBuy(merchant: string) {
    if (!config) return;
    const list = config.buy[merchant] ?? [];
    const unused = shopItems.find((p) => !list.some((q) => q.name === p)) ?? shopItems[0];
    if (!unused) return;
    config.buy = { ...config.buy, [merchant]: [...list, { name: unused, amount: null }] };
    save();
  }

  function removeBuy(merchant: string, i: number) {
    if (!config) return;
    const list = config.buy[merchant].filter((_, j) => j !== i);
    if (list.length) config.buy[merchant] = list;
    else {
      const { [merchant]: _, ...rest } = config.buy;
      config.buy = rest;
    }
    save();
  }

  function removePotion(biome: string, i: number) {
    if (!config) return;
    const list = config.pop[biome].filter((_, j) => j !== i);
    if (list.length) config.pop[biome] = list;
    else removeBiome(biome);
    save();
  }
</script>

<ScrollArea class="min-h-0 flex-1">
  {#if config}
    <div class="flex flex-col gap-3 pb-1">
      <div class="panel px-3 pt-2.5 pb-3">
        <div class="eyebrow mb-2">Items</div>
        <div class="flex flex-col gap-2.5">
          {#each ITEMS as item (item.id)}
            <Label for={item.id} class="gap-2.5 font-normal {itemsOff ? 'opacity-50' : ''}">
              <span class="flex items-center gap-2"><item.Icon class="text-muted-foreground size-3.5" />{item.name}</span>
              <Switch
                id={item.id}
                checked={config[item.id]}
                disabled={itemsOff}
                onCheckedChange={(v) => {
                  config![item.id] = v;
                  save();
                }}
              />
              <span class="text-muted-foreground ml-1 text-xs">{item.every}</span>
            </Label>
          {/each}
        </div>
        <p class="text-muted-foreground mt-2.5 text-xs leading-relaxed">
          {config.clickless
            ? "Off in clickless mode."
            : "Used whenever they're off cooldown, between casts while fishing. They wait while a rare biome is up, so a Biome Randomizer never replaces one."}
        </p>
      </div>

      <div class="panel px-3 pt-2.5 pb-3">
        <div class="flex items-center gap-3">
          <Label for="biome_selector" class="gap-2.5 font-normal {config.clickless ? 'opacity-50' : ''}">
            <span class="flex items-center gap-2"><Compass class="text-muted-foreground size-3.5" />Biome Selector</span>
            <Switch
              id="biome_selector"
              checked={config.biome_selector}
              disabled={config.clickless}
              onCheckedChange={(v) => {
                config!.biome_selector = v;
                save();
              }}
            />
          </Label>
          <Select.Root
            type="single"
            value={config.selector_biome}
            disabled={selectorOff}
            onValueChange={(v) => {
              config!.selector_biome = v;
              save();
            }}
          >
            <Select.Trigger size="sm" class="ml-auto w-64 text-sm {selectorOff ? 'opacity-50' : ''}">
              <span class="size-2 shrink-0" style="background:{colorOf(config.selector_biome)}"></span>
              {choiceName(config.selector_biome)}
              <span class="text-muted-foreground truncate text-xs">{drives.find((d) => d[0] === config!.selector_biome)?.[1] ?? ""}</span>
            </Select.Trigger>
            <Select.Content side="bottom" class="max-h-[min(13rem,var(--bits-select-content-available-height))] text-sm">
              {#each drives as [biome, drive] (biome)}
                <Select.Item value={biome} label={choiceName(biome)} class="py-1 text-sm">
                  <span class="size-2 shrink-0" style="background:{colorOf(biome)}"></span>{choiceName(biome)}
                  <span class="text-muted-foreground text-xs">{drive}</span>
                </Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <p class="text-muted-foreground mt-2.5 text-xs leading-relaxed">
          {config.clickless
            ? "Off in clickless mode."
            : "Used whenever it's recharged, only while the biome is Normal. Needs a Biome Selector in your Inventory."}
        </p>
      </div>

      <div class="panel px-3 pt-2.5 pb-3">
        <Label for="auto_pop" class="mb-2 gap-2.5 font-normal {config.clickless ? 'opacity-50' : ''}">
          <span class="flex items-center gap-2"><FlaskConical class="text-muted-foreground size-3.5" />Auto pop</span>
          <Switch
            id="auto_pop"
            checked={config.auto_pop}
            disabled={config.clickless}
            onCheckedChange={(v) => {
              config!.auto_pop = v;
              save();
            }}
          />
          <span class="text-muted-foreground ml-1 text-xs">{config.clickless ? "off in clickless mode" : "uses the potions set for a biome when it starts"}</span>
        </Label>

        <div class="flex flex-col gap-2 {config.auto_pop ? '' : 'opacity-50'}">
          {#each groups as b (b.name)}
            <div class="flex items-start gap-3 border-t pt-2 first:border-t-0 first:pt-0">
              <div class="flex h-7 w-36 shrink-0 items-center gap-1.5 text-sm">
                <span class="size-2 shrink-0" style="background:{b.color}"></span>
                <span class="truncate">{choiceName(b.name)}</span>
              </div>
              <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                {#each config.pop[b.name] as potion, i (i)}
                  <div class="flex items-center gap-2">
                    <Select.Root
                      type="single"
                      value={potion.name}
                      disabled={!config.auto_pop}
                      onValueChange={(v) => {
                        config!.pop[b.name][i].name = v;
                        save();
                      }}
                    >
                      <Select.Trigger size="sm" class="w-48 text-sm">{potion.name}</Select.Trigger>
                      <Select.Content side="bottom" class="max-h-[min(13rem,var(--bits-select-content-available-height))] text-sm">
                        {#each POTIONS as p (p)}
                          <Select.Item value={p} label={p} class="py-1 text-sm">{p}</Select.Item>
                        {/each}
                      </Select.Content>
                    </Select.Root>
                    <span class="text-muted-foreground text-sm">×</span>
                    <input
                      type="number"
                      min="1"
                      max={MAX_POP}
                      class="border-input bg-background text-foreground h-7 w-14 border px-2 text-sm tabular-nums outline-none focus:border-ring"
                      value={potion.amount}
                      disabled={!config.auto_pop}
                      onchange={(e) => {
                        const n = Math.min(MAX_POP, Math.max(1, Math.floor(Number(e.currentTarget.value) || 1)));
                        config!.pop[b.name][i].amount = n;
                        e.currentTarget.value = String(n);
                        save();
                      }}
                    />
                    <Button
                      variant="ghost"
                      size="icon"
                      class="text-muted-foreground size-7"
                      aria-label="Remove {potion.name}"
                      disabled={!config.auto_pop}
                      onclick={() => removePotion(b.name, i)}
                    >
                      <X />
                    </Button>
                  </div>
                {/each}
                <Button
                  variant="ghost"
                  size="sm"
                  class="text-muted-foreground h-7 self-start px-2"
                  disabled={!config.auto_pop}
                  onclick={() => addPotion(b.name)}
                >
                  <Plus /> Add potion
                </Button>
              </div>
            </div>
          {/each}

          {#if addable.length}
            <Select.Root type="single" value="" disabled={!config.auto_pop} onValueChange={addBiome}>
              <Select.Trigger size="sm" class="text-muted-foreground w-36 text-sm">
                <Plus class="size-3.5" /> Add biome
              </Select.Trigger>
              <Select.Content side="bottom" class="max-h-[min(13rem,var(--bits-select-content-available-height))] text-sm">
                {#each addable as b (b.name)}
                  <Select.Item value={b.name} label={choiceName(b.name)} class="py-1 text-sm">
                    <span class="size-2 shrink-0" style="background:{b.color}"></span>{choiceName(b.name)}
                  </Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
          {/if}
        </div>
      </div>
      <div class="panel px-3 pt-2.5 pb-3">
        <Label for="auto_merchant" class="mb-2 gap-2.5 font-normal {config.clickless ? 'opacity-50' : ''}">
          <span class="flex items-center gap-2"><Store class="text-muted-foreground size-3.5" />Auto merchant</span>
          <Switch
            id="auto_merchant"
            checked={config.auto_merchant}
            disabled={config.clickless}
            onCheckedChange={(v) => {
              config!.auto_merchant = v;
              save();
            }}
          />
          <span class="text-muted-foreground ml-1 text-xs">{config.clickless ? "off in clickless mode" : "teleports to a merchant when it arrives and buys these"}</span>
        </Label>

        <div class="flex flex-col gap-2 {buyOff ? 'opacity-50' : ''}">
          {#each merchants.filter((m) => m.auto_buy) as m (m.name)}
            {@const list = config.buy[m.name] ?? []}
            <div class="flex items-start gap-3 border-t pt-2 first:border-t-0 first:pt-0">
              <div class="flex h-7 w-36 shrink-0 items-center gap-1.5 text-sm">
                <span class="size-2 shrink-0" style="background:{m.color}"></span>
                <span class="truncate">{m.title}</span>
              </div>
              <div class="flex min-w-0 flex-1 flex-col gap-1.5">
                {#each list as item, i (i)}
                  <div class="flex items-center gap-2">
                    <Select.Root
                      type="single"
                      value={item.name}
                      disabled={buyOff}
                      onValueChange={(v) => {
                        config!.buy[m.name][i].name = v;
                        save();
                      }}
                    >
                      <Select.Trigger size="sm" class="w-48 text-sm">{item.name}</Select.Trigger>
                      <Select.Content side="bottom" class="max-h-[min(13rem,var(--bits-select-content-available-height))] text-sm">
                        {#each shopItems as p (p)}
                          <Select.Item value={p} label={p} class="py-1 text-sm">{p}</Select.Item>
                        {/each}
                      </Select.Content>
                    </Select.Root>
                    <span class="text-muted-foreground text-sm">×</span>
                    <input
                      type="number"
                      min="1"
                      max={MAX_BUY}
                      placeholder="max"
                      title="Leave empty to buy as many as you can"
                      class="border-input bg-background text-foreground placeholder:text-muted-foreground h-7 w-16 border px-2 text-sm tabular-nums outline-none focus:border-ring"
                      value={item.amount ?? ""}
                      disabled={buyOff}
                      onchange={(e) => {
                        const raw = e.currentTarget.value.trim();
                        const n = raw ? Math.min(MAX_BUY, Math.max(1, Math.floor(Number(raw) || 1))) : null;
                        config!.buy[m.name][i].amount = n;
                        e.currentTarget.value = n === null ? "" : String(n);
                        save();
                      }}
                    />
                    <Button
                      variant="ghost"
                      size="icon"
                      class="text-muted-foreground size-7"
                      aria-label="Remove {item.name}"
                      disabled={buyOff}
                      onclick={() => removeBuy(m.name, i)}
                    >
                      <X />
                    </Button>
                  </div>
                {/each}
                <Button
                  variant="ghost"
                  size="sm"
                  class="text-muted-foreground h-7 self-start px-2"
                  disabled={buyOff || !shopItems.length}
                  onclick={() => addBuy(m.name)}
                >
                  <Plus /> Add item
                </Button>
              </div>
            </div>
          {/each}
        </div>
        <p class="text-muted-foreground mt-2.5 text-xs leading-relaxed">
          Needs a Merchant Teleporter in your Inventory. While fishing, it goes between casts and walks back after.
        </p>
      </div>
    </div>
  {/if}
</ScrollArea>
