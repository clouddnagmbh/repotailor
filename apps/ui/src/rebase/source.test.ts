// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// W5-3: what the rebase editor takes from a plan source.

import { describe, expect, it } from "vitest";

import { MockBackend } from "../commands/mock";
import type { RebaseTodo } from "../commands/types";
import { commitOf, rowsFrom } from "./model";
import { applyProposal } from "./source";

async function todo(): Promise<RebaseTodo> {
  const b = new MockBackend();
  return b.rebase.todo({ onto: "origin/main" });
}

const withItems = (t: RebaseTodo, items: RebaseTodo["items"]): RebaseTodo => ({ ...t, items });

describe("applyProposal", () => {
  it("takes the order and the actions of a proposal, keeping the commit data of the todo", async () => {
    const t = await todo();
    const [a, b] = t.items;
    const reversed = withItems(t, [
      { ...b!, subject: "forged", step: { ...b!.step, kind: "reword", message: "Better" } },
      { ...a!, step: { ...a!.step, kind: "fixup" } },
    ]);
    const out = applyProposal(rowsFrom(t), { todo: reversed, notes: ["why"] });
    if ("error" in out) throw new Error(out.error);
    expect(out.rows.map(commitOf)).toEqual([b!.step.commit, a!.step.commit]);
    expect(out.rows.map((r) => r.kind)).toEqual(["reword", "fixup"]);
    expect(out.rows[0]!.message).toBe("Better");
    expect(out.rows[0]!.item.subject).toBe(b!.subject);
    expect(out.notes).toEqual(["why"]);
  });

  it("refuses a commit that is not in the rebase", async () => {
    const t = await todo();
    const [a, b] = t.items;
    const alien = { ...a!, step: { ...a!.step, commit: "f".repeat(40) } };
    const out = applyProposal(rowsFrom(t), { todo: withItems(t, [alien, b!]), notes: [] });
    expect(out).toMatchObject({ error: expect.stringContaining("not in this rebase") });
  });

  it("refuses a commit listed twice", async () => {
    const t = await todo();
    const [a, b] = t.items;
    const out = applyProposal(rowsFrom(t), { todo: withItems(t, [a!, a!, b!]), notes: [] });
    expect(out).toMatchObject({ error: expect.stringContaining("twice") });
  });

  it("refuses a proposal that silently loses a commit", async () => {
    const t = await todo();
    const out = applyProposal(rowsFrom(t), { todo: withItems(t, [t.items[0]!]), notes: [] });
    expect(out).toMatchObject({ error: expect.stringContaining("leaves out") });
  });

  it("refuses an unknown action", async () => {
    const t = await todo();
    const [a, b] = t.items;
    const bad = { ...a!, step: { ...a!.step, kind: "exec" as never } };
    expect(applyProposal(rowsFrom(t), { todo: withItems(t, [bad, b!]), notes: [] })).toHaveProperty("error");
  });

  it("leaves the rows it was given alone, so Reset can bring them back", async () => {
    const t = await todo();
    const rows = rowsFrom(t);
    const before = rows.map(commitOf);
    applyProposal(rows, { todo: withItems(t, [...t.items].reverse()), notes: [] });
    expect(rows.map(commitOf)).toEqual(before);
  });
});
