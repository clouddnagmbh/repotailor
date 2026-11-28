<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- The small branch map of the sidebar (wave 8, strand E; V1): the same map without labels. -->
<script lang="ts">
  import { BranchMap } from "@tailor-kit/git-ui";

  import type { RegionProps } from "../shell/regions";
  import { BranchMapStore } from "./branchmap.svelte";

  let { app }: RegionProps = $props();
  // svelte-ignore state_referenced_locally
  const store = new BranchMapStore(app);
  $effect(() => {
    void store.app.reloadCount;
    store.ensure();
  });
</script>

{#if store.input}<div data-testid="branch-map-compact"><BranchMap input={store.input} compact /></div>{/if}
