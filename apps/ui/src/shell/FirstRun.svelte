<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- Wave 8, strand A: the screen without a repository, and the first start. Recent repositories
     (one click), drop a folder, clone (an address on the clipboard is recognised), and, until it
     was answered once, the few questions worth asking: identity, AI (off unless asked for),
     density, light or dark. -->
<script lang="ts">
  import { Button, Icon, Kbd, SegmentedControl, TextField } from "@tailor-kit/ui";
  import { onMount } from "svelte";

  import { BackendError } from "../commands/backend";
  import type { RepoTab } from "../commands/types";
  import type { AppState } from "../state/app.svelte";
  import { appearance, type DensityChoice, type ThemeChoice } from "./appearance.svelte";
  import { cloneAddress, droppedFolders, firstRunDone, markFirstRunDone } from "./first-run.svelte";
  import type { WorkspaceState } from "./workspace.svelte";

  let { app, ws, onclone }: { app: AppState; ws: WorkspaceState; onclone: (url?: string) => void } = $props();

  const look = appearance();
  let theme = $state<ThemeChoice>(look.theme);
  let density = $state<DensityChoice>(look.density);
  let setup = $state(!firstRunDone());
  let name = $state("");
  let email = $state("");
  let ai = $state<"later" | "now">("later");
  let problem = $state<string | null>(null);
  let recent = $state<RepoTab[]>([]);
  let offered = $state<string | null>(null);
  let over = $state(false);

  const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

  onMount(() => {
    app.backend.workspace.recent().then(
      (r) => (recent = r),
      () => (recent = []),
    );
    // The clipboard may hold an address; read it only where the browser allows it without asking.
    void (async () => {
      try {
        const state = await navigator.permissions?.query({ name: "clipboard-read" as PermissionName });
        if (state?.state !== "granted") return;
        offered = cloneAddress(await navigator.clipboard.readText());
      } catch {
        // No clipboard, no offer; pasting (⌘V) still works.
      }
    })();
  });

  /** ⌘V / Ctrl+V on this screen: an address starts the clone with it filled in. */
  function paste(e: ClipboardEvent) {
    const t = e.target;
    if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement) return;
    const url = cloneAddress(e.clipboardData?.getData("text/plain"));
    if (!url) return;
    e.preventDefault();
    onclone(url);
  }

  function drop(e: DragEvent) {
    e.preventDefault();
    over = false;
    const paths = droppedFolders(e.dataTransfer?.getData("text/uri-list") ?? "");
    const files = [...(e.dataTransfer?.files ?? [])].map((f) => (f as File & { path?: string }).path).filter((p): p is string => !!p);
    const first = paths[0] ?? files[0];
    if (first) void app.open(first);
  }

  async function finish(save: boolean) {
    problem = null;
    try {
      if (save && name.trim() !== "" && email.trim() !== "") {
        const list = await app.backend.profiles.save({
          id: "default",
          name: "Default",
          identity: { name: name.trim(), email: email.trim() },
          rules: [],
        });
        if (!list.default_id) await app.backend.profiles.setDefault("default");
      }
    } catch (e) {
      problem = BackendError.from(e).message;
      return;
    }
    markFirstRunDone();
    setup = false;
    if (save && ai === "now") app.openSettings("ai");
  }

  const themes = [
    { value: "system", label: "System", icon: "monitor" },
    { value: "light", label: "Light", icon: "sun" },
    { value: "dark", label: "Dark", icon: "moon" },
  ];
  const densities = [
    { value: "compact", label: "Compact", testid: "density-compact" },
    { value: "comfortable", label: "Comfortable", testid: "density-comfortable" },
  ];
</script>

<svelte:window onpaste={paste} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<main
  class="first"
  class:over
  data-testid="empty-state"
  aria-label={setup ? "Welcome to RepoTailor" : "No repository open"}
  ondragover={(e) => {
    e.preventDefault();
    over = true;
  }}
  ondragleave={() => (over = false)}
  ondrop={drop}
