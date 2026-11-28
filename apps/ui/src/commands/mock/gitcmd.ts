// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Mock of `GitCommandApi` (wave 4, strand A) on the kit's in-memory Git. It splits like `sh`
// (quotes, backslash, comments, lines, `&&`, `;`; pipes, redirections, `$(…)`, backticks and
// variables refused) and knows a part of the forms of `rpt_app::gitcmd` (the table lives in
// Rust; the mock covers what the dev harness and the Playwright run show): switch, checkout,
// branch, merge, tag, commit -m, reset, revert, cherry-pick, stash, push, pull, fetch, log,
// status, diff, show. Plans come from the mock Git (with `command`), rewriting steps are dry
// runs of the mock, a run is one operation of `MockUndo`.

import type { GitApi } from "@tailor-kit/git-ui/api";
import type { GitAction, GitPlan } from "@tailor-kit/git-ui/types";

import { BackendError, type GitCommandApi } from "../backend";
import type { CommandParse, CommandPlan, CommandStep, FlagNote, OperationResult, ParsedCommand } from "../types";
import type { MockDryRun } from "./dryrun";
import type { MockUndo } from "./undo";

/** As `rpt_app::gitcmd::MAX_INPUT`. */
export const MAX_INPUT = 8 * 1024;

interface Segment {
  words: string[];
  problem?: string;
}

const PIPE = "Pipes (|) are not run: RepoTailor runs no shell. Run this in a terminal.";
const REDIRECT = "Redirections (>, <) are not run: RepoTailor writes no files for a pasted command. Run this in a terminal.";
const SUBST = "Command substitution ($(…) or backticks) is not run: RepoTailor runs no shell. Run this in a terminal.";
const VARIABLE = "Shell variables ($NAME) are not expanded: write the value instead.";
const QUOTE = "A quote is not closed: the text ends inside it.";

