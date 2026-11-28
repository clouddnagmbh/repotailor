// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock rebase really rewrites the mock's history and the mock undo takes it back.

import { describe, expect, it } from "vitest";

import { MockBackend } from "../commands/mock";
import type { RebaseRequest } from "../commands/types";

const ONTO: RebaseRequest = { onto: "origin/main" };

async function setUp() {
  const b = new MockBackend();
  await b.git.setIdentity({ name: "Ada", email: "ada@example.org" });
  await b.undo.state();
  return b;
}

const subjects = async (b: MockBackend, n = 6) => (await b.git.log(n)).map((c) => c.summary);
const tree = async (b: MockBackend) => JSON.stringify(await b.git.refs().then((r) => r.map((x) => [x.full, x.target])));
const [MAIN_A, MAIN_B] = ["Extend the library", "Say what the old notes are"];

describe("mock rebase todo", () => {
  it("lists the commits since the merge base, oldest first, with what the editor shows", async () => {
    const b = await setUp();
    const todo = await b.rebase.todo(ONTO);
    expect(todo.branch).toBe("main");
    expect(todo.items.map((i) => i.subject)).toEqual([MAIN_A, MAIN_B]);
    expect(todo.items.map((i) => i.step.kind)).toEqual(["pick", "pick"]);
    expect(todo.items.every((i) => !i.published && i.author !== "" && i.time > 0)).toBe(true);
    expect(todo.protected).toBeUndefined();
  });

  it("marks commits on a remote, and a protected branch cannot replace them", async () => {
    const b = await setUp();
    const todo = await b.rebase.todo({ onto: "HEAD~4" });
    expect(todo.items.some((i) => i.published)).toBe(true);
    expect(todo.protected).toMatch(/protected/);
    await expect(b.rebase.start({ onto: "HEAD~4", allow_published: true })).rejects.toMatchObject({ kind: "git" });
  });

  it("asks to confirm replacing published commits on a branch that is not protected", async () => {
    const b = await setUp();
    const request: RebaseRequest = { branch: "feature/auth", onto: "HEAD~5", upstream: "HEAD~5" };
    const todo = await b.rebase.todo(request);
    expect(todo.items.map((i) => i.published)).toEqual([true, true, true]);
    await expect(b.rebase.start(request)).rejects.toMatchObject({ message: expect.stringMatching(/on a remote/) });
  });

  it("autosquash orders a fixup! commit behind its target", async () => {
    const b = await setUp();
    await b.git.localCommit({ "README.md": "x\n" }, `fixup! ${MAIN_A}`, "Ada Lovelace");
    const plain = await b.rebase.todo(ONTO);
    expect(plain.items.map((i) => i.subject)).toEqual([MAIN_A, MAIN_B, `fixup! ${MAIN_A}`]);
    expect(plain.items[2]?.fixup_of).toBe(plain.items[0]?.step.commit);
    const auto = await b.rebase.todo({ ...ONTO, autosquash: true });
    expect(auto.items.map((i) => [i.subject, i.step.kind])).toEqual([
      [MAIN_A, "pick"],
      [`fixup! ${MAIN_A}`, "fixup"],
      [MAIN_B, "pick"],
    ]);
  });
});