>
  <div class="column">
    <header>
      <h1>{setup ? "Welcome to RepoTailor" : "No repository open"}</h1>
      <p class="lead">
        {setup ? "Your repository is the truth. Everything RepoTailor does can be undone." : "Open a folder, pick a recent repository or clone one."}
      </p>
    </header>

    <div class="grid">
      <section class="start" aria-label="Start">
        <Button variant="primary" size="lg" icon="folder-open" block onclick={app.pick}>Open repository</Button>
        <p class="hint"><Kbd keys="Mod+O" size="sm" /> or drop a folder here</p>
        <div class="more">
          <Button variant="secondary" icon="pull" onclick={() => onclone()}>Clone repository…</Button>
          <Button variant="secondary" icon="add" onclick={ws.init}>Create repository…</Button>
        </div>
        {#if offered}
          <button class="offer" data-testid="clone-offer" onclick={() => onclone(offered ?? undefined)}>
            <Icon name="link" size="sm" /> <span>Clone <code>{offered}</code></span> <Kbd keys="Enter" size="sm" />
          </button>
        {:else}
          <p class="hint"><Kbd keys="Mod+V" size="sm" /> pastes an address to clone</p>
        {/if}
      </section>

      <section class="recent" aria-label="Recent repositories">
        <h2>Recent</h2>
        {#if recent.length === 0}
          <p class="none">Repositories you open will be listed here.</p>
        {:else}
          <ul>
            {#each recent.slice(0, 8) as r (r.id)}
              <li>
                <button data-testid="recent-item" onclick={() => app.open(r.id)}>
                  <Icon name="folder" size="sm" />
                  <span class="r-name">{r.name}</span>
                  <span class="r-loc">{r.location}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    </div>

    {#if setup}
      <section class="setup" aria-label="Set up" data-testid="first-run-setup">
        <h2>Set up</h2>
        <div class="fields">
          <TextField label="Your name" bind:value={name} placeholder="Ada Lovelace" autocomplete="name" />
          <TextField label="Your email" bind:value={email} placeholder="ada@example.com" type="email" autocomplete="email" />
        </div>
        <p class="hint">Commits carry this identity. Leave it empty to use your Git configuration.</p>
        <div class="row">
          <span class="label" id="ai-q">Use AI?</span>
          <SegmentedControl
            label="Use AI"
            value={ai}
            options={[
              { value: "later", label: "Not now", testid: "ai-later" },
              { value: "now", label: "Set it up", testid: "ai-now" },
            ]}
            onchange={(v) => (ai = v as "later" | "now")}
          />
          <span class="hint">You bring your own key. Nothing is sent without your OK, every time.</span>
        </div>
        <div class="row">
          <span class="label">Density</span>
          <SegmentedControl label="Density" value={density} options={densities} onchange={(v) => { density = v as DensityChoice; look.setDensity(density); }} />
          <span class="label">Theme</span>
          <SegmentedControl label="Theme" value={theme} options={themes} onchange={(v) => { theme = v as ThemeChoice; look.setTheme(theme); }} />
        </div>
        {#if problem}<p class="error" role="alert">{problem}</p>{/if}
        <footer>
          <Button variant="ghost" onclick={() => finish(false)}>Skip</Button>
          <Button variant="primary" data-testid="first-run-done" onclick={() => finish(true)}>Continue</Button>
        </footer>
      </section>
    {/if}
  </div>
  {#if over}<div class="drop" aria-hidden="true"><Icon name="folder-open" size="lg" /> Drop a folder to open it</div>{/if}
</main>

<style>
  .first {
    position: relative;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    overflow: auto;
    padding: var(--rt-space-8) var(--rt-space-6);
    background: radial-gradient(1200px 420px at 50% -120px, color-mix(in srgb, var(--rt-accent-solid) 10%, transparent), transparent), var(--rt-bg);
  }
  .column {
    width: min(760px, 100%);
    margin-block: auto;
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-7);
  }
  header {
    text-align: center;
  }
  h1 {
    margin: 0 0 var(--rt-space-3);
    font: var(--rt-font-heading);
    font-size: 26px;
    line-height: 32px;
    letter-spacing: var(--rt-tracking-tight);
  }
  .lead {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-title);
    font-weight: var(--rt-weight-regular);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: var(--rt-space-6);
  }
  section {
    background: var(--rt-surface-2);
    border: 1px solid var(--rt-border);
    border-radius: var(--rt-radius-lg);
    box-shadow: var(--rt-elev-1);
    padding: var(--rt-space-6);
  }
  .start {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-4);
  }
  .more {
    display: flex;
    flex-wrap: wrap;
    gap: var(--rt-space-4);
  }
  h2 {
    margin: 0 0 var(--rt-space-4);
    font: var(--rt-font-caption);
    text-transform: uppercase;
    letter-spacing: var(--rt-tracking-caps);
    color: var(--rt-fg-muted);
  }
  .hint {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    flex-wrap: wrap;
  }
  .none {
    margin: 0;
    color: var(--rt-fg-muted);
    font: var(--rt-font-body);
  }
  .offer {
    display: flex;
    align-items: center;
    gap: var(--rt-space-3);
    padding: var(--rt-space-3) var(--rt-space-4);
    border: 1px dashed var(--rt-accent);
    border-radius: var(--rt-radius-md);
    background: var(--rt-accent-subtle);
    color: var(--rt-accent-subtle-fg);
    font: var(--rt-font-small);
    cursor: pointer;
    min-width: 0;
  }
  .offer code {
    font-family: var(--rt-font-mono);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 24ch;
    display: inline-block;
    vertical-align: bottom;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .recent button {
    display: flex;
    align-items: center;
    gap: var(--rt-space-4);
    width: 100%;
    min-height: calc(var(--rt-row-h) + 4px);
    padding: 0 var(--rt-space-4);
    border: none;
    border-radius: var(--rt-radius-md);
    background: none;
    color: var(--rt-fg);
    font: var(--rt-font-body);
    text-align: left;
    cursor: pointer;
  }
  .recent button:hover {
    background: var(--rt-bg-hover);
  }
  .r-name {
    font-weight: var(--rt-weight-medium);
    white-space: nowrap;
  }
  .r-loc {
    color: var(--rt-fg-muted);
    font: var(--rt-font-small);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .setup {
    display: flex;
    flex-direction: column;
    gap: var(--rt-space-5);
  }
  .setup h2 {
    margin: 0;
  }
  .fields {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--rt-space-5);
  }
  .row {
    display: flex;
    align-items: center;
    gap: var(--rt-space-5);
    flex-wrap: wrap;
  }
  .label {
    font: var(--rt-font-body);
    font-weight: var(--rt-weight-medium);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--rt-space-4);
  }
  .error {
    margin: 0;
    color: var(--rt-danger);
    font: var(--rt-font-small);
  }
  .drop {
    position: absolute;
    inset: var(--rt-space-5);
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--rt-space-4);
    border: 2px dashed var(--rt-accent);
    border-radius: var(--rt-radius-lg);
    background: color-mix(in srgb, var(--rt-bg) 82%, transparent);
    color: var(--rt-accent);
    font: var(--rt-font-title);
    pointer-events: none;
  }
  @media (max-width: 720px) {
    .grid,
    .fields {
      grid-template-columns: 1fr;
    }
  }
</style>
