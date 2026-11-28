<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand D (V2, V3): the picture of two sides that went apart. The common base on the
     left, the server's arm (↓, above) and the local arm (↑, below); "merge" joins them with a
     merge commit, "rebase" replays the local commits on top of the server's. A click on an arm
     picks it (its commits are listed next to the picture), hovering names the files both sides
     touched. A side with more than MAX dots draws the last as "+n". Drawing only; nothing here
     reads or writes the repository. -->
<script lang="ts">
  /** Dots drawn per arm. */
  const MAX = 4;

  type Mode = "before" | "merge" | "rebase";
  let {
    ahead,
    behind,
    mode = "before",
    upstream,
    branch,
    base,
    touched = [],
    picked = null,
    onpick,
  }: {
    ahead: number;
    behind: number;
    mode?: Mode;
    upstream: string;
    branch: string;
    base?: string | undefined;
    touched?: string[];
    picked?: "in" | "out" | null;
    onpick?: (side: "in" | "out") => void;
  } = $props();

  const W = 360;
  const H = 120;
  const X0 = 30;
  const STEP = 44;
  const TOP = 30;
  const BOTTOM = 90;
  const MID = 60;

  const dots = (n: number) => Math.min(MAX, Math.max(n, 0));
  const xs = (n: number, from: number) => Array.from({ length: n }, (_, i) => from + i * STEP);
  const more = (n: number) => (n > MAX ? n - MAX + 1 : 0);

  const inDots = $derived(dots(behind));
  const outDots = $derived(dots(ahead));
  const remoteX = $derived(xs(inDots, X0 + STEP));
  const localX = $derived(xs(outDots, X0 + STEP));
  // The rebase replays the local commits behind the server's last one.
  const replayX = $derived(xs(outDots, (remoteX.at(-1) ?? X0) + STEP));
  const joinX = $derived(Math.max(remoteX.at(-1) ?? X0, localX.at(-1) ?? X0) + STEP);
  const hot = $derived(touched.length > 0);
  const title = $derived(hot ? `Both sides changed: ${touched.join(", ")}` : "");

  function key(e: KeyboardEvent, side: "in" | "out") {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      onpick?.(side);
    }
  }
</script>

<svg
  class="diagram"
  viewBox="0 0 {W} {H}"
  role="img"
  aria-label="{mode === 'before' ? 'Where the two sides went apart' : mode === 'merge' ? 'After a merge' : 'After a rebase'}: {behind} commits on {upstream}, {ahead} on {branch}"
  data-testid="diverge-diagram"
  data-mode={mode}
