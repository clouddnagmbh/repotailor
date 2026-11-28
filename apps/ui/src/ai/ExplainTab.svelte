<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The inspector tab "Explain" (region `inspector`, wave 8 strand F). -->
<script lang="ts">
  import type { RegionProps } from "../shell/regions";
  import { aiInline } from "./controller.svelte";
  import ExplainPanel from "./ExplainPanel.svelte";

  let { app }: RegionProps = $props();
</script>

<ExplainPanel ai={aiInline(app)} />
