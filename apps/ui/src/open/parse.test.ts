// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { parseLink } from "./parse";

describe("the mock's link parser matches the core's tables", () => {
  it("accepts", () => {
    expect(parseLink("repotailor://open?path=%2FUsers%2Fada%2Fmy%20app")).toEqual({ kind: "open", path: "/Users/ada/my app" });
    expect(parseLink("RepoTailor://OPEN/?path=C%3A%5Cx")).toEqual({ kind: "open", path: "C:\\x" });
    expect(parseLink("repotailor://clone?url=git%40github.com%3Aacme%2Fapp.git")).toEqual({ kind: "clone", url: "git@github.com:acme/app.git" });
    expect(parseLink("repotailor://clone?url=ssh://git@h.example:2222/a/b")).toEqual({ kind: "clone", url: "ssh://git@h.example:2222/a/b" });
  });

  it("refuses", () => {
    for (const link of [
      "",
      "https://github.com/a/b",
      "repotailor://delete?path=/a",
      "repotailor://open",
      "repotailor://open?path=relative",
      "repotailor://open?path=/a&path=/b",
      "repotailor://open?path=/a%00",
      "repotailor://open?path=%zz",
      "repotailor://open?path=%FF",
      "repotailor://clone?url=file:///etc/passwd",
      "repotailor://clone?url=http://h.example/x",
      "repotailor://clone?url=ext::sh%20-c%20id",
      "repotailor://clone?url=https://u:p@h.example/x",
      "repotailor://clone?url=ssh://u:p@h.example/x",
      "repotailor://clone?url=https://h.example",
      "repotailor://clone?url=-oProxyCommand%3Did",
      "repotailor://clone?url=user@h.example:a/b",
    ]) {
      expect(() => parseLink(link), link).toThrow();
    }
  });
});
