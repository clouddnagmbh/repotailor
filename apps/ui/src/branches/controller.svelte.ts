// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The branch switcher (⌘B), docs/wellen/welle-8.md section 5. One controller per app window; the
// view (`BranchSwitcher.svelte`) only draws what is in here. Everything that changes the
// repository goes through the Git actions of the backend (`switch`, `create-branch`), which are
// operations with a plan, a backup ref and an undo; the switcher itself never writes.

import { openGitWizard, refNameProblem, type GitHost, type GitPlan, type GitViews } from "@tailor-kit/git-ui";

import type { BranchOverview } from "../commands/types";
import type { AppState } from "../state/app.svelte";
import { backApi } from "./previous";
import { createRow, filterRows, startPoints, tagRows, toRows, words, type SwitcherRow } from "./model";

/** What the controller needs from the window; the host is optional (tests without wizards). */
export interface SwitcherDeps {
  views: GitViews;
  host?: () => GitHost;
}

export interface RowAction {
  id: string;
  label: string;
  run: () => unknown;
}

const PLAN_DELAY_MS = 150;

export class BranchSwitcher {
  open = $state(false);
  query = $state("");
  index = $state(0);
  loading = $state(false);
  /** The last failure (a refused switch, a failed read), shown in the footer. */
  error = $state<string | null>(null);
  /** The one-line plan of the highlighted row. */
  plan = $state<{ text: string; blocked: boolean } | null>(null);
  /** ⌥Enter: the menu of the highlighted row. */
  menu = $state<{ row: SwitcherRow; items: RowAction[]; index: number } | null>(null);
  /** Which start point ⇥ chose for a new branch. */
  startIndex = $state(0);

  #overviews = $state.raw<BranchOverview[]>([]);
  #tags = $state.raw<string[]>([]);
  /** The commit the checked-out branch points at (a graph selects it by default). */
  #currentTip = $state<string | null>(null);
  #deps: SwitcherDeps;
  #planSeq = 0;
  #planCache = new Map<string, { text: string; blocked: boolean } | null>();

  constructor(
    readonly app: AppState,
    deps: SwitcherDeps,
  ) {
    this.#deps = deps;
  }

  /** The window's current wiring (a remounted shell hands in new views). */
  bind(deps: SwitcherDeps): void {
    this.#deps = deps;
  }

  now = () => Math.floor(Date.now() / 1000);

