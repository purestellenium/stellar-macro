<script lang="ts">
  import { api } from "$lib/api";
  import { ScrollArea } from "$lib/components/ui/scroll-area";
  import ArrowUpRight from "@lucide/svelte/icons/arrow-up-right";

  const REPO = "https://github.com/purestellenium/stellar-macro";
  const MMACRO = "https://github.com/ManasAarohi1/MMacro";
  const MANAS = "https://discord.gg/f6hbuPeUNN";
</script>

{#snippet link(url: string, text: string)}
  <button
    type="button"
    class="text-foreground hover:text-accent-bright inline-flex items-center gap-0.5 underline decoration-border underline-offset-4 transition-colors hover:decoration-current"
    onclick={() => api.openLink(url)}
  >
    {text}<ArrowUpRight class="size-3" />
  </button>
{/snippet}

<ScrollArea class="min-h-0 flex-1">
  <div class="flex flex-col gap-3 pb-1">
    <div class="panel px-3 pt-2.5 pb-3">
      <div class="eyebrow mb-2">Made by</div>
      <div class="flex items-center gap-3">
        <img src="/stellenium.png" alt="" class="border-border size-11 shrink-0 border" />
        <div class="flex min-w-0 flex-col gap-1">
          <span class="text-base leading-none">stellenium</span>
          <div class="flex items-baseline gap-3 text-xs">
            {@render link("https://github.com/purestellenium", "GitHub")}
            {@render link("https://stelle.codes", "Website")}
            {@render link(REPO, "Source code")}
          </div>
        </div>
      </div>
    </div>

    <div class="flex items-center gap-3 px-1">
      <img src="/manas.png" alt="" class="border-border size-8 shrink-0 border" />
      <p class="leading-relaxed">
        Thank you to {@render link(MANAS, "ManasAarohi")} for {@render link(MMACRO, "MMacro")}'s merchant detection, UI measurements, and some pathings!
      </p>
    </div>

    <p class="text-muted-foreground px-1 text-xs leading-relaxed">
      Not affiliated with Roblox or Sol's RNG.
    </p>
  </div>
</ScrollArea>
