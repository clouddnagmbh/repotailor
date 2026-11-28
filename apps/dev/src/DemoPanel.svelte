<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The panel of the demo add-on (harness only). -->
<script lang="ts">
  import type { AppState } from "@repotailor/ui";

  let { app }: { app: AppState } = $props();
</script>

<div data-testid="demo-panel" style="padding: 12px">
  <h2 style="font-size: 14px; margin: 0 0 8px">Demo panel</h2>
  <p>Repository: {app.activeTab?.name ?? "none"}</p>
</div>