  readonly #branchRows = $derived(toRows(this.#overviews, this.now()));
  readonly #tagRows = $derived(tagRows(this.#tags));
  readonly filtered = $derived(filterRows(this.#branchRows, this.#tagRows, this.query));
  readonly words = $derived(words(this.query));
  /** Name of the checked-out branch, `null` when detached or unknown. */
  readonly currentName = $derived(this.#overviews.find((o) => o.current)?.name ?? null);
  /** Start points ⇥ cycles through (first: the current branch). */
  readonly starts = $derived.by(() => startPoints(this.currentName, this.app.nav.current?.selection.commit, this.filtered.rows, this.#currentTip));
  readonly start = $derived(this.starts[this.startIndex % Math.max(1, this.starts.length)] ?? "HEAD");
  readonly create = $derived(createRow(this.query, this.#branchRows, this.start, refNameProblem));
  /** What is listed: the matches, then the row that creates the branch. */
  readonly rows = $derived(this.create ? [...this.filtered.rows, this.create] : this.filtered.rows);
  readonly current = $derived(this.rows[Math.min(this.index, this.rows.length - 1)]);

  #planTimer: ReturnType<typeof setTimeout> | undefined;

  async show(initial = ""): Promise<void> {
    this.query = initial;
    this.index = 0;
    this.startIndex = 0;
    this.error = null;
    this.menu = null;
    this.plan = null;
    this.open = true;
    this.#planCache.clear();
    await this.refresh();
  }

  close(): void {
    clearTimeout(this.#planTimer);
    this.open = false;
    this.menu = null;
  }

  toggle(): void {
    if (this.open) this.close();
    else void this.show();
  }

  /** Reads the rows again (cheap: one read of refs and the reflog on the native side). */
  async refresh(): Promise<void> {
    this.loading = this.#overviews.length === 0;
    try {
      const [overviews, refs] = await Promise.all([this.app.backend.branches.list(), this.app.backend.git.refs()]);
      this.#overviews = overviews;
      this.#tags = refs.filter((r) => r.kind === "tag").map((r) => r.name);
      this.#currentTip = refs.find((r) => r.current)?.target ?? null;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
    } finally {
      this.loading = false;
    }
    void this.loadPlan();
  }

  setQuery(text: string): void {
    this.query = text;
    this.index = 0;
    this.startIndex = 0;
    this.error = null;
    // The plan line can wait for a pause in the typing; the list must not.
    clearTimeout(this.#planTimer);
    this.#planTimer = setTimeout(() => void this.loadPlan(), PLAN_DELAY_MS);
  }

  move(by: number): void {
    if (this.rows.length === 0) return;
    this.index = Math.max(0, Math.min(this.rows.length - 1, Math.min(this.index, this.rows.length - 1) + by));
    this.error = null;
    void this.loadPlan();
  }

  hover(i: number): void {
    if (i !== this.index) {
      this.index = i;
      void this.loadPlan();
    }
  }

  /** ⇥: the next start point of the new branch. */
  nextStart(): void {
    if (this.starts.length > 1) this.startIndex = (this.startIndex + 1) % this.starts.length;
  }

  /** One line under the list: what Enter on the highlighted row would do. A read; nothing moves. */
  async loadPlan(): Promise<void> {
    const row = this.current;
    const seq = ++this.#planSeq;
    if (!row || row.kind === "create" || row.current) {
      this.plan = row?.kind === "create" ? { text: `Creates ${row.name} from ${row.start} and switches to it.`, blocked: false } : null;
      return;
    }
    const key = `${this.app.reloadCount}:${row.target}`;
    if (this.#planCache.has(key)) {
      this.plan = this.#planCache.get(key) ?? null;
      return;
    }
    let result: { text: string; blocked: boolean } | null = null;
    try {
      const plan = await this.app.backend.git.plan({ action: "switch", target: row.target });
      result = describePlan(plan, row);
    } catch {
      result = null;
    }
    this.#planCache.set(key, result);
    if (seq === this.#planSeq) this.plan = result;
  }

  /** Enter: switches (or creates). The switcher stays open and says why when it is refused. */
  async choose(row: SwitcherRow | undefined = this.current): Promise<boolean> {
    if (!row) return false;
    if (row.current) {
      this.close();
      return true;
    }
    try {
      const git = this.app.backend.git;
      if (row.kind === "create") {
        await git.apply({ action: "create-branch", name: row.name, start: row.start ?? "HEAD", switch: true });
      } else if (row.previous && backApi(this.app.backend)) {
        await backApi(this.app.backend)!.switchBack();
      } else {
        await git.apply({ action: "switch", target: row.target });
      }
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      return false;
    }
    this.close();
    await this.app.reload();
    return true;
  }

  /** ⌘Enter: the branch in a worktree of its own, opened as a tab. */
  async chooseInWorktree(row: SwitcherRow | undefined = this.current): Promise<boolean> {
    const tab = this.app.activeTab;
    if (!row || !tab || row.kind === "create" || row.kind === "tag") return false;
    const short = row.kind === "remote" ? row.name.replace(/^[^/]+\//, "") : row.name;
    const path = `${tab.id}-${short.replaceAll("/", "-")}`;
    try {
      await this.app.backend.submodules.addWorktree(row.kind === "remote" ? { path, branch: row.target, new_branch: short } : { path, branch: row.target });
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      return false;
    }
    this.close();
    await this.app.open(path);
    return true;
  }

  /** ⌥Enter: the menu of the highlighted row. */
  openMenu(): void {
    const row = this.current;
    if (!row || row.kind === "create") return;
    const items = this.#actions(row);
    if (items.length > 0) this.menu = { row, items, index: 0 };
  }

  closeMenu(): void {
    this.menu = null;
  }

  moveMenu(by: number): void {
    const m = this.menu;
    if (m) m.index = Math.max(0, Math.min(m.items.length - 1, m.index + by));
  }

  async runMenu(): Promise<void> {
    const item = this.menu?.items[this.menu.index];
    if (!item) return;
    this.close();
    try {
      await item.run();
    } catch (e) {
      this.app.error = e instanceof Error ? e.message : String(e);
    }
  }

  #actions(row: SwitcherRow): RowAction[] {
    const { views, host } = this.#deps;
    const cur = this.currentName;
    const wizard = (kind: Parameters<typeof openGitWizard>[1]["kind"], preset: Record<string, unknown>) => () => {
      const h = host?.();
      if (!h) throw new Error("This needs the Git views.");
      return openGitWizard(h, { kind, preset });
    };
    const out: RowAction[] = [];
    if (row.kind === "tag") {
      if (cur) out.push({ id: "compare", label: `Compare with ${cur}`, run: () => views.open({ kind: "compare", from: row.target, to: cur }) });
      out.push({ id: "delete", label: "Delete tag…", run: wizard("delete-tag", { name: row.name }) });
    } else {
      if (!row.current && cur) out.push({ id: "merge", label: `Merge into ${cur}…`, run: wizard("merge", { from: row.target }) });
      if (!row.current && cur) out.push({ id: "compare", label: `Compare with ${cur}`, run: () => views.open({ kind: "compare", from: cur, to: row.target }) });
      if (row.kind === "local") out.push({ id: "rename", label: "Rename…", run: wizard("rename-branch", { from: row.name }) });
      if (row.kind === "local" && !row.current) out.push({ id: "delete", label: "Delete…", run: wizard("delete-branch", { name: row.name }) });
    }
    out.push({ id: "copy", label: "Copy name", run: () => navigator.clipboard.writeText(row.name) });
    return out;
  }
}

/** The plan as one line: parking and tracking in the plan's own words, a block as the reason. */
export function describePlan(plan: GitPlan, row: SwitcherRow): { text: string; blocked: boolean } | null {
  if (plan.blocked) return { text: plan.blocked.message, blocked: true };
  const steps = plan.steps.filter((s) => /park|bring|creat|track/i.test(s));
  if (steps.length > 0) return { text: steps.join(" "), blocked: false };
  if (row.kind === "remote") return { text: `Creates ${row.name.replace(/^[^/]+\//, "")} tracking ${row.name} and switches to it.`, blocked: false };
  return null;
}
