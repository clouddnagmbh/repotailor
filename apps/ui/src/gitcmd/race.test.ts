// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Overlapping looks at the mock's undo state (the undo controller and a run of a pasted command
// ask at the same time) see one change as one operation.

import { expect, it } from "vitest";

import { MockBackend } from "../commands/mock";

it("two overlapping looks log one operation", async () => {
  const b = new MockBackend();
  await b.undo.state();
  await b.git.apply({ action: "create-branch", name: "x", start: "HEAD", switch: true });
  await Promise.all([b.undo.state(), b.undo.state()]);
  expect(b.undo.operations.map((o) => o.summary)).toEqual(["Created x and switched to it."]);
});
