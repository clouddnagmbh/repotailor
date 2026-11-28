<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 2, strand C: the kit's graph view on the result of a dry run (`DryRun.graph`), with a
     Git host of its own (`preview-host.ts`): nothing it offers writes, the views it opens stay
     here. -->
<script lang="ts">
  import { GitViews, getGitHost, provideGitViews, setGitHost } from "@tailor-kit/git-ui";
  import GraphView from "@tailor-kit/git-ui/graph/GraphView.svelte";

  import type { Backend } from "../commands/backend";
  import type { DryRun } from "../commands/types";
  import { previewHost } from "./preview-host";

  let { dry, select }: { dry: DryRun; select?: string } = $props();

  // One preview per component: the view mounts a new one for a new dry run (keyed by id).
  const host = getGitHost();
  // svelte-ignore state_referenced_locally
  setGitHost(previewHost(host, host.backend as Backend, dry));
  provideGitViews(new GitViews());
</script>

<div class="preview-graph" data-testid="dryrun-graph">
  <GraphView {select} />
</div>

<style>
  .preview-graph {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
  }
</style>
