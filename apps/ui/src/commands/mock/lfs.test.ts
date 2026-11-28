// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { describe, expect, it } from "vitest";

import { progressText } from "../../lfs/lfs-state.svelte";
import { MockLfs } from "./lfs";

describe("MockLfs", () => {
  it("tracks and untracks like rpt_app::lfs", async () => {
    const lfs = new MockLfs({ missing: false });
    await lfs.track("my file.bin");
    expect((await lfs.status()).patterns).toEqual(["*.psd", "*.mov", "my[[:space:]]file.bin"]);
    await expect(lfs.track("*.psd")).rejects.toMatchObject({ kind: "invalid" });
    const r = await lfs.untrack("my file.bin");
    expect(r.operation.action).toBe("lfs-untrack");
    await expect(lfs.untrack("*.zip")).rejects.toMatchObject({ kind: "invalid" });
  });

  it("downloads the missing files with progress", async () => {
    const lfs = new MockLfs({ missing: true, fileMs: 40 });
    expect((await lfs.status()).files.filter((f) => !f.checked_out)).toHaveLength(2);
    const running = lfs.pull(["/media/demo.mov"]);
    await new Promise((r) => setTimeout(r, 15));
    const p = await lfs.progress();
    expect(p).toMatchObject({ direction: "download", files: 1, bytes: 12_904_112 });
    expect(progressText(p!)).toMatch(/^Downloading 1 LFS file \(.* of 12 MB\)$/);
    const r = await running;
    expect(r.message).toBe("Downloaded 1 LFS file.");
    expect(await lfs.progress()).toBeNull();
    const files = (await lfs.status()).files;
    expect(files.find((f) => f.path === "/media/demo.mov")?.checked_out).toBe(true);
    expect(files.find((f) => f.path === "/media/intro.mov")?.checked_out).toBe(false);
    await lfs.pull([]);
    await expect(lfs.pull([])).rejects.toMatchObject({ kind: "invalid" });
  });
});
