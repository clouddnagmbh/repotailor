<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Strand E: the profiles page in a dialog (the settings view of strand C shows the same page). -->
<script lang="ts">
  import type { GitDialogProps } from "@tailor-kit/git-ui";

  import ProfilesPage from "../settings/ProfilesPage.svelte";
  import type { Backend } from "../commands/backend";

  const dialog: GitDialogProps = $props();
  const backend = $derived(dialog.props.backend as Backend);
</script>

<ProfilesPage {backend} />
