// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { squashRequest } from "./squash";

describe("squashRequest", () => {
  it("picks the first selected commit, squashes the others, keeps the rest in order", () => {
    const r = squashRequest("p", ["a", "b", "c", "d"], new Set(["b", "c"]), "msg");
    expect(r.onto).toBe("p");
    expect(r.steps).toEqual([
      { kind: "pick", commit: "a" },
      { kind: "pick", commit: "b" },
      { kind: "squash", commit: "c", message: "msg" },
      { kind: "pick", commit: "d" },
    ]);
  });
});
