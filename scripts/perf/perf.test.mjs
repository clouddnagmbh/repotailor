// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RequestTailor Authors
// Copyright 2026 The RepoTailor Authors

import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";

import { isSettled, median, parseMarks, tabsFile } from "./desktop.mjs";
import { descendants, newWebKitPids, parseFootprint, parseProcStatPpid, parsePs, procField, summarize } from "./memory.mjs";
import { COMMITS, FILES, MODIFIED, NEW, DELETED, fastImport, fileOf, folderOf } from "./git.mjs";
import { combineGraphLarge } from "./graph-view.mjs";
import { defaultBinary, parseArgs } from "./run.mjs";

test("marks: first value per name, junk ignored", () => {
  assert.deepEqual(parseMarks("first-frame 431.0\nfirst-frame 999\nnoise\n"), { "first-frame": 431 });
});

test("median and idle detection", () => {
  assert.equal(median([3, 1, 2]), 2);
  assert.equal(median([4, 1, 2, 3]), 2.5);
  assert.ok(Number.isNaN(median([])));
  assert.equal(isSettled([100, 120]), false);
  assert.equal(isSettled([150, 120, 100.5, 101, 100]), true);
  assert.equal(isSettled([100, 110, 120]), false);
});

test("the stored tabs for the measured start reopen the canonical repository folder", () => {
  const dir = mkdtempSync(join(tmpdir(), "rpt-perf-test-"));
  try {
    const set = JSON.parse(tabsFile(dir));
    const id = realpathSync.native(dir);
    assert.equal(set.version, 1);
    assert.equal(set.active, id);
    assert.deepEqual(set.tabs, [{ id, name: basename(id), location: id, linked: false }]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("run options", () => {
  assert.match(defaultBinary("darwin"), /target[\\/]release[\\/]rpt-desktop$/);
  assert.match(defaultBinary("win32"), /rpt-desktop\.exe$/);
  assert.deepEqual(parseArgs(["--only", "desktop", "--runs", "5"]).only, ["desktop"]);
  assert.deepEqual(parseArgs([]).only, ["desktop", "status", "graph", "graph-view", "switch", "keystrokes", "snapshot", "forecast", "rebase", "large-diff", "stats", "viz-map", "sync-popover", "palette"]);
  assert.deepEqual(parseArgs(["--only", "rebase,large-diff"]).only, ["rebase", "large-diff"]);
  assert.deepEqual(parseArgs(["--only", "snapshot,forecast"]).only, ["snapshot", "forecast"]);
  assert.deepEqual(parseArgs(["--only", "keystrokes"]).only, ["keystrokes"]);
  assert.deepEqual(parseArgs(["--only", "graph,graph-view"]).only, ["graph", "graph-view"]);
  assert.deepEqual(parseArgs(["--only", "switch"]).only, ["switch"]);
  assert.deepEqual(parseArgs(["--only", "status,graph"]).only, ["status", "graph"]);
  assert.throws(() => parseArgs(["--only", "frames"]), /unknown part/);
  assert.throws(() => parseArgs(["--runs", "1"]), /at least 2/);
});

const PS = `
  1     0  1000 /sbin/launchd
 500     1 104200 /tmp/target/release/rpt-desktop
 501     1 32600 /System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU
 502     1 16000 /System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.Networking.xpc/Contents/MacOS/com.apple.WebKit.Networking
 503     1 60600 /System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.WebContent.xpc/Contents/MacOS/com.apple.WebKit.WebContent
 400     1 88000 /System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.WebContent.xpc/Contents/MacOS/com.apple.WebKit.WebContent
 600   500  2000 /tmp/child helper
`;

test("macOS: ps parsing and WebKit attribution by baseline", () => {
  const procs = parsePs(PS);
  assert.equal(procs.length, 7);
  assert.deepEqual(procs[1], { pid: 500, ppid: 1, rssBytes: 104200 * 1024, name: "/tmp/target/release/rpt-desktop" });
  // 400 ran before the app started (another app's web content): not counted.
  assert.deepEqual(newWebKitPids(procs, new Set([400])).sort(), [501, 502, 503]);
  assert.deepEqual([...descendants(procs, 500)].sort(), [500, 600]);
});

test("macOS: footprint output", () => {
  const text = `
======================================================================
com.apple.WebKit.Networking [19816]: 64-bit    Footprint: 9635200 B (16384 bytes per page)
======================================================================
rpt-desktop [19517]: 64-bit    Footprint: 31337 B (16384 bytes per page)
Summary Footprint: 119201472 B
`;
  assert.deepEqual([...parseFootprint(text)], [
    [19816, 9635200],
    [19517, 31337],
  ]);
});

test("Linux /proc parsing (kept from RequestTailor; Linux is no target, the parser stays tested)", () => {
  assert.equal(parseProcStatPpid("1234 (Web Content (x)) S 42 1234 1234 0 -1"), 42);
  const status = "Name:\tWebKitWebProcess\nVmRSS:\t   81234 kB\nPss:  5 kB\n";
  assert.equal(procField(status, "VmRSS"), 81234 * 1024);
  assert.equal(procField(status, "Missing"), null);
});

test("summaries add up in MB", () => {
  const MB = 1024 * 1024;
  const s = summarize([
    { pid: 1, name: "/x/rpt-desktop", own: 30 * MB, rss: 100 * MB },
    { pid: 2, name: "C:\\w\\msedgewebview2.exe", own: 70.04 * MB, rss: 90 * MB },
  ]);
  assert.equal(s.ownMB, 100);
  assert.equal(s.rssMB, 190);
  assert.deepEqual(s.processes.map((p) => p.name), ["rpt-desktop", "msedgewebview2.exe"]);
});

test("git fixtures: 25 files per folder, 100 changes, deterministic history stream", () => {
  assert.equal(FILES, 50_000);
  assert.equal(MODIFIED + NEW + DELETED, 100);
  assert.equal(COMMITS, 100_000);
  assert.equal(folderOf(0), folderOf(24));
  assert.notEqual(folderOf(24), folderOf(25));
  assert.equal(new Set(Array.from({ length: 50_000 }, (_, i) => folderOf(i))).size, 2000);
  assert.match(fileOf(7), /file-7\.yml$/);
  const stream = [...fastImport(300)].join("");
  assert.equal([...fastImport(300)].join(""), stream);
  assert.equal(stream.match(/^commit /gm).length >= 300, true);
  assert.ok(stream.endsWith("done\n"));
});

test("git_graph_large is the native first page plus the view part", () => {
  assert.equal(combineGraphLarge(120.04, 310.26), 430.3);
  assert.throws(() => combineGraphLarge(undefined, 300), /git_graph_native is missing/);
  assert.throws(() => combineGraphLarge(100, NaN), /no first_rows_ms/);
});