/** Splits like `sh` (the rules of `rpt_app::gitcmd::shell`, without globs and groups). */
export function split(text: string): Segment[] {
  const out: Segment[] = [];
  let words: string[] = [];
  let word = "";
  let inWord = false;
  let problem: string | undefined;
  const fail = (p: string) => (problem ??= p);
  const endWord = () => {
    if (inWord && !problem) words.push(word);
    word = "";
    inWord = false;
  };
  const endCommand = () => {
    endWord();
    if (words.length > 0 || problem) out.push(problem ? { words, problem } : { words });
    words = [];
    problem = undefined;
  };
  const dollar = (next: string | undefined) => {
    if (next === "(") fail(SUBST);
    else if (next !== undefined && /[A-Za-z0-9_{?!#@*$-]/.test(next)) fail(VARIABLE);
    else word += "$";
  };
  let lineStart = true;
  for (let i = 0; i < text.length; ) {
    if (lineStart) {
      const m = /^[ \t]*\$ /.exec(text.slice(i));
      if (m) i += m[0].length;
      lineStart = false;
      continue;
    }
    const c = text[i]!;
    const n = text[i + 1];
    if (c === "\n") {
      endCommand();
      lineStart = true;
      i++;
    } else if (c === " " || c === "\t" || c === "\r") {
      endWord();
      i++;
    } else if (c === "#" && !inWord) {
      while (i < text.length && text[i] !== "\n") i++;
    } else if (c === ";") {
      endCommand();
      i++;
    } else if (c === "&" && n === "&") {
      endCommand();
      i += 2;
    } else if (c === "|" || c === "&") {
      endWord();
      fail(c === "|" ? PIPE : "\"&\" (run in the background) is not run: RepoTailor runs no shell. Run this in a terminal.");
      i += n === c ? 2 : 1;
    } else if (c === ">" || c === "<") {
      if (/^\d+$/.test(word)) {
        word = "";
        inWord = false;
      }
      endWord();
      fail(REDIRECT);
      i++;
    } else if (c === "`") {
      fail(SUBST);
      i++;
    } else if (c === "$") {
      inWord = true;
      dollar(n);
      i++;
    } else if (c === "\\") {
      inWord = true;
      if (n === "\n") i += 2;
      else if (n !== undefined) {
        word += n;
        i += 2;
      } else i++;
    } else if (c === "'") {
      inWord = true;
      const end = text.indexOf("'", i + 1);
      if (end < 0) {
        fail(QUOTE);
        i = text.length;
      } else {
        word += text.slice(i + 1, end);
        i = end + 1;
      }
    } else if (c === '"') {
      inWord = true;
      i++;
      for (;;) {
        const d = text[i];
        if (d === undefined) {
          fail(QUOTE);
          break;
        }
        if (d === '"') {
          i++;
          break;
        }
        if (d === "\\" && text[i + 1] !== undefined && '$`"\\\n'.includes(text[i + 1]!)) {
          if (text[i + 1] !== "\n") word += text[i + 1];
          i += 2;
        } else if (d === "`") {
          fail(SUBST);
          i++;
        } else if (d === "$") {
          dollar(text[i + 1]);
          i++;
        } else {
          word += d;
          i++;
        }
      }
    } else {
      inWord = true;
      word += c;
      i++;
    }
  }
  endCommand();
  return out;
}

/** Quotes a word for `sh` where needed. */
export function quote(w: string): string {
  return /^[A-Za-z0-9_./:=@%+,^~{}-]+$/.test(w) && !w.startsWith("~") && !w.startsWith("#") ? w : `'${w.replace(/'/g, "'\\''")}'`;
}

/** The Git command of an action (the mock's part of `rpt_app::gitcmd::command_for`). */
export function commandFor(a: GitAction): string[] {
  const line = (...ws: string[]) => [ws.map(quote).join(" ")];
  switch (a.action) {
    case "create-branch":
      return line(...(a.switch ? ["git", "switch", "-c", a.name] : ["git", "branch", a.name]), ...(a.start !== "HEAD" ? [a.start] : []));
    case "switch":
      return line("git", "switch", a.target);
    case "delete-branch":
      return line("git", "branch", a.force ? "-D" : "-d", a.name);
    case "merge":
      return line("git", "merge", a.from);
    case "pull":
      return line("git", "pull", "--no-rebase");
    case "push":
      return line("git", "push");
    case "fetch":
      return line("git", "fetch", ...(a.remote ? [a.remote] : []));
    case "stash":
      return line("git", "stash", "push", "-u", ...(a.message ? ["-m", a.message] : []));
    case "unstash":
      return line("git", "stash", a.keep ? "apply" : "pop", ...(a.index ? [`stash@{${a.index}}`] : []));
    case "revert":
      return line("git", "revert", "--no-edit", a.commit);
    case "cherry-pick":
      return line("git", "cherry-pick", a.commit);
    case "reset":
      return line("git", "reset", a.mode === "discard" ? "--hard" : "--mixed", a.target);
    case "create-tag":
      return line("git", "tag", ...(a.message ? ["-a", "-m", a.message] : []), a.name, ...(a.target !== "HEAD" ? [a.target] : []));
    case "delete-tag":
      return line("git", "tag", "-d", a.name);
    case "commit":
      return line("git", "commit", "-m", a.message, ...(a.staged ? [] : ["--", ...(a.paths ?? []).map((p) => p.replace(/^\//, ""))]));
    case "amend":
      return line("git", "commit", "--amend", ...(a.message ? ["-m", a.message] : ["--no-edit"]));
    default:
      return [];
  }
}

const TERMINAL = "Run this in a terminal.";

interface Form {
  /** Options the mock knows, with their meaning (as in the Rust table). */
  opts: Record<string, string>;
  /** Refused options: why. */
  refuse?: Record<string, string>;
  /** Options that take a value. */
  values?: string[];
}

const FORMS: Record<string, Form> = {
  switch: { opts: { "-c": "Creates a new branch with this name first, then switches to it.", "--create": "Creates a new branch with this name first, then switches to it.", "-d": "Switches to a commit without being on a branch (detached HEAD).", "--detach": "Switches to a commit without being on a branch (detached HEAD)." }, values: ["-c", "--create"] },
  checkout: { opts: { "-b": "Creates a new branch with this name first, then switches to it." }, values: ["-b"] },
  branch: { opts: { "-d": "Deletes the branch; Git refuses when its commits are not merged.", "-D": "Deletes the branch even when its commits are on no other branch (a backup keeps them).", "-a": "Lists local and remote branches." } },
  merge: { opts: { "--abort": "Stops the merge in progress and goes back to where it started." }, refuse: { "--no-ff": "RepoTailor moves the branch forward when it can; use git merge without --no-ff." } },
  pull: { opts: { "--no-rebase": "Merges the fetched commits into your branch." } },
  push: {
    opts: { "-u": "Links the branch to the remote branch, so later pushes and pulls know where to go." },
    refuse: {
      "-f": "A force push without a lease can throw away commits others pushed. Use --force-with-lease: it only replaces what you have seen.",
      "--force": "A force push without a lease can throw away commits others pushed. Use --force-with-lease: it only replaces what you have seen.",
    },
  },
  fetch: { opts: { "--all": "Fetches from every remote." } },
  stash: { opts: { "-u": "Also parks new files that are not tracked yet.", "-m": "Gives the parked changes a description." }, values: ["-m"] },
  revert: { opts: { "--no-edit": "Takes Git's message (\"Revert …\") as it is." } },
  "cherry-pick": { opts: {} },
  reset: {
    opts: {
      "--hard": "Moves the branch and makes every tracked file match it: uncommitted changes are thrown away (a backup keeps them).",
      "--mixed": "Moves the branch; the files keep their content and show as unstaged changes (the default).",
    },
  },
  tag: { opts: { "-a": "Makes an annotated tag (with a message, an author and a date).", "-m": "The tag's message (makes it annotated).", "-d": "Deletes the tag here (not on the server)." }, values: ["-m"] },
  commit: { opts: { "-m": "The commit message; several -m become separate paragraphs.", "-a": "Commits every change to tracked files, staged or not (new files stay out).", "--amend": "Replaces the last commit instead of making a new one (a backup keeps the old one).", "--no-edit": "Keeps the message as it is (with --amend)." }, values: ["-m"] },
  log: { opts: { "--oneline": "One line per commit.", "--graph": "Draws the branches next to the commits.", "--all": "Shows every branch, not only the current one." } },
  status: { opts: { "-s": "A short list.", "--short": "A short list." } },
  diff: { opts: { "--staged": "Shows the staged changes." } },
  show: { opts: {} },
};

const REWRITING = new Set<GitAction["action"]>(["reset", "amend", "rebase", "rewrite"]);

function rewrites(step: CommandStep): boolean {
  return step.step === "action" && (REWRITING.has(step.action.action) || (step.action.action === "delete-branch" && step.action.force === true));
}

export class MockGitCommand implements GitCommandApi {
  constructor(
    private readonly git: () => GitApi,
    private readonly undo: () => MockUndo,
    private readonly dry: () => MockDryRun,
  ) {}

  #one(words: string[], problem: string | undefined): ParsedCommand {
    const base = { argv: words, exact: false };
    if (words[0] !== "git") {
      return { ...base, kind: "not-git", summary: "Not a Git command.", reason: problem ?? "Only git commands are understood; RepoTailor runs no other programs. Run this in a terminal." };
    }
    const sub = words[1] ?? "";
    if (problem) return { ...base, kind: "unsupported", summary: `git ${sub}, with shell syntax around it.`, reason: problem };
    if (sub === "-C") return { ...base, kind: "unsupported", summary: "git with the option -C before the command.", reason: "-C: git -C runs the command in another folder; RepoTailor runs it in the open repository. Leave out -C and open that repository." };
    if (sub === "-c") return { ...base, kind: "unsupported", summary: "git with the option -c before the command.", reason: "-c: git -c changes a setting for this one command; RepoTailor does not. Leave out -c, or run this in a terminal." };
    const form = FORMS[sub];
    if (!form) return { ...base, kind: "unsupported", summary: `git ${sub}.`, reason: `git ${sub} is not one of the commands RepoTailor runs here. ${TERMINAL}` };
    const flags: FlagNote[] = [];
    const given = new Map<string, string>();
    const pos: string[] = [];
    const rest = words.slice(2);
    for (let i = 0; i < rest.length; i++) {
      const w = rest[i]!;
      if (w.startsWith("-") && w.length > 1) {
        const [name, inline] = w.includes("=") ? [w.slice(0, w.indexOf("=")), w.slice(w.indexOf("=") + 1)] : [w, undefined];
        const why = form.refuse?.[name];
        if (why) return { ...base, kind: "unsupported", summary: `git ${sub}.`, reason: `${name}: ${why}` };
        const meaning = form.opts[name];
        if (!meaning) return { ...base, kind: "unsupported", summary: `git ${sub}.`, reason: `RepoTailor does not know the option ${name} of git ${sub}. ${TERMINAL}` };
        let value = inline ?? "";
        if (form.values?.includes(name) && inline === undefined) value = rest[++i] ?? "";
        given.set(name, value);
        if (!flags.some((f) => f.flag === name)) flags.push({ flag: name, meaning });
      } else pos.push(w);
    }
    const write = (action: GitAction, summary: string, difference?: string): ParsedCommand => ({
      argv: words,
      kind: "write",
      step: { step: "action", action },
      summary,
      ...(flags.length ? { flags } : {}),
      exact: !difference,
      ...(difference ? { difference } : {}),
    });
    const view = (step: CommandStep, summary: string): ParsedCommand => ({ argv: words, kind: "read", step, summary, ...(flags.length ? { flags } : {}), exact: true });
    const refuse = (reason: string): ParsedCommand => ({ ...base, kind: "unsupported", summary: `git ${sub}.`, ...(flags.length ? { flags } : {}), reason });
    const has = (...names: string[]) => names.some((n) => given.has(n));
    const val = (...names: string[]) => names.map((n) => given.get(n)).find((v) => v !== undefined);
    switch (sub) {
      case "switch":
      case "checkout": {
        const name = val("-c", "--create", "-b");
        if (name !== undefined) return write({ action: "create-branch", name, start: pos[0] ?? "HEAD", switch: true }, `Creates the branch ${name} ${pos[0] ? `from ${pos[0]}` : "here"} and switches to it.`);
        if (!pos[0]) return refuse("Name the branch to switch to.");
        return write({ action: "switch", target: pos[0] }, `Switches to ${pos[0]}; your files show its state.`);
      }
      case "branch":
        if (has("-d", "-D")) {
          const force = has("-D");
          if (!pos[0]) return refuse("Name the branch to delete.");
          return write({ action: "delete-branch", name: pos[0], force }, `Deletes the branch ${pos[0]}${force ? ", also when its commits are on no other branch (a backup keeps them)" : ""}.`);
        }
        if (!pos[0] || has("-a")) return view({ step: "view", view: { view: "graph" } }, "Lists the branches: the side bar shows them, with the graph.");
        return write({ action: "create-branch", name: pos[0], start: pos[1] ?? "HEAD", switch: false }, `Creates the branch ${pos[0]} (you stay where you are).`);
      case "merge":
        if (has("--abort")) return write({ action: "abort" }, "Stops the merge in progress and goes back to where it started.");
        if (!pos[0]) return refuse("Name the branch to merge.");
        return write({ action: "merge", from: pos[0] }, `Merges ${pos[0]} into the current branch (moves forward when it can).`, "When Git makes a merge commit, its message reads \"Merge branch '<name>'\"; RepoTailor's reads \"Merge <name> into <branch>\".");
      case "pull":
        return write({ action: "pull" }, "Fetches the upstream and merges it into the current branch (moves forward when it can).");
      case "push":
        if (has("-u") && pos.length === 2) return write({ action: "publish", remote: pos[0]!, branch: pos[1]! }, `Pushes ${pos[1]} to ${pos[0]} and links it there (upstream).`);
        return write({ action: "push" }, "Pushes the current branch to its upstream (only when the server has nothing you lack).");
      case "fetch":
        return write(pos[0] ? { action: "fetch", remote: pos[0] } : { action: "fetch" }, "Downloads the new commits, branches and tags; your branches stay as they are.");
      case "stash":
        if (pos[0] === "pop" || pos[0] === "apply") return write({ action: "unstash", index: 0, keep: pos[0] === "apply" }, "Brings back the parked change stash@{0}.");
        if (pos[0] === "drop") return write({ action: "drop-stash", index: 0 }, "Deletes the parked change stash@{0} (a backup keeps it).");
        return write({ action: "stash", ...(val("-m") ? { message: val("-m")! } : {}) }, "Parks your uncommitted changes (git stash), so the files match the last commit.", has("-u") ? undefined : "RepoTailor also parks new files that are not tracked yet (as git stash -u does); Git leaves them in place.");
      case "revert":
        if (!pos[0]) return refuse("Name the commit.");
        return write({ action: "revert", commit: pos[0] }, `Makes a new commit that undoes ${pos[0]}.`);
      case "cherry-pick":
        if (!pos[0]) return refuse("Name the commit.");
        return write({ action: "cherry-pick", commit: pos[0] }, `Copies the changes of ${pos[0]} onto the current branch as a new commit.`);
      case "reset": {
        const target = pos[0] ?? "HEAD";
        const hard = has("--hard");
        return write({ action: "reset", target, mode: hard ? "discard" : "keep-changes" }, hard ? `Moves the current branch to ${target} and makes the files match it; uncommitted changes are thrown away (a backup keeps them).` : `Moves the current branch to ${target}; the files keep their content and show as changes.`);
      }
      case "tag":
        if (has("-d")) return pos[0] ? write({ action: "delete-tag", name: pos[0] }, `Deletes the tag ${pos[0]} here (not on the server).`) : refuse("Name the tag to delete.");
        if (!pos[0]) return view({ step: "view", view: { view: "graph" } }, "Lists the tags: the side bar shows them, with the graph.");
        return write({ action: "create-tag", name: pos[0], target: pos[1] ?? "HEAD", ...(val("-m") ? { message: val("-m")! } : {}) }, `Creates the tag ${pos[0]}.`);
      case "commit": {
        const message = val("-m");
        if (has("--amend")) {
          if (message === undefined && !has("--no-edit")) return refuse("Git would open an editor for the message: add --no-edit to keep it, or -m \"<message>\".");
          return write({ action: "amend", ...(message !== undefined ? { message } : {}), staged: true }, "Replaces the last commit (a backup keeps the old commit).");
        }
        if (message === undefined) return refuse("Git would open an editor for the message: add -m \"<message>\", or use the commit form.");
        return write({ action: "commit", message, staged: true }, "Commits the staged changes.");
      }
      case "log":
        return view({ step: "view", view: pos[0] ? { view: "graph", rev: pos[0] } : { view: "graph" } }, "Shows the history: the graph.");
      case "status":
        return view({ step: "view", view: { view: "changes" } }, "Shows what changed: the changes view.");
      case "diff":
        return view({ step: "view", view: { view: "changes" } }, "Shows the uncommitted changes: the changes view.");
      case "show":
        return view({ step: "view", view: { view: "commit", rev: pos[0] ?? "HEAD" } }, `Shows the commit ${pos[0] ?? "HEAD"} with its changes.`);
      default:
        return refuse(`git ${sub} is not supported. ${TERMINAL}`);
    }
  }

  async parse(text: string): Promise<CommandParse> {
    if (text.length > MAX_INPUT) throw new BackendError("invalid", `The text is too long (${text.length} bytes; at most ${MAX_INPUT}).`);
    return { input: text, commands: split(text).map((s) => this.#one(s.words, s.problem)) };
  }

  async plan(step: CommandStep): Promise<CommandPlan> {
    if (step.step !== "action") return {};
    if (rewrites(step)) {
      const dry = await this.dry().run(step.action);
      const plan: GitPlan | undefined = dry.plan ? { ...dry.plan, command: commandFor(step.action) } : undefined;
      return { ...(plan ? { plan } : {}), dry_run: plan ? { ...dry, plan } : dry };
    }
    const plan = await this.git().plan(step.action);
    return { plan: { ...plan, command: commandFor(step.action) } };
  }

  async run(step: CommandStep): Promise<OperationResult> {
    if (step.step !== "action") throw new BackendError("invalid", step.step === "view" ? "This command opens a view; it changes nothing." : "Not run on the mock.");
    const undo = this.undo();
    await undo.state();
    const done = await this.git().apply(step.action);
    const state = await undo.state();
    if (!state.undo) throw new BackendError("git", "The step changed nothing.");
    return { message: done.message, operation: state.undo, reload: true, ...(done.outcome ? { outcome: done.outcome } : {}) };
  }

  async commandFor(action: GitAction): Promise<string[]> {
    return commandFor(action);
  }
}
