// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { ago, feedbackText } from "./feedback";

describe("feedbackText", () => {
  it("keeps the summary the core wrote", () => {
    expect(feedbackText({ action: "commit", summary: "Committed “Fix login” on main." })).toBe("Committed “Fix login” on main.");
  });

  it("names the action when the summary is generic", () => {
    expect(feedbackText({ action: "stage", summary: "Changed the repository." })).toBe("Staged changes");
    expect(feedbackText({ action: "push", summary: "" })).toBe("Pushed");
  });

  it("never says less than it knows", () => {
    expect(feedbackText({ action: "something-new", summary: "Changed the repository." })).toBe("Changed the repository");
  });
});

describe("ago", () => {
  it("counts in the largest sensible unit", () => {
    expect(ago(1000, 1010)).toBe("just now");
    expect(ago(1000, 1000 + 120)).toBe("2 min ago");
    expect(ago(1000, 1000 + 3 * 3600)).toBe("3 h ago");
    expect(ago(1000, 1000 + 5 * 86_400)).toBe("5 d ago");
    expect(ago(1000, 500)).toBe("just now");
  });
});