describe("mock rebase", () => {
  it("reorders: new ids, same files, the graph shows it, undo restores it", async () => {
    const b = await setUp();
    const before = await tree(b);
    const log = await b.git.log(3);
    const todo = await b.rebase.todo(ONTO);
    const [a, c] = todo.items.map((i) => i.step);
    const out = await b.rebase.start({ ...ONTO, steps: [c!, a!] });
    expect(out.stopped).toBeUndefined();
    expect(out.result.message).toMatch(/Rebased main onto origin\/main: 2 commits/);
    expect(await subjects(b, 2)).toEqual([MAIN_A, MAIN_B]);
    const after = await b.git.log(3);
    expect(after[0]!.oid).not.toBe(log[0]!.oid);
    expect(after[2]!.oid).toBe(log[2]!.oid);
    // The old commits are gone from the graph, not shown twice.
    const graph = await b.git.graph({ skip: 0, limit: 50 });
    expect(graph.commits.filter((x) => x.summary === MAIN_A)).toHaveLength(1);

    const undo = (await b.undo.state()).undo!;
    expect(undo.stale).toBeUndefined();
    await b.undo.undo(undo.id);
    expect(await tree(b)).toBe(before);
    expect((await b.git.log(1))[0]!.oid).toBe(log[0]!.oid);
    expect(await subjects(b, 2)).toEqual([MAIN_B, MAIN_A]);
    const redo = (await b.undo.state()).redo!;
    await b.undo.redo(redo.id);
    expect(await subjects(b, 2)).toEqual([MAIN_A, MAIN_B]);
  });

  it("squashes with both messages, or with the given one, and fixup keeps the first", async () => {
    const b = await setUp();
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    await b.rebase.start({ ...ONTO, steps: [a!, { ...c!, kind: "squash" }] });
    const squashed = await b.git.log(2);
    expect(squashed[0]!.summary).toBe(MAIN_A);
    expect(squashed[1]!.summary).not.toBe(MAIN_A);
    expect(await b.git.show("HEAD", "docs/old.txt")).toBe("Old notes, kept for reference.\n");
    await b.undo.undo((await b.undo.state()).undo!.id);

    await b.rebase.start({ ...ONTO, steps: [a!, { ...c!, kind: "squash", message: "Both in one" }] });
    expect((await b.git.log(1))[0]!.summary).toBe("Both in one");
    await b.undo.undo((await b.undo.state()).undo!.id);

    await b.rebase.start({ ...ONTO, steps: [a!, { ...c!, kind: "fixup" }] });
    expect((await b.git.log(1))[0]!.summary).toBe(MAIN_A);
    expect(await subjects(b, 2)).toEqual([MAIN_A, "Merge feature/auth into main"]);
  });

  it("rewords, and drops", async () => {
    const b = await setUp();
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "reword", message: "Extend it" }, c!] });
    expect(await subjects(b, 2)).toEqual([MAIN_B, "Extend it"]);
    await b.undo.undo((await b.undo.state()).undo!.id);

    await b.rebase.start({ ...ONTO, steps: [a!, { ...c!, kind: "drop" }] });
    expect((await b.git.log(1))[0]!.summary).toBe(MAIN_A);
    expect(await b.git.show("HEAD", "docs/old.txt")).toBe("Old notes.\n");
  });

  it("will not start with a squash first, a rebase already waiting, or nothing to do", async () => {
    const b = await setUp();
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    await expect(b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "squash" }, c!] })).rejects.toMatchObject({ kind: "git" });
    await expect(b.rebase.todo({ onto: "HEAD" })).rejects.toMatchObject({ kind: "invalid" });
    await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "edit" }, c!] });
    await expect(b.rebase.start(ONTO)).rejects.toMatchObject({ message: expect.stringMatching(/already in progress/) });
    await b.rebase.abort();
    await expect(b.rebase.continue()).rejects.toMatchObject({ kind: "invalid" });
  });

  it("stops at edit, goes on with continue, and abort changes nothing", async () => {
    const b = await setUp();
    const before = await tree(b);
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    const out = await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "edit" }, c!] });
    expect(out.stopped).toMatchObject({ stop: "edit", stopped_at: a!.commit, branch: "main" });
    expect(out.stopped?.done).toEqual([]);
    expect(out.stopped?.todo.map((s) => s.commit)).toEqual([c!.commit]);
    expect(await b.rebase.progress()).toMatchObject({ stop: "edit" });
    // Nothing is written while it waits.
    expect(await tree(b)).toBe(before);
    await b.rebase.abort();
    expect(await b.rebase.progress()).toBeNull();
    expect(await tree(b)).toBe(before);

    await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "edit" }, c!] });
    const done = await b.rebase.continue();
    expect(done.stopped).toBeUndefined();
    expect(await b.rebase.progress()).toBeNull();
    expect(await tree(b)).not.toBe(before);
    // The whole rebase is one operation.
    const undo = (await b.undo.state()).undo!;
    await b.undo.undo(undo.id);
    expect(await tree(b)).toBe(before);
  });

  it("asks for the message of a reword without one", async () => {
    const b = await setUp();
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    const out = await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "reword" }, c!] });
    expect(out.stopped).toMatchObject({ stop: "message", message: MAIN_A });
    await b.rebase.continue("A better message");
    expect(await subjects(b, 2)).toEqual([MAIN_B, "A better message"]);
  });

  it("skips the commit that stopped", async () => {
    const b = await setUp();
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    await b.rebase.start({ ...ONTO, steps: [{ ...a!, kind: "edit" }, c!] });
    await b.rebase.skip();
    expect((await b.git.log(1))[0]!.summary).toBe(MAIN_B);
    expect(await subjects(b, 2)).toEqual([MAIN_B, "Merge feature/auth into main"]);
  });

  it("stops with a conflict when two commits that change the same file change places", async () => {
    const b = await setUp();
    await b.git.localCommit({ "docs/old.txt": "Old notes, once more.\n" }, "Touch the notes again", "Ada Lovelace");
    await b.undo.state();
    const todo = await b.rebase.todo(ONTO);
    expect(todo.items.map((i) => i.subject)).toEqual([MAIN_A, MAIN_B, "Touch the notes again"]);
    const [a, c, d] = todo.items.map((i) => i.step);
    const before = await tree(b);
    const out = await b.rebase.start({ ...ONTO, steps: [a!, d!, c!] });
    expect(out.stopped).toMatchObject({ stop: "conflict", conflicts: ["/docs/old.txt"], stopped_at: d!.commit });
    expect(out.stopped?.done.map((s) => s.commit)).toEqual([a!.commit]);
    expect(out.stopped?.todo.map((s) => s.commit)).toEqual([c!.commit]);
    expect(await tree(b)).toBe(before);
    await b.rebase.skip();
    expect(await b.rebase.progress()).toBeNull();
    expect(await subjects(b, 2)).toEqual([MAIN_B, MAIN_A]);
    await b.undo.undo((await b.undo.state()).undo!.id);
    const again = await b.rebase.start({ ...ONTO, steps: [a!, d!, c!] });
    expect(again.stopped?.stop).toBe("conflict");
    // The next commit changes the same file again and stops too.
    const next = await b.rebase.continue();
    expect(next.stopped).toMatchObject({ stop: "conflict", stopped_at: c!.commit });
    expect(next.stopped?.done).toHaveLength(2);
    const done = await b.rebase.continue();
    expect(done.stopped).toBeUndefined();
    expect(await subjects(b, 3)).toEqual([MAIN_B, "Touch the notes again", MAIN_A]);
  });

  it("pulls with a rebase: fast-forward, up to date, and a conflict with the local commit", async () => {
    const b = await setUp();
    expect((await b.rebase.pull()).result.message).toBe("Already up to date.");

    const readme = await b.git.show("HEAD", "README.md");
    await b.git.localCommit({ "README.md": `${readme}Ours.\n` }, "Our line", "Ada Lovelace");
    b.git.remoteCommit({ "README.md": `${readme}Theirs.\n` }, "Their line");
    const out = await b.rebase.pull();
    expect(out.stopped).toMatchObject({ stop: "conflict", conflicts: ["/README.md"] });
    await b.rebase.abort();
    expect(await subjects(b, 1)).toEqual(["Our line"]);
  });

  it("previews without changing anything: graph, ref moves, files, conflicts", async () => {
    const b = await setUp();
    const before = await tree(b);
    const [a, c] = (await b.rebase.todo(ONTO)).items.map((i) => i.step);
    const dry = await b.rebase.preview({ ...ONTO, steps: [c!, { ...a!, kind: "drop" }] });
    expect(dry.id).not.toBe("");
    expect(dry.exact).toBe(true);
    expect(dry.refs.map((r) => r.name)).toContain("refs/heads/main");
    expect(dry.graph.commits[0]?.summary).toBe(MAIN_B);
    expect(dry.files.length).toBeGreaterThan(0);
    expect(await tree(b)).toBe(before);
    expect(await subjects(b, 2)).toEqual([MAIN_B, MAIN_A]);
    expect((await b.undo.state()).undo).toBeUndefined();
    expect(await b.rebase.progress()).toBeNull();
  });
});
