<!-- SPDX-License-Identifier: Apache-2.0 -->
<!-- Copyright 2026 The RepoTailor Authors -->
<!-- The view "Repository maintenance" (wave 4, strand B): branches that can go (merged, upstream
     gone, old) with a preview of what a cleanup does, the large files in the history, and the
     health of the repository with the way out of every finding. Cleaning up is one operation:
     ⌘/Ctrl+Z brings every branch back. Large files and health only read. -->
<script lang="ts">
  import { AgeStrip, Treemap, type AgeItem, type ExtensionGitViewProps, type TreemapCell } from "@tailor-kit/git-ui";
  import { Badge, Banner, Button, EmptyState, Spinner } from "@tailor-kit/ui";

  import { fixLabel, type MaintenanceStore, reasonText, size } from "./state.svelte";

  let { props }: ExtensionGitViewProps = $props();
  const store = $derived(props.store as MaintenanceStore | undefined);

  $effect(() => {
    void store?.reloaded;
    void store?.refresh();
  });

  // The graphics (wave 8, strand E): how old the branches that can go are (V12), and the large files
  // of the history as areas (V13).
  const ages = $derived<AgeItem[]>(
    (store?.branches?.candidates ?? []).map((c) => ({
      id: c.name,
      label: c.name,
      days: Math.max(0, Math.floor((Date.now() / 1000 - c.time) / 86_400)),
      state: c.reasons[0] ? reasonText(c.reasons[0]) : undefined,
    })),
  );
  const extension = (path: string) => {
    const name = path.split("/").pop() ?? path;
    const dot = name.lastIndexOf(".");
    return dot > 0 ? name.slice(dot) : "no extension";
  };
  const cells = $derived<TreemapCell[]>(
    (store?.large?.blobs ?? []).map((b) => ({
      id: b.oid + b.path,
      label: b.path.split("/").pop() ?? b.path,
      size: b.size,
      value: size(b.size),
      group: extension(b.path),
      detail: `${b.path}, first in ${b.commit.slice(0, 7)}${b.in_head ? ", in HEAD" : ", history only"}`,
    })),
  );
  let pickedBlob = $state<string | null>(null);
  const pickedInfo = $derived(cells.find((c) => c.id === pickedBlob) ?? null);

  const branchesWord = (n: number) => (n === 1 ? "1 branch" : `${n} branches`);
  const kept = { protected: "protected", current: "checked out here", "checked-out": "checked out in another working tree" } as const;
  const tone = { info: "neutral", warning: "warn", problem: "danger" } as const;
</script>

