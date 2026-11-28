<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The sparkle in the commit box (region `commit-box`, slot `assist`, wave 8 strand F): one click
     or ⌘⇧G suggests a commit message for what the commit would contain; the answer streams into the
     field. The button is there only when AI is set up. -->
<script lang="ts">
  import { InlineAiButton } from "@tailor-kit/ai-ui";
  import { onDestroy } from "svelte";

  import type { CommitBoxProps } from "../shell/regions";
  import { aiInline } from "./controller.svelte";

  let { app, message, paths }: CommitBoxProps = $props();
  const ai = $derived(aiInline(app));

  const target = { message: { get: () => message.get(), set: (t: string) => message.set(t) }, get paths() { return paths; } };
  $effect(() => {
    ai.target = target;
  });
  onDestroy(() => {
    if (ai.target === target) ai.target = null;
  });
</script>

<InlineAiButton
  label="Suggest a commit message (⌘⇧G)"
  busy={ai.phase === "running" && ai.task === "suggest"}
  disabled={ai.phase === "asking"}
  data-testid="ai-suggest"
  onclick={(anchor) => void ai.suggest(target, anchor)}
/>
