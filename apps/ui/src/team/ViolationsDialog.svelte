<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The rules of `.repotailor.yml` the commit message breaks (wave 4, strand D), before the commit. -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";
  import { Badge, Button } from "@tailor-kit/ui";

  import type { RuleViolation } from "../commands/types";

  const dialog: GitDialogProps = $props();
  const list = $derived((dialog.props as { violations: RuleViolation[] }).violations);
</script>

<div class="body" data-testid="team-violations">
  <p>The team rules of this repository (<code>.repotailor.yml</code>) ask for changes to this message.</p>
  <ul>
    {#each list as v (v.rule + v.message)}
      <li data-rule={v.rule} data-level={v.level}>
        <Badge value={v.level === "block" ? "must fix" : "warning"} tone={v.level === "block" ? "danger" : "warn"} />
        {v.message}
      </li>
    {/each}
  </ul>
  <div class="row"><Button onclick={() => dialog.close()}>Back to the message</Button></div>
</div>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-3);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-2);
  }
  .row {
    display: flex;
    justify-content: flex-end;
  }
</style>
