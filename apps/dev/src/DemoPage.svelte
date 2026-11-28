<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The settings page of the demo add-on (harness only). -->
<script lang="ts">
  import type { Backend } from "@repotailor/ui/backend";

  let { backend }: { backend: Backend } = $props();
</script>

<div data-testid="demo-page">
  <h2>Demo add-on</h2>
  <p>Backend: {backend.kind}</p>
</div>
