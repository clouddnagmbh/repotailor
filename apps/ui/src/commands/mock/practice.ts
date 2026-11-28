// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `PracticeApi` (wave 4, strand C) on the kit's in-memory Git. Starting a lesson replaces
// the mock repository with the lesson's start state (the same data as the real lessons), and a
// task is done when the mock repository's state says so: the same checks as `rpt_app::practice`,
// looking at the commits, branches, the working files and the staged changes, never at the way
// there. The mock has no scanner for secrets in history that it could rewrite (the secret rescue
// is not available in it), so "rescue-a-secret" cannot be finished here.
//
// Differences from the real thing: one repository behind every tab (the kit's mock), so starting
// a lesson replaces what the other tabs show; a reset rebuilds the start state and is not
// undoable here; removing does not use a trash.

import type { Core } from "@tailor-kit/git-ui/mock";
import { type MockGit } from "@tailor-kit/git-ui/mock";

import { LESSONS, lesson as findLesson, type Check, type Lesson } from "../../practice/lessons";
import { BackendError, type PracticeApi } from "../backend";
import type { MockTabs } from "../mock";
import type { LessonInfo, OperationResult, PracticeSession, PracticeStarted, RepoSet } from "../types";

const LEARNER = { name: "Practice Learner", email: "learner@practice.invalid" };
const HOME = "/Users/dev/.config/repotailor/practice";

/** A made-up access token (not a real credential). */
const fakeToken = () => ["ghp", "_", "a1B2c3D4e".repeat(4)].join("");
const text = (s: string) => s.replaceAll("{{token}}", fakeToken());

interface Session {
  lesson: Lesson;
  tabId: string;
  started: number;
  startHeads: Map<string, string>;
  startRemote: Map<string, string>;
  done: Set<string>;
}

export class MockPractice implements PracticeApi {
  readonly #git: MockGit;
  readonly #tabs: MockTabs;
  readonly #sessions = new Map<string, Session>();
  #count = 0;

  constructor(git: MockGit, tabs: MockTabs) {
    this.#git = git;
    this.#tabs = tabs;
  }

