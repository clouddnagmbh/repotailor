<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- "Explain" in a dialog: only while the window has no inspector to show the tab in. Closing it
     stops a running call. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Button } from "@tailor-kit/ui";
  import { onDestroy } from "svelte";

  import type { AiInline } from "./controller.svelte";
  import ExplainPanel from "./ExplainPanel.svelte";

  const dialog: GitDialogProps = $props();
  const ai = $derived(dialog.props.ai as AiInline);

  onDestroy(() => {
    if (ai.explain.status === "running") ai.stop();
  });
</script>

<ExplainPanel {ai} />
<div class="foot"><Button variant="primary" data-testid="ai-explain-close" onclick={() => dialog.close()}>Close</Button></div>

<style>
  .foot {
    display: flex;
    justify-content: flex-end;
    padding: 0 var(--rt-space-4) var(--rt-space-4);
  }
</style>
