// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// The mock's undo follows the rules of `rpt_app::undo` (crates/rpt-app/tests/undo_all.rs): the
// newest operation is offered, its undo is an operation whose undo is the redo, a new operation
// ends the redo, and a stale one is refused without any change.

import { describe, expect, it } from "vitest";

import { MockBackend } from "../mock";

async function setUp() {
  const b = new MockBackend();
  await b.git.setIdentity({ name: "Ada", email: "ada@example.org" });
  await b.undo.state();
  return b;
}

describe("mock undo", () => {
  it("takes an operation back and brings it again", async () => {
    const b = await setUp();
    const head = (await b.git.log(1))[0]!.oid;
    await b.git.commit("Mine", ["README.md"]);
    const done = (await b.undo.state()).undo!;
    expect(done.stale).toBeUndefined();
    const back = await b.undo.undo(done.id);
    expect(back.operation.undoes).toBe(done.id);
    expect((await b.git.log(1))[0]!.oid).toBe(head);
    const state = await b.undo.state();
    expect(state.redo?.id).toBe(back.operation.id);
    const again = await b.undo.redo(back.operation.id);
    expect(again.operation.undoes).toBe(back.operation.id);
    expect((await b.git.log(1))[0]!.summary).toContain("Mine");
    expect((await b.undo.state()).redo).toBeUndefined();
    expect(b.undo.operations.map((o) => o.action).slice(-2)).toEqual(["undo", "redo"]);
  });

  it("ends the redo with a new operation and walks back with repeated undos", async () => {
    const b = await setUp();
    await b.git.commit("One", ["README.md"]);
    const one = (await b.undo.state()).undo!;
    await b.undo.undo(one.id);
    await b.git.createBranch("topic", false);
    const state = await b.undo.state();
    expect(state.redo).toBeUndefined();
    await b.undo.undo(state.undo!.id);
    expect((await b.undo.state()).undo).toBeUndefined();
  });

  it("refuses a stale undo and changes nothing", async () => {
    const b = await setUp();
    await b.git.commit("Mine", ["README.md"]);
    const done = (await b.undo.state()).undo!;
    await b.undo.outside(() => void b.git.localCommit({ "x.txt": "x\n" }, "outside", "Ada"));
    expect((await b.undo.state()).undo?.stale).toMatch(/changed since/);
    const head = (await b.git.log(1))[0]!.oid;
    await expect(b.undo.undo(done.id)).rejects.toMatchObject({ kind: "git" });
    expect((await b.git.log(1))[0]!.oid).toBe(head);
  });
});
