<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The GitTailor Authors -->
<!-- Wave 8: watches the open view of the shell for the history of the tab (renders nothing), and
     listens for the keys and the mouse buttons of back and forward. -->
<script lang="ts">
  import type { GitViews } from "@tailor-kit/git-ui";
  import { untrack } from "svelte";

  import type { AppState } from "../state/app.svelte";
  import { navigationOf } from "./navigation.svelte";

  let { app, views }: { app: AppState; views: GitViews } = $props();

  // svelte-ignore state_referenced_locally
  const nav = navigationOf(app);
  // svelte-ignore state_referenced_locally
  nav.attach(views);
  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  $effect(() => {
    const current = views.current;
    const tab = app.set.active;
    untrack(() => nav.observe(current, tab));
  });
</script>

<svelte:window
  onkeydown={(e) => void nav.keydown(e, mac)}
  onmousedown={(e) => void nav.mouse(e)}
  onmouseup={(e) => void nav.mouse(e)}
/>
