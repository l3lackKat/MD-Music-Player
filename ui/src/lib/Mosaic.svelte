<script lang="ts">
  // A playlist's picture: the covers of four of its albums, one cover when there
  // are fewer, or the playlist icon when there are none. Give the size and
  // rounding with `class`.
  import Icon from "./Icon.svelte";
  import Thumb from "./Thumb.svelte";

  let { paths, class: className = "" }: { paths: string[]; class?: string } = $props();
</script>

<span class="grid shrink-0 overflow-hidden bg-raised {paths.length >= 4 ? 'grid-cols-2 grid-rows-2' : ''} {className}">
  {#each paths.length >= 4 ? paths.slice(0, 4) : paths.slice(0, 1) as path (path)}
    <Thumb {path} size="grid" class="h-full w-full min-h-0 min-w-0" />
  {:else}
    <span class="grid place-items-center bg-gradient-to-br from-accent/60 via-accent/25 to-raised text-ink">
      <Icon name="playlist" class="h-10 w-10" />
    </span>
  {/each}
</span>