>
  <!-- the base -->
  <circle class="dot base" cx={X0} cy={MID} r="6" />
  <text class="label" x={X0} y={MID + 20} text-anchor="middle">{base ? base.slice(0, 7) : "base"}</text>

  {#if mode === "rebase"}
    <!-- one line: the server's commits, then the local ones replayed -->
    {#each [...remoteX, ...replayX] as x, i (i)}
      <line class="arm remote" x1={i === 0 ? X0 : (remoteX.concat(replayX)[i - 1] ?? X0)} y1={MID} x2={x} y2={MID} />
    {/each}
    {#each remoteX as x, i (i)}
      <circle class="dot remote" cx={x} cy={MID} r="6" />
    {/each}
    {#each replayX as x, i (i)}
      <circle class="dot local replay" cx={x} cy={MID} r="6" />
    {/each}
    <text class="label remote" x={(remoteX[0] ?? X0) - 8} y={MID - 14} text-anchor="start">{upstream}</text>
    <text class="label local" x={replayX.at(-1) ?? X0} y={MID + 22} text-anchor="middle">{branch}</text>
  {:else}
    <!-- the server's arm, above -->
    <g
      class="arm-group"
      class:picked={picked === "in"}
      role="button"
      tabindex="0"
      aria-label="{behind} commits only on {upstream}"
      aria-pressed={picked === "in"}
      data-testid="diagram-arm-in"
      onclick={() => onpick?.("in")}
      onkeydown={(e) => key(e, "in")}
    >
      <path class="arm remote" d="M {X0} {MID} C {X0 + 10} {TOP}, {X0 + 14} {TOP}, {remoteX[0] ?? X0 + STEP} {TOP}" />
      {#each remoteX as x, i (i)}
        {#if i > 0}<line class="arm remote" x1={remoteX[i - 1]} y1={TOP} x2={x} y2={TOP} />{/if}
        <circle class="dot remote" cx={x} cy={TOP} r="6" />
      {/each}
      {#if more(behind) > 0}<text class="more" x={(remoteX.at(-1) ?? 0) + 12} y={TOP + 4}>+{more(behind)}</text>{/if}
      <text class="label remote" x={(remoteX[0] ?? X0) - 8} y={TOP - 12}>{upstream}</text>
      {#if title}<title>{title}</title>{/if}
    </g>

    <!-- the local arm, below -->
    <g
      class="arm-group"
      class:picked={picked === "out"}
      role="button"
      tabindex="0"
      aria-label="{ahead} commits only on {branch}"
      aria-pressed={picked === "out"}
      data-testid="diagram-arm-out"
      onclick={() => onpick?.("out")}
      onkeydown={(e) => key(e, "out")}
    >
      <path class="arm local" d="M {X0} {MID} C {X0 + 10} {BOTTOM}, {X0 + 14} {BOTTOM}, {localX[0] ?? X0 + STEP} {BOTTOM}" />
      {#each localX as x, i (i)}
        {#if i > 0}<line class="arm local" x1={localX[i - 1]} y1={BOTTOM} x2={x} y2={BOTTOM} />{/if}
        <circle class="dot local" cx={x} cy={BOTTOM} r="6" />
      {/each}
      {#if more(ahead) > 0}<text class="more" x={(localX.at(-1) ?? 0) + 12} y={BOTTOM + 4}>+{more(ahead)}</text>{/if}
      <text class="label local" x={(localX[0] ?? X0) - 8} y={BOTTOM + 20}>{branch}</text>
      {#if title}<title>{title}</title>{/if}
    </g>

    {#if mode === "merge"}
      <path class="arm remote" d="M {remoteX.at(-1) ?? X0} {TOP} C {joinX - 20} {TOP}, {joinX - 20} {MID}, {joinX} {MID}" />
      <path class="arm local" d="M {localX.at(-1) ?? X0} {BOTTOM} C {joinX - 20} {BOTTOM}, {joinX - 20} {MID}, {joinX} {MID}" />
      <rect class="dot merge" x={joinX - 7} y={MID - 7} width="14" height="14" rx="3" transform="rotate(45 {joinX} {MID})" />
      <text class="label" x={joinX} y={MID + 24} text-anchor="middle">merge</text>
    {/if}
  {/if}
</svg>

<style>
  .diagram {
    width: 100%;
    max-width: 380px;
    height: auto;
    display: block;
    overflow: visible;
  }
  .dot {
    stroke-width: 2;
  }
  .dot.base {
    fill: var(--rt-bg-panel);
    stroke: var(--rt-fg-muted);
  }
  .dot.remote {
    fill: var(--rt-info-fg, #3b82f6);
    stroke: var(--rt-info-fg, #3b82f6);
  }
  .dot.local {
    fill: var(--rt-accent-solid, #f2b705);
    stroke: var(--rt-accent-solid, #f2b705);
  }
  .dot.replay {
    fill: var(--rt-bg-panel);
    stroke: var(--rt-accent-solid, #f2b705);
    stroke-dasharray: 3 2;
  }
  .dot.merge {
    fill: var(--rt-fg-muted);
    stroke: var(--rt-fg-muted);
  }
  .arm {
    fill: none;
    stroke-width: 2.5;
    stroke-linecap: round;
  }
  .arm.remote {
    stroke: var(--rt-info-fg, #3b82f6);
  }
  .arm.local {
    stroke: var(--rt-accent-solid, #f2b705);
  }
  .label {
    fill: var(--rt-fg-muted);
    font-size: 11px;
    font-family: var(--rt-font-mono, monospace);
  }
  .more {
    fill: var(--rt-fg-muted);
    font-size: 11px;
    font-weight: 600;
  }
  .arm-group {
    cursor: pointer;
    outline: none;
  }
  .arm-group:hover .arm,
  .arm-group.picked .arm {
    stroke-width: 4;
  }
  .arm-group:focus-visible .dot {
    stroke: var(--rt-focus, currentColor);
    stroke-width: 3;
  }
  @media (prefers-reduced-motion: no-preference) {
    .arm {
      transition: stroke-width var(--rt-dur-fast, 120ms) var(--rt-ease, ease);
    }
  }
</style>
