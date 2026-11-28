// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

import { describe, expect, it } from "vitest";

import { parseLink } from "./parse";

describe("the mock's link parser matches the core's tables", () => {
  it("accepts", () => {
    expect(parseLink("gittailor://open?path=%2FUsers%2Fada%2Fmy%20app")).toEqual({ kind: "open", path: "/Users/ada/my app" });
    expect(parseLink("GitTailor://OPEN/?path=C%3A%5Cx")).toEqual({ kind: "open", path: "C:\\x" });
    expect(parseLink("gittailor://clone?url=git%40github.com%3Aacme%2Fapp.git")).toEqual({ kind: "clone", url: "git@github.com:acme/app.git" });
    expect(parseLink("gittailor://clone?url=ssh://git@h.example:2222/a/b")).toEqual({ kind: "clone", url: "ssh://git@h.example:2222/a/b" });
  });

  it("refuses", () => {
    for (const link of [
      "",
      "https://github.com/a/b",
      "gittailor://delete?path=/a",
      "gittailor://open",
      "gittailor://open?path=relative",
      "gittailor://open?path=/a&path=/b",
      "gittailor://open?path=/a%00",
      "gittailor://open?path=%zz",
      "gittailor://open?path=%FF",
      "gittailor://clone?url=file:///etc/passwd",
      "gittailor://clone?url=http://h.example/x",
      "gittailor://clone?url=ext::sh%20-c%20id",
      "gittailor://clone?url=https://u:p@h.example/x",
      "gittailor://clone?url=ssh://u:p@h.example/x",
      "gittailor://clone?url=https://h.example",
      "gittailor://clone?url=-oProxyCommand%3Did",
      "gittailor://clone?url=user@h.example:a/b",
    ]) {
      expect(() => parseLink(link), link).toThrow();
    }
  });
});
