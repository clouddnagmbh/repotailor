<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The sparkle in the context bar (region `toolbar`, right): one entry to every AI action of the
     current selection, the core's and any add-on's, through the command palette filtered to the
     group "ai". Shown only when AI is set up. -->
<script lang="ts">
  import { InlineAiButton } from "@tailor-kit/ai-ui";

  import type { RegionProps } from "../shell/regions";
  import { openAiPalette } from "./palette";

  let { app }: RegionProps = $props();
</script>

<InlineAiButton label="AI actions for the selection" data-testid="ai-toolbar" onclick={() => openAiPalette(app)} />
