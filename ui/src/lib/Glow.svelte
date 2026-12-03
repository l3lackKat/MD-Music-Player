<script lang="ts">
  // The light behind a page's header: a soft gradient in the colours of its
  // covers, fading into the background. Put it first in a `relative` parent,
  // and make what comes after it `relative` too, so it sits on top.
  import { fade } from "svelte/transition";
  import { blend, coverColors, type CoverColor } from "./coverColors";

  let { paths }: { paths: string[] } = $props();

  let colors = $state<CoverColor[]>([]);

  // By its text: the list is made anew on every scan, mostly with the same paths.
  const key = $derived(paths.join("\n"));
  $effect(() => {
    let stale = false;
    const list = key === "" ? [] : key.split("\n");
    void Promise.all(list.map(coverColors)).then((found) => {
      if (!stale) colors = blend(found.map((c) => c ?? []));
    });
    return () => {
      stale = true;
    };
  });

  /** `--c1: …; --h1: …` for three lights, going round when there are fewer colours. */
  const style = $derived(
    [0, 1, 2]
      .map((i) => {
        const c = colors[i % Math.max(1, colors.length)];
        if (!c) return "";
        // A dimmed yellow looks olive: show it as amber.
        const hue = c.hue > 70 && c.hue < 120 ? Math.max(58, c.hue - 32) : c.hue;
        return `--c${i + 1}: ${Math.min(0.16, Math.max(0.06, c.chroma)).toFixed(3)}; --h${i + 1}: ${hue.toFixed(1)};`;
      })
      .join(" "),
  );
</script>

{#if colors.length > 0}
  {#key style}
    <div class="glow" {style} aria-hidden="true" transition:fade={{ duration: 400 }}>
      <div class="grain"></div>
    </div>
  {/key}
{/if}

<style>
  .glow {
    position: absolute;
    inset: 0 0 auto;
    height: 26rem;
    overflow: hidden;
    pointer-events: none;
    --l1: oklch(var(--glow-l) var(--c1) var(--h1) / var(--glow-a));
    --l2: oklch(var(--glow-l) var(--c2) var(--h2) / calc(var(--glow-a) * 0.85));
    --l3: oklch(var(--glow-l) var(--c3) var(--h3) / calc(var(--glow-a) * 0.7));
    /* Several stops instead of two: the light falls off in a curve, with no visible edge. */
    background:
      radial-gradient(
        ellipse 75% 95% at 8% -8% in oklab,
        var(--l1) 0%,
        color-mix(in oklab, var(--l1) 72%, transparent) 25%,
        color-mix(in oklab, var(--l1) 32%, transparent) 52%,
        color-mix(in oklab, var(--l1) 9%, transparent) 78%,
        transparent 100%
      ),
      radial-gradient(
        ellipse 70% 85% at 96% -12% in oklab,
        var(--l2) 0%,
        color-mix(in oklab, var(--l2) 70%, transparent) 25%,
        color-mix(in oklab, var(--l2) 30%, transparent) 52%,
        color-mix(in oklab, var(--l2) 8%, transparent) 78%,
        transparent 100%
      ),
      radial-gradient(
        ellipse 60% 70% at 52% -18% in oklab,
        var(--l3) 0%,
        color-mix(in oklab, var(--l3) 65%, transparent) 30%,
        color-mix(in oklab, var(--l3) 22%, transparent) 62%,
        transparent 100%
      );
    mask-image: linear-gradient(to bottom, black 0%, rgb(0 0 0 / 0.85) 30%, rgb(0 0 0 / 0.4) 65%, transparent 100%);
  }
  /* A trace of noise, or the dark end of the gradient shows bands. */
  .grain {
    position: absolute;
    inset: 0;
    opacity: 0.09;
    mix-blend-mode: overlay;
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='160' height='160'%3E%3Cfilter id='n'%3E%3CfeTurbulence type='fractalNoise' baseFrequency='0.9' numOctaves='2' stitchTiles='stitch'/%3E%3CfeColorMatrix type='saturate' values='0'/%3E%3C/filter%3E%3Crect width='160' height='160' filter='url(%23n)'/%3E%3C/svg%3E");
  }
</style>