{#if !store}
  <EmptyState icon="settings" title="Repository maintenance" text="Open this view from the Git panel." />
{:else if !store.loaded}
  <div class="loading"><Spinner /> <span>Looking at the repository…</span></div>
{:else}
  <div class="page">
    {#if store.error}<Banner tone="warn" title="That did not work" data-testid="maint-error">{store.error}</Banner>{/if}
    {#if store.notice}<Banner tone="ok" data-testid="maint-notice">{store.notice}</Banner>{/if}

    <h2>Branches</h2>
    {#if store.branches}
      {@const report = store.branches}
      <p class="muted">
        Local branches only. {#if report.default_branch}Merged means merged into <code>{report.default_branch}</code>.{:else}No default branch was found, so merged branches cannot be told.{/if}
        Deleting is one operation: ⌘/Ctrl+Z brings every branch back at its tip.
      </p>
      {#if report.candidates.length === 0}
        <EmptyState icon="branch" title="Nothing to tidy up" text="No branch is merged, orphaned or old." />
      {:else}
        <section class="picture" aria-label="Age of the branches that can go" data-testid="maint-ages">
          <AgeStrip items={ages} />
        </section>
        <ul class="branches" data-testid="maint-branches">
          {#each report.candidates as c (c.name)}
            <li data-testid="maint-branch" data-branch={c.name}>
              <label>
                <input type="checkbox" checked={store.picked.includes(c.name)} onchange={(e) => store.toggle(c.name, e.currentTarget.checked)} data-testid="maint-pick" />
                <span class="name">{c.name}</span>
              </label>
              {#each c.reasons as r (r.reason)}<Badge value={reasonText(r)} tone="neutral" />{/each}
              {#if c.unique_commits > 0}<Badge value={c.unique_commits === 1 ? "1 commit on no other branch" : `${c.unique_commits} commits on no other branch`} tone="warn" />{/if}
            </li>
          {/each}
        </ul>
        <div class="row">
          <Button size="sm" variant="ghost" onclick={() => store.selectAll()} data-testid="maint-all">Select all</Button>
          <Button variant="secondary" disabled={store.busy || store.picked.length === 0} onclick={() => store.preview()} data-testid="maint-preview">Preview…</Button>
        </div>
      {/if}
      {#if (report.kept ?? []).length > 0}
        <p class="muted small" data-testid="maint-kept">
          Kept: {(report.kept ?? []).map((k) => `${k.name} (${kept[k.why]})`).join(", ")}
        </p>
      {/if}
    {/if}

    {#if store.plan}
      {@const dry = store.plan}
      {@const left = dry.left_behind ?? []}
      <section class="plan" data-testid="maint-plan">
        <h3>Cleanup: what would happen</h3>
        <p>{dry.summary}</p>
        <ul>
          {#each dry.refs as r (r.name)}<li data-testid="maint-plan-ref">{r.name.replace("refs/heads/", "")} is deleted</li>{/each}
        </ul>
        {#if left.length > 0}<p class="muted">{left.length === 1 ? "1 commit is" : `${left.length} commits are`} on no branch afterwards; the backup keeps {left.length === 1 ? "it" : "them"}.</p>{/if}
        {#each dry.warnings ?? [] as w (w)}<Banner tone="warn">{w}</Banner>{/each}
        <div class="row">
          <Button variant="primary" disabled={store.busy} onclick={() => store.cleanup()} data-testid="maint-go">Delete {branchesWord(dry.refs.length)}</Button>
          <Button variant="ghost" onclick={() => store.cancelPlan()} data-testid="maint-cancel">Cancel</Button>
        </div>
      </section>
    {/if}

    <h2>Large files</h2>
    {#if store.large}
      {@const large = store.large}
      <p class="muted">Files over {store.minMiB} MiB anywhere in the history of the branches and tags ({large.scanned_commits} commits looked at). Reading only: RepoTailor does not rewrite history. LFS keeps new large files out of it.</p>
      {#if large.blobs.length === 0}
        <EmptyState icon="file" title="No large files" text="Nothing in the history is over the limit." />
      {:else}
        <section class="picture" aria-label="Largest files as areas" data-testid="maint-treemap">
          <Treemap items={cells} unit="size" selected={pickedBlob} onselect={(id) => (pickedBlob = id)} />
          <p class="muted small" data-testid="maint-treemap-read" aria-live="polite">{pickedInfo ? `${pickedInfo.detail}, ${pickedInfo.value}` : "Click an area to see the file."}</p>
        </section>
        <table data-testid="maint-large">
          <thead><tr><th>File</th><th>Size</th><th>First in</th><th></th></tr></thead>
          <tbody>
            {#each large.blobs as b (b.oid + b.path)}
              <tr data-testid="maint-blob">
                <td class="name">{b.path}</td>
                <td>{size(b.size)}</td>
                <td><code>{b.commit.slice(0, 7)}</code></td>
                <td>
                  {#if b.in_head}<Badge value="in HEAD" tone="info" />{:else}<Badge value="history only" tone="neutral" />{/if}
                  {#if b.lfs}<Badge value="LFS" tone="ok" />{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if large.truncated}<p class="muted small">More files qualify; only the largest are shown.</p>{/if}
      {/if}
    {/if}

    <h2>Health</h2>
    {#if store.health}
      {@const health = store.health}
      {#if health.findings.length === 0}
        <EmptyState icon="check" title="Healthy" text="Nothing to fix." />
      {/if}
      <ul class="findings" data-testid="maint-health">
        {#each health.findings as f (f.id)}
          <li data-testid="maint-finding" data-finding={f.id}>
            <div class="head"><Badge value={f.severity} tone={tone[f.severity]} /> <strong>{f.title}</strong></div>
            <p class="muted">{f.detail}</p>
            {#if f.fix}
              <Button size="sm" variant="secondary" disabled={store.busy} onclick={() => store.fix(f)} data-testid="maint-fix">{fixLabel(f.fix)}</Button>
            {/if}
          </li>
        {/each}
      </ul>
      <p class="muted small" data-testid="maint-stats">
        {health.objects.loose} loose objects, {health.objects.packs} {health.objects.packs === 1 ? "pack" : "packs"}, {size(health.objects.bytes)} on disk.
        RepoTailor's own: {health.own.snapshots} snapshots, {health.own.operations} operations, {size(health.own.bytes)}.
      </p>
    {/if}
  </div>
{/if}

<style>
  .page { padding: 1rem 1.25rem; display: flex; flex-direction: column; gap: 0.75rem; max-width: 56rem; overflow: auto; }
  .loading { display: flex; gap: 0.5rem; align-items: center; padding: 1rem; }
  h2 { margin: 0.5rem 0 0; font-size: 1.1rem; }
  h3 { margin: 0 0 0.25rem; font-size: 1rem; }
  .muted { color: var(--rt-fg-muted, inherit); opacity: 0.8; margin: 0; }
  .small { font-size: 0.85em; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 0.4rem; }
  .branches li, .findings li { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
  .findings li { flex-direction: column; align-items: flex-start; gap: 0.25rem; }
  .plan ul { list-style: disc; padding-left: 1.25rem; }
  .picture { padding: 0.75rem; border: 1px solid var(--rt-border); border-radius: var(--rt-radius-lg); background: var(--rt-surface-2); }
  .row { display: flex; gap: 0.5rem; align-items: center; }
  .name { font-family: var(--rt-font-mono, monospace); }
  table { border-collapse: collapse; width: 100%; }
  th, td { text-align: left; padding: 0.25rem 0.5rem; }
  label { display: inline-flex; gap: 0.4rem; align-items: center; }
</style>
