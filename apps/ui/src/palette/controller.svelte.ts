// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The command palette (⌘K), one per window. The view (`CommandPalette.svelte`) draws what is in
// here. The palette runs commands that exist elsewhere (extension actions, wizards, window
// commands); it changes nothing itself.

import { relativeTime, type GitHost, type GitViews } from "@tailor-kit/git-ui";
import { fuzzyFilter } from "@tailor-kit/shell";

import type { AppState } from "../state/app.svelte";
import { openBranchSwitcher } from "../branches";
import { collectCommands, mergeRows } from "./collect";
import { loadRecent, MODES, parseQuery, rankCommands, remember, saveRecent, type Mode, type PaletteRow, type PlanLine } from "./model";

export interface PaletteDeps {
  views: GitViews;
  host?: () => GitHost;
}

/** What a search of commits or files shows at most. */
const RESULTS = 50;
/** Rows drawn at most; typing narrows the rest. */
const SHOWN = 80;
const FILE_LIMIT = 8000;
const SEARCH_DELAY_MS = 120;

export class Palette {
  open = $state(false);
  query = $state("");
  index = $state(0);
  /** Only commands of this group (the sparkle of the context bar asks for `"ai"`). */
  only = $state<"ai" | null>(null);
  loading = $state(false);
  /** The one-line plan of the highlighted row, if it has one. */
  plan = $state<PlanLine | null>(null);
  /** Shown instead of the plan when running the row failed. */
  error = $state<string | null>(null);