  get #core(): Core<string> {
    return this.#git as unknown as Core<string>;
  }

  async lessons(): Promise<LessonInfo[]> {
    return LESSONS.map((l) => ({
      id: l.id,
      title: l.title,
      summary: l.summary,
      level: l.level,
      minutes: l.minutes,
      tasks: l.tasks.length,
    }));
  }

  async start(lessonId: string): Promise<PracticeStarted> {
    const lesson = findLesson(lessonId);
    if (!lesson) throw new BackendError("not-found", `there is no lesson called ${lessonId}`);
    const started = Math.floor(Date.now() / 1000) + this.#count;
    const id = `${HOME}/${lesson.id}-${started}/repository`;
    this.#count++;
    this.#tabs.addKnown({ id, name: "repository", location: `~/.config/repotailor/practice/${lesson.id}-${started}/repository`, linked: false });
    const session = await this.#build(lesson, id, started);
    this.#sessions.set(id, session);
    const tabs = await this.#tabs.open(id);
    return { session: await this.#session(session), tabs };
  }

  async progress(): Promise<PracticeSession | null> {
    const id = this.#tabs.activeId;
    const session = id ? this.#sessions.get(id) : undefined;
    return session ? this.#session(session) : null;
  }

  async reset(): Promise<OperationResult> {
    const id = this.#tabs.activeId;
    const old = id ? this.#sessions.get(id) : undefined;
    if (!id || !old) throw new BackendError("not-found", "this is not a practice repository");
    const session = await this.#build(old.lesson, id, old.started);
    this.#sessions.set(id, session);
    return {
      message: `Reset the practice lesson "${old.lesson.title}"`,
      operation: {
        id: `${Math.floor(Date.now() / 1000)}-practice`,
        action: "practice-reset",
        summary: `Reset the practice lesson "${old.lesson.title}"`,
        time: Math.floor(Date.now() / 1000),
        source: "app",
        worktree: "main",
        refs: [],
        undoable: false,
        interrupted: false,
      },
      reload: true,
    };
  }

  async remove(id: string): Promise<RepoSet> {
    if (!this.#sessions.has(id)) throw new BackendError("invalid", "only repositories made by the practice ground can be removed");
    this.#sessions.delete(id);
    return this.#tabs.close(id);
  }

  // ---- building the start state ---------------------------------------------------------------

  async #build(lesson: Lesson, tabId: string, started: number): Promise<Session> {
    const git = this.#git;
    const core = this.#core;
    git.scenario("clean");
    core.store.clear();
    core.branchesMap.clear();
    core.fetched.clear();
    core.tracking.clear();
    core.remote = new Map();
    core.work.clear();
    core.current = "main";
    await git.setIdentity(LEARNER);
    const tip = (b: string) => core.branchesMap.get(b) ?? null;
    for (const step of lesson.setup) {
      if (step.do === "commit") {
        const files: Record<string, string | null> = {};
        for (const [p, c] of Object.entries(step.files ?? {})) files[p] = text(c);
        for (const p of step.remove ?? []) files[p] = null;
        if (step.branch === "main") {
          core.localCommit(files, step.message, LEARNER.name);
        } else {
          const parent = tip(step.branch) ?? tip(step.from ?? "main");
          const tree = new Map(parent ? core.store.get(parent)!.tree : []);
          for (const [p, c] of Object.entries(files)) {
            if (c === null) tree.delete(p);
            else tree.set(p, c);
          }
          core.branchesMap.set(step.branch, core.newCommit(parent ? [parent] : [], tree, step.message, LEARNER.name));
        }
      } else if (step.do === "publish") {
        const oid = tip(step.branch);
        if (!oid) throw new BackendError("invalid", `no branch ${step.branch} to publish`);
        core.remote.set(step.branch, oid);
        core.fetched.set(step.branch, oid);
        core.tracking.add(step.branch);
      } else {
        core.writeWork(step.path, text(step.content));
      }
    }
    return {
      lesson,
      tabId,
      started,
      startHeads: new Map(core.branchesMap as Map<string, string>),
      startRemote: new Map(core.remote),
      done: new Set(),
    };
  }

  // ---- checking the tasks ---------------------------------------------------------------------

  async #session(s: Session): Promise<PracticeSession> {
    const tasks = s.lesson.tasks;
    const forward: boolean[] = [];
    for (const [i, t] of tasks.entries()) {
      const gate = !t.after_previous || (i > 0 && forward[i - 1] === true);
      forward[i] = s.done.has(t.id) || (gate && (await this.#check(s, t.check)));
    }
    const done = [...forward];
    for (let i = tasks.length - 2; i >= 0; i--) {
      const next = tasks[i + 1]!;
      if (!done[i] && done[i + 1] && !next.after_previous && !next.independent) done[i] = true;
    }
    s.done = new Set(tasks.filter((_, i) => done[i]).map((t) => t.id));
    return {
      lesson: s.lesson.id,
      title: s.lesson.title,
      worktree: s.tabId,
      started: s.started,
      tasks: tasks.map((t, i) => ({
        id: t.id,
        title: t.title,
        instructions: t.instructions,
        ...(t.hint ? { hint: t.hint } : {}),
        ...(t.command?.length ? { command: t.command } : {}),
        done: done[i] === true,
      })),
      finished: done.every(Boolean),
    };
  }

  #beyond(tip: string, other: string | null | undefined): string[] {
    const core = this.#core;
    const hidden = other ? core.ancestors(other) : new Set<string>();
    return [...core.ancestors(tip)].filter((o) => !hidden.has(o));
  }

  async #check(s: Session, c: Check): Promise<boolean> {
    const core = this.#core;
    const tip = (b: string) => core.branchesMap.get(b) ?? undefined;
    switch (c.kind) {
      case "all":
        for (const x of c.checks) if (!(await this.#check(s, x))) return false;
        return true;
      case "any":
        for (const x of c.checks) if (await this.#check(s, x)) return true;
        return false;
      case "tracked": {
        if (core.headTree().has(c.path)) return true;
        try {
          const d = await this.#git.indexDiff(c.path, "staged");
          return d.old !== d.new;
        } catch {
          return false;
        }
      }
      case "in_branch": {
        const t = tip(c.branch);
        return t !== undefined && core.store.get(t)!.tree.has(c.path);
      }
      case "published": {
        const t = tip(c.branch);
        return t !== undefined && core.remote?.get(c.branch) === t;
      }
      case "branch_exists":
        return tip(c.name) !== undefined;
      case "branch_missing":
        return tip(c.name) === undefined;
      case "branch_at_start":
        return tip(c.name) !== undefined && tip(c.name) === s.startHeads.get(c.name);
      case "ahead_of_start": {
        const t = tip(c.branch);
        const start = s.startHeads.get(c.base);
        return t !== undefined && start !== undefined && t !== start && core.ancestors(t).has(start);
      }
      case "merged": {
        const b = tip(c.branch);
        const i = tip(c.into);
        return b !== undefined && i !== undefined && s.startHeads.get(c.into) !== b && core.ancestors(i).has(b);
      }
      case "merge_in_progress":
        return core.mergeHead !== null;
      case "conflicts_resolved":
        return core.conflicts.size === 0;
      case "head_file": {
        const t = core.headTree().get(c.path);
        return t !== undefined && (c.contains ?? []).every((x) => t.includes(x)) && !(c.lacks ?? []).some((x) => t.includes(x));
      }
      case "ahead_count": {
        const t = tip(c.branch);
        return t !== undefined && this.#beyond(t, core.fetched.get(c.of.replace(/^origin\//, ""))).length === c.count;
      }
      case "tree_unchanged": {
        const t = tip(c.branch);
        const start = s.startHeads.get(c.branch);
        if (!t || !start) return false;
        const a = core.store.get(t)!.tree;
        const b = core.store.get(start)!.tree;
        return a.size === b.size && [...a].every(([p, v]) => b.get(p) === v);
      }
      case "ahead_subjects_none_of": {
        const t = tip(c.branch);
        if (!t) return false;
        const subjects = this.#beyond(t, core.fetched.get(c.of.replace(/^origin\//, ""))).map((o) =>
          (core.store.get(o)!.message.split("\n")[0] ?? "").toLowerCase(),
        );
        return !subjects.some((x) => c.words.some((w) => x.includes(w.toLowerCase())));
      }
      case "since_start_count": {
        const t = tip(c.branch);
        return t !== undefined && this.#beyond(t, s.startRemote.get(c.remote)).length === c.count;
      }
      case "scan_clean": {
        const pattern = /ghp_[A-Za-z0-9]{36}/;
        for (const [name, oid] of core.branchesMap) {
          if (!oid) continue;
          for (const o of core.ancestors(oid)) {
            for (const file of core.store.get(o)!.tree.values()) if (pattern.test(file)) return false;
          }
          void name;
        }
        return true;
      }
    }
  }
}
