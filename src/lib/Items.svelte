<script lang="ts">
  import type { Config, Status } from "$lib/api";
  import { Switch } from "$lib/components/ui/switch";
  import { Label } from "$lib/components/ui/label";
  import Gamepad from "@lucide/svelte/icons/gamepad-2";
  import Shuffle from "@lucide/svelte/icons/shuffle";

  let {
    status,
    config = $bindable(),
    save,
  }: { status: Status | null; config: Config | null; save: () => void } = $props();

  // items are used between casts, so they're set before fishing starts
  const locked = $derived(!!status?.fishing.on);

  const ITEMS = [
    { id: "strange_controller", Icon: Gamepad, name: "Strange Controller", every: "every 21 minutes" },
    { id: "biome_randomizer", Icon: Shuffle, name: "Biome Randomizer", every: "every 36 minutes" },
  ] as const;
</script>

<div class="flex min-h-0 flex-1 flex-col gap-3">
  {#if config}
    <div class="panel px-3 pt-2.5 pb-3">
      <div class="eyebrow mb-2">While fishing</div>
      <div class="flex flex-col gap-2.5">
        {#each ITEMS as item (item.id)}
          <Label for={item.id} class="gap-2.5 font-normal {locked ? 'opacity-50' : ''}">
            <span class="flex items-center gap-2"><item.Icon class="text-muted-foreground size-3.5" />{item.name}</span>
            <Switch
              id={item.id}
              checked={config[item.id]}
              disabled={locked}
              onCheckedChange={(v) => {
                config![item.id] = v;
                save();
              }}
            />
            <span class="text-muted-foreground ml-1 text-xs">{item.every}</span>
          </Label>
        {/each}
      </div>
    </div>
    <p class="text-muted-foreground text-xs leading-relaxed">
      Used between casts, found with the Inventory's search. They wait while a rare biome is up, so a Biome Randomizer
      never replaces one.
    </p>
  {/if}
</div>