  #deps: PaletteDeps;
  #commands = $state.raw<PaletteRow[]>([]);
  #merges = $state.raw<PaletteRow[]>([]);
  #planSeq = 0;
  #recent = $state.raw<string[]>(loadRecent());
  #commits = $state.raw<PaletteRow[]>([]);
  #files = $state.raw<string[]>([]);
  #filesFor = -1;
  #seq = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    readonly app: AppState,
    deps: PaletteDeps,
  ) {
    this.#deps = deps;
  }

  bind(deps: PaletteDeps): void {
    this.#deps = deps;
  }

  readonly parsed = $derived(parseQuery(this.query));
  readonly mode: Mode = $derived(this.parsed.mode);

  /** Every row of the current mode. */
  readonly matches = $derived.by<PaletteRow[]>(() => {
    const { mode, rest } = this.parsed;
    if (mode === "help") return this.#help();
    if (mode === "commits") return this.#commits;
    if (mode === "files") return this.#fileRows(rest);
    const pool = this.only === "ai" ? this.#commands.filter((r) => r.ai) : this.#commands;
    // The merge rows are there only when someone asks for a merge.
    const withMerges = /\bmerge\b/i.test(rest) && this.only === null ? [...pool, ...this.#merges] : pool;
    return rankCommands(withMerges, rest, this.#recent);
  });

  /** The rows that are drawn: the first `SHOWN` of the matches (typing narrows the rest). */
  readonly rows = $derived(this.matches.slice(0, SHOWN));

  readonly current = $derived(this.rows[Math.min(this.index, this.rows.length - 1)]);

  /** Opens the palette. `query` is typed already (`">"`, `"#fix"`); `only: "ai"` lists just the
   *  AI group. */
  show(options: { query?: string; only?: "ai" } = {}): void {
    this.#commands = collectCommands(this.app, this.#deps.views, this.#deps.host?.());
    this.#recent = loadRecent();
    this.only = options.only ?? null;
    this.index = 0;
    this.error = null;
    this.plan = null;
    this.open = true;
    this.setQuery(options.query ?? "");
    void this.#loadMerges();
  }

  close(): void {
    this.open = false;
    clearTimeout(this.#timer);
  }

  toggle(): void {
    if (this.open) this.close();
    else this.show();
  }

  setQuery(text: string): void {
    this.query = text;
    this.index = 0;
    this.error = null;
    void this.loadPlan();
    const { mode, rest } = parseQuery(text);
    clearTimeout(this.#timer);
    if (mode === "branches") {
      // The branch switcher is the better list for branches and tags; hand over what was typed.
      this.close();
      openBranchSwitcher(this.app, rest);
    } else if (mode === "commits") {
      this.loading = true;
      this.#timer = setTimeout(() => void this.#searchCommits(rest), rest === "" ? 0 : SEARCH_DELAY_MS);
    } else if (mode === "files") {
      void this.#loadFiles();
    }
  }

  move(by: number): void {
    if (this.rows.length > 0) this.index = Math.max(0, Math.min(this.rows.length - 1, Math.min(this.index, this.rows.length - 1) + by));
    this.error = null;
    void this.loadPlan();
  }

  hover(i: number): void {
    if (i === this.index) return;
    this.index = i;
    void this.loadPlan();
  }

  /** The plan line of the highlighted row (a read). */
  async loadPlan(): Promise<void> {
    const seq = ++this.#planSeq;
    // The rows of this tick are not settled until the derived value was read once more.
    await Promise.resolve();
    const plan = this.current?.plan;
    if (!plan) {
      this.plan = null;
      return;
    }
    try {
      const line = await plan();
      if (seq === this.#planSeq) this.plan = line;
    } catch {
      if (seq === this.#planSeq) this.plan = null;
    }
  }

  async #loadMerges(): Promise<void> {
    try {
      const rows = await this.app.backend.branches.list();
      const current = rows.find((r) => r.current)?.name;
      this.#merges = current ? mergeRows(this.app, current, rows.filter((r) => !r.current).map((r) => r.name)) : [];
    } catch {
      this.#merges = [];
    }
  }

  /** Runs the row: closes the palette first (focus goes back), then the command; a failure is
   *  shown like every other (`AppState.error`). */
  async run(row: PaletteRow | undefined = this.current): Promise<void> {
    if (!row) return;
    if (row.kind === "help") {
      this.setQuery(row.id.slice("help:".length));
      return;
    }
    if (row.kind === "command") {
      this.#recent = remember(this.#recent, row.id);
      saveRecent(this.#recent);
    }
    // A row with a plan that Git would refuse says why and stays open; nothing ran.
    if (row.plan && this.plan?.blocked && row === this.current) {
      this.error = this.plan.text;
      return;
    }
    this.close();
    try {
      await row.run();
    } catch (e) {
      this.app.error = e instanceof Error ? e.message : String(e);
    }
  }

  #help(): PaletteRow[] {
    return MODES.map((m) => ({
      id: `help:${m.prefix === ">" ? "" : m.prefix}`,
      kind: "help" as const,
      title: `${m.prefix}  ${m.title}`,
      detail: m.hint,
      group: "Help",
      run: () => {},
    }));
  }

  async #searchCommits(text: string): Promise<void> {
    const seq = ++this.#seq;
    const git = this.app.backend.git;
    try {
      const views = this.#deps.views;
      const show = (oid: string) => () => views.open({ kind: "graph", select: oid });
      let rows: PaletteRow[];
      if (/^[0-9a-f]{4,40}$/i.test(text)) {
        const c = await git.commitInfo(text).catch(() => null);
        rows = c ? [commitRow(c.oid, c.message.split("\n")[0] ?? "", c.author.name, c.author.time, show(c.oid))] : [];
      } else if (text === "") {
        const log = await git.log(RESULTS);
        rows = log.map((c) => commitRow(c.oid, c.summary, c.author, c.time, show(c.oid)));
      } else {
        const page = await git.searchHistory({ message: text, limit: RESULTS });
        rows = page.hits.map((h) => commitRow(h.commit.oid, h.commit.summary, h.commit.author, h.commit.time, show(h.commit.oid)));
        if (rows.length === 0) {
          const byAuthor = await git.searchHistory({ author: text, limit: RESULTS });
          rows = byAuthor.hits.map((h) => commitRow(h.commit.oid, h.commit.summary, h.commit.author, h.commit.time, show(h.commit.oid)));
        }
      }
      if (seq === this.#seq) this.#commits = rows;
    } catch {
      if (seq === this.#seq) this.#commits = [];
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  /** Every file of the working tree, read folder by folder once per reload. */
  async #loadFiles(): Promise<void> {
    if (this.#filesFor === this.app.reloadCount) return;
    this.#filesFor = this.app.reloadCount;
    this.loading = true;
    const files: string[] = [];
    try {
      let level = ["/"];
      for (let depth = 0; level.length > 0 && depth < 12 && files.length < FILE_LIMIT; depth++) {
        const entries = await Promise.all(level.map((dir) => this.app.backend.git.fileTree(null, dir).catch(() => [])));
        level = [];
        for (const list of entries) {
          for (const e of list) {
            if (e.ignored) continue;
            if (e.kind === "dir") level.push(e.path);
            else files.push(e.path);
          }
        }
      }
      this.#files = files.sort();
    } finally {
      this.loading = false;
    }
  }

  #fileRows(query: string): PaletteRow[] {
    const views = this.#deps.views;
    const list = query === "" ? this.#files.slice(0, RESULTS) : fuzzyFilter(this.#files, query, (p) => p).slice(0, RESULTS);
    return list.map((path) => ({
      id: `file:${path}`,
      kind: "file" as const,
      title: path.slice(path.lastIndexOf("/") + 1),
      detail: path,
      group: "Files",
      icon: "file",
      run: () => views.open({ kind: "file", path }),
    }));
  }
}

function commitRow(oid: string, summary: string, author: string, time: number, run: () => unknown): PaletteRow {
  return {
    id: `commit:${oid}`,
    kind: "commit",
    title: summary,
    detail: `${oid.slice(0, 7)} · ${author} · ${relativeTime(time)}`,
    group: "Commits",
    icon: "commit",
    run,
  };
}
