<script lang="ts">
  import { api } from "$lib/api";
  import { getVersion } from "@tauri-apps/api/app";
  import { ScrollArea } from "$lib/components/ui/scroll-area";
  import { Button } from "$lib/components/ui/button";
  import ArrowUpRight from "@lucide/svelte/icons/arrow-up-right";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import Download from "@lucide/svelte/icons/download";
  import Check from "@lucide/svelte/icons/check";

  const REPO = "https://github.com/purestellenium/stellar-macro";
  const MMACRO = "https://github.com/ManasAarohi1/MMacro";
  const MANAS = "https://discord.gg/oppression";

  let version = $state("");
  getVersion().then((v) => (version = v)).catch(() => {});

  // the Check for updates button: idle, checking, then up to date / a newer version / an error
  let checking = $state(false);
  let installing = $state(false);
  let result = $state<{ newer: string | null } | null>(null);
  let error = $state("");

  async function check() {
    checking = true;
    error = "";
    result = null;
    try {
      result = { newer: await api.checkUpdate() };
    } catch (e) {
      error = String(e);
    } finally {
      checking = false;
    }
  }

  async function install() {
    installing = true;
    error = "";
    try {
      await api.installUpdate(); // closes and restarts the app when it works
    } catch (e) {
      error = String(e);
      installing = false;
    }
  }
</script>

{#snippet link(url: string, text: string)}
  <button
    type="button"
    class="link inline-flex items-center gap-0.5 leading-tight"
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

    <div class="flex min-h-7 items-center gap-3 px-1 text-xs">
      <span class="text-muted-foreground tabular-nums">stellar macro{version ? ` v${version}` : ""}</span>
      {#if result?.newer}
        <span>v{result.newer} is out</span>
        <Button size="sm" class="h-7 gap-1.5 px-2 text-xs" disabled={installing} onclick={install}>
          <Download class="size-3.5" />{installing ? "Updating…" : "Update"}
        </Button>
      {:else}
        <Button variant="ghost" size="sm" class="text-muted-foreground h-7 gap-1.5 px-2 text-xs" disabled={checking} onclick={check}>
          <RefreshCw class="size-3.5 {checking ? 'animate-spin' : ''}" />{checking ? "Checking…" : "Check for updates"}
        </Button>
        {#if result && !result.newer}
          <span class="text-muted-foreground flex items-center gap-1"><Check class="size-3.5" />Up to date</span>
        {/if}
      {/if}
    </div>
    {#if error}<p class="text-destructive px-1 text-xs">{error}</p>{/if}
  </div>
</ScrollArea>
