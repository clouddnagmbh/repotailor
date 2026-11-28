// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

import { test } from "node:test";
import assert from "node:assert/strict";

import { aiSettingsFile, parseArgs, resolveHosts, startAiStub, hostOf, isLoopback, parseLsof, parseNetTcp, remoteHost, violations } from "./check-network.mjs";

const LSOF = ["p100", "crpt-desktop", "f10", "PTCP", "n127.0.0.1:50000->127.0.0.1:1430", "f11", "PTCP", "n*:8080",
  "p200", "ccom.apple.WebKit.Networking", "f5", "PTCP", "n192.168.1.5:50001->140.82.121.4:443 (ESTABLISHED)",
  "f6", "PUDP", "n*:5353", "f7", "PTCP", "n[::1]:50002->[::1]:1430", ""].join("\n");

test("parseLsof reads peers, listeners and IPv6", () => {
  const c = parseLsof(LSOF);
  assert.equal(c.length, 5);
  assert.deepEqual(c[0], { pid: 100, command: "rpt-desktop", proto: "TCP", local: "127.0.0.1:50000", remote: "127.0.0.1:1430" });
  assert.equal(c[1].remote, null);
  assert.equal(c[2].remote, "140.82.121.4:443");
  assert.equal(c[3].proto, "UDP");
  assert.equal(c[4].remote, "[::1]:1430");
});

test("violations: only non-loopback peers count; allowed addresses pass", () => {
  const c = parseLsof(LSOF);
  assert.deepEqual(violations(c).map((v) => v.remote), ["140.82.121.4:443"]);
  assert.deepEqual(violations(c, new Set(["140.82.121.4"])), []);
});

test("hostOf and isLoopback", () => {
  assert.equal(hostOf("[2606:4700::1]:443"), "2606:4700::1");
  assert.equal(hostOf("1.2.3.4:80"), "1.2.3.4");
  assert.equal(hostOf("::1"), "::1");
  for (const a of ["127.0.0.1", "127.9.9.9", "::1", "::ffff:127.0.0.1", "localhost"]) assert.ok(isLoopback(a), a);
  for (const a of ["10.0.0.1", "192.168.0.1", "fe80::1", "140.82.121.4", "::ffff:10.0.0.1"]) assert.ok(!isLoopback(a), a);
});

test("remoteHost handles URL and scp forms and local paths", () => {
  assert.equal(remoteHost("https://github.com/a/b.git"), "github.com");
  assert.equal(remoteHost("https://user:tok@git.example.org:8443/a.git"), "git.example.org");
  assert.equal(remoteHost("ssh://git@host.example:22/a.git"), "host.example");
  assert.equal(remoteHost("git@github.com:a/b.git"), "github.com");
  assert.equal(remoteHost("/srv/git/a.git"), null);
  assert.equal(remoteHost("../other"), null);
  assert.equal(remoteHost("C:\\repos\\a"), null);
});

test("parseNetTcp keeps connections with a peer and names the process", () => {
  const json = JSON.stringify([
    { OwningProcess: 7, LocalAddress: "127.0.0.1", LocalPort: 1, RemoteAddress: "127.0.0.1", RemotePort: 2 },
    { OwningProcess: 7, LocalAddress: "0.0.0.0", LocalPort: 3, RemoteAddress: "0.0.0.0", RemotePort: 0 },
    { OwningProcess: 8, LocalAddress: "10.0.0.2", LocalPort: 4, RemoteAddress: "1.2.3.4", RemotePort: 443 },
  ]);
  const c = parseNetTcp(json, new Map([[8, "msedgewebview2.exe"]]));
  assert.equal(c.length, 2);
  assert.deepEqual(violations(c).map((v) => [v.command, v.remote]), [["msedgewebview2.exe", "1.2.3.4:443"]]);
  assert.deepEqual(parseNetTcp(""), []);
});

test("the AI scenario: settings with one loopback profile, a stub that answers and counts", async () => {
  const stub = await startAiStub();
  try {
    assert.ok(isLoopback(new URL(stub.url).hostname));
    const settings = JSON.parse(aiSettingsFile(stub.url));
    assert.equal(settings.profiles[0].provider, "openai-compatible");
    assert.equal(settings.profiles[0].base_url, stub.url);
    assert.equal(settings.preview, "on-request");
    const res = await fetch(`${stub.url}/chat/completions`, { method: "POST", body: "{}" });
    assert.equal((await res.json()).choices[0].message.role, "assistant");
    assert.deepEqual(stub.requests, ["/v1/chat/completions"]);
  } finally {
    await stub.close();
  }
});

test("--allow-host is repeatable, takes names and addresses, and needs a value", async () => {
  const o = parseArgs(["--allow-host", "api.example.org", "--seconds", "5", "--allow-host", "[::1]"]);
  assert.deepEqual(o.allowHosts, ["api.example.org", "::1"]);
  assert.equal(o.seconds, 5);
  assert.deepEqual(parseArgs([]).allowHosts, []);
  assert.throws(() => parseArgs(["--allow-host"]), /needs a host/);
  assert.throws(() => parseArgs(["--allow-host", "--seconds"]), /needs a host/);
  const r = await resolveHosts(["127.0.0.1", "LOCALHOST", "127.0.0.1"]);
  assert.deepEqual(r.hosts, ["127.0.0.1", "localhost"]);
  assert.ok(r.ips.has("127.0.0.1"));
  // An unresolvable name allows nothing.
  assert.equal((await resolveHosts(["no-such-host.invalid"])).ips.size, 0);
});
