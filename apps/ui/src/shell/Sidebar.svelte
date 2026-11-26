<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<script lang="ts">
  import type { RepoTab } from "../commands/types";

  let { tab }: { tab: RepoTab } = $props();

  // The sections of the sidebar (concept, "UX und Design"). Their content comes from the Git
  // core of tailor-kit (strand K4) and wave 1, strand C.
  const SECTIONS = ["Branches", "Remotes", "Tags", "Stashes", "Worktrees", "Submodules", "Pull requests"];
</script>

<nav class="sidebar" aria-label="Repository">
  <header>
    <strong>{tab.name}</strong>
    <span class="location">{tab.location}</span>
  </header>
  {#each SECTIONS as section (section)}
    <section>
      <h2>{section}</h2>
    </section>
  {/each}
</nav>

<style>
  .sidebar {
    background: var(--gt-bg-subtle);
    border-right: 1px solid var(--gt-border);
    overflow-y: auto;
    padding: var(--gt-space-2) 0;
  }
  header {
    display: flex;
    flex-direction: column;
    padding: 0 var(--gt-space-3) var(--gt-space-2);
  }
  .location {
    color: var(--gt-text-muted);
    font-size: var(--gt-size-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  h2 {
    margin: 0;
    padding: var(--gt-space-1) var(--gt-space-3);
    font-size: var(--gt-size-small);
    font-weight: 600;
    color: var(--gt-text-muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
</style>
