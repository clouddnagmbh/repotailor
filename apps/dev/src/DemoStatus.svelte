<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The status item of the demo add-on (harness only). -->
<script lang="ts">
  import type { AppState } from "@repotailor/ui";

  let { app }: { app: AppState } = $props();
</script>

<span data-testid="demo-status">Demo: {app.activeTab?.name ?? "no repository"}</span>
