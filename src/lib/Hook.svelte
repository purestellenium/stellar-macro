<script lang="ts">
  import FishingHook from "@lucide/svelte/icons/fishing-hook";
  import type { ComponentProps } from "svelte";
  import { cn } from "$lib/utils";

  // Lucide's hook leans 45° to the right; turned so the eye points straight up
  let { class: className = "", ...rest }: ComponentProps<typeof FishingHook> = $props();
</script>

<FishingHook class={cn("-rotate-45", className)} {...rest} />
