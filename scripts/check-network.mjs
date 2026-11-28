// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Product principle 2 and "Datenschutz" (CLAUDE.md): the app talks to nobody but the user's Git
// host and AI provider. This is the network capture of gate point G-13: start the release build
// with an empty profile (empty config folder: no tabs, no profiles, so no background fetch),
// let it run, sample every network connection of the app and its webview processes, and fail
// if one reaches a remote endpoint that is not loopback.
//
// Usage: node scripts/check-network.mjs [--binary PATH] [--seconds N] [--with-repo PATH] [--allow-host HOST]... [--allow-unpainted]
//   default binary: target/release/rpt-desktop(.exe), default duration: 20 s after the first frame
//   --with-repo PATH   second scenario: the app reopens that repository; connections to the IPs
//                      of its remotes' hosts (git config remote.*.url, resolved with
//                      dns.lookup) are allowed, everything else still fails. RPT_PERF_DIR stays
//                      unset here (measurement mode switches the background fetch off), so there
//                      is no first-frame mark: sampling starts at launch and runs `seconds`
//                      after the fetch's first pass (8 s) too.
//   --allow-host HOST  additionally allow connections to HOST (repeatable); resolved to its IPs
//                      at the start of the capture, like the remotes of --with-repo. Works with
//                      and without --with-repo.
//   --with-ai [URL]    third scenario (E-6): the app reopens a repository (--with-repo, default this
//                      one) with an AI provider set up on a loopback OpenAI-compatible endpoint, and
//                      is made to explain HEAD once (RPT_AI_CANARY=1, 3 s after the start). Without URL
//                      the script starts its own stub; with URL (http://127.0.0.1:<port>/v1) that
//                      endpoint is used and must be loopback. Fails unless the provider got at
//                      least one request (own stub only) and nothing else is contacted.
//   --allow-unpainted  carry on when the first frame never comes (screen locked or display off:
//                      WebKit does not run animation frames then). The webview processes still
//                      start and the check still samples, but "the UI loaded" is not proven.
//
// What is captured (sampled every 250 ms, so a connection shorter than that can be missed):
//   macOS    `lsof -nP -i -a -p <pids>` for the app, its children and the WebKit XPC services
//            (com.apple.WebKit.Networking / WebContent / GPU) that did not exist before the
//            launch. Limitation: those services are children of launchd, not of the app, so they
//            are attributed by "started after launch"; a WebKit process another program starts
//            during the run (Safari, another WKWebView app) is counted too (a false alarm, not a
//            miss; rerun on a quiet machine). Connectionless UDP sends are not visible to lsof.
//   Windows  Get-NetTCPConnection for the app and its descendants (msedgewebview2.exe). UDP
//            endpoints have no remote address in Windows, so UDP is not covered there.
//   Linux    not supported (no artefact, CLAUDE.md).

import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { lookup } from "node:dns/promises";
import { createServer } from "node:http";
import { isIP } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { tabsFile, parseMarks } from "./perf/desktop.mjs";
import { baseline, descendants, newWebKitPids, parsePs } from "./perf/memory.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// ---- parsing and allowlist (pure, tested in check-network.test.mjs) ----

/** `lsof -F pcPtn` output → [{ pid, command, proto, local, remote }] (remote is null without a peer). */
export function parseLsof(text) {
  const out = [];
  let pid = 0;
  let command = "";
  let proto = "";
  for (const line of text.split("\n")) {
    const tag = line[0];
    const value = line.slice(1).trim();
    if (tag === "p") {
      pid = Number(value);
      command = "";
    } else if (tag === "c") command = value;
    else if (tag === "f") proto = "";
    else if (tag === "P") proto = value;
    else if (tag === "n") {
      const [local, remote] = value.split("->");
      out.push({ pid, command, proto, local, remote: remote ? remote.replace(/\s*\(.*\)$/, "") : null });
    }
  }
  return out;
}

/** PowerShell `Get-NetTCPConnection | ConvertTo-Json` → [{ pid, command, proto, local, remote }]. */
export function parseNetTcp(json, names = new Map()) {
  const data = JSON.parse(json.trim() || "[]");
  const rows = Array.isArray(data) ? data : [data];
  return rows
    .filter((r) => r.RemoteAddress && !/^(0\.0\.0\.0|::)$/.test(r.RemoteAddress) && Number(r.RemotePort) > 0)
    .map((r) => ({
      pid: Number(r.OwningProcess),
      command: names.get(Number(r.OwningProcess)) ?? "",
      proto: "TCP",
      local: `${r.LocalAddress}:${r.LocalPort}`,
      remote: `${r.RemoteAddress}:${r.RemotePort}`,
    }));
}

/** "host:port", "[v6]:port" or a bare address → the address. */
export function hostOf(endpoint) {
  const e = endpoint.trim();
  const v6 = e.match(/^\[(.+)\](?::\d+)?$/);
  if (v6) return v6[1];
  if (isIP(e) === 6) return e;
  const i = e.lastIndexOf(":");
  return i < 0 ? e : e.slice(0, i);
}

export function isLoopback(address) {
  const a = address.toLowerCase().replace(/%.*$/, "");
  return /^127\./.test(a) || a === "::1" || a === "localhost" || /^::ffff:127\./.test(a) || a === "*" || a === "0.0.0.0" || a === "::";
}

/** The host of a Git remote URL: https://h/…, ssh://u@h:22/…, git://h/…, u@h:path; local paths → null. */
export function remoteHost(url) {
  const u = url.trim();
  const scheme = u.match(/^[a-z][a-z0-9+.-]*:\/\/(?:[^@/]*@)?(\[[^\]]+\]|[^:/]+)/i);
  if (scheme) return scheme[1].replace(/^\[|\]$/g, "");
  const scp = u.match(/^(?:[^@/:]+@)?([^:/\\]+):(?!\/\/)/);
  if (scp && !/^[A-Za-z]$/.test(scp[1])) return scp[1];
  return null;
}

/** Connections that are neither loopback nor to an allowed address. */
export function violations(connections, allowed = new Set()) {
  return connections.filter((c) => {
    if (!c.remote) return false;
    const host = hostOf(c.remote).toLowerCase();
    return !isLoopback(host) && !allowed.has(host);
  });
}

// ---- sampling ----

function sh(cmd, args) {
  try {
    return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 });
  } catch (e) {
    // lsof exits 1 when it finds nothing.
    if (cmd === "lsof" && typeof e.stdout === "string") return e.stdout;
    throw e;
  }
}

function sampleMac(pid, before) {
  const procs = parsePs(sh("ps", ["-axo", "pid=,ppid=,rss=,comm="]));
  const pids = [...new Set([...descendants(procs, pid), ...newWebKitPids(procs, before)])];
  const names = new Map(procs.map((p) => [p.pid, p.name.split("/").pop()]));
  const connections = parseLsof(sh("lsof", ["-nP", "-i", "-a", "-p", pids.join(","), "-F", "pcPn"]));
  for (const c of connections) c.command = names.get(c.pid) ?? c.command;
  return { connections, pids };
}

function sampleWindows(pid) {
  const script = [
    "$p = Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,Name",
    "$c = Get-NetTCPConnection -ErrorAction SilentlyContinue | Select-Object OwningProcess,LocalAddress,LocalPort,RemoteAddress,RemotePort,State",
    "@{ procs = @($p); conns = @($c) } | ConvertTo-Json -Depth 3 -Compress",
  ].join("; ");
  const data = JSON.parse(sh("powershell", ["-NoProfile", "-NonInteractive", "-Command", script]));
  const procs = data.procs.map((p) => ({ pid: p.ProcessId, ppid: p.ParentProcessId, name: p.Name }));
  const tree = descendants(procs, pid);
  const names = new Map(procs.map((p) => [p.pid, p.name]));
  const mine = data.conns.filter((c) => tree.has(Number(c.OwningProcess)));
  return { connections: parseNetTcp(JSON.stringify(mine), names), pids: [...tree] };
}

function stop(child) {
  if (child.exitCode !== null) return Promise.resolve();
  const exited = new Promise((r) => child.once("exit", r));
  if (process.platform === "win32") {
    execFileSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
  } else {
    child.kill("SIGTERM");
  }
  return Promise.race([exited, sleep(5000).then(() => child.kill("SIGKILL"))]);
}

/** Starts the app, samples for `seconds` after the first frame. → { samples, connections } */
/** The `ai.json` of the AI scenario: one openai-compatible profile at `baseUrl`, no preview needed. */
export function aiSettingsFile(baseUrl) {
  return JSON.stringify({
    profiles: [{ id: "canary", label: "Canary", provider: "openai-compatible", model: "canary", base_url: baseUrl }],
    roles: {},
    preview: "on-request",
  });
}

/** A loopback OpenAI-compatible endpoint that answers every request and counts them. */
export async function startAiStub() {
  const requests = [];
  const server = createServer((req, res) => {
    req.resume();
    req.on("end", () => {
      requests.push(req.url);
      const body = JSON.stringify({
        choices: [{ message: { role: "assistant", content: "The first commit adds the README." }, finish_reason: "stop" }],
        usage: { prompt_tokens: 20, completion_tokens: 8 },
      });
      res.writeHead(200, { "content-type": "application/json", "content-length": Buffer.byteLength(body) });
      res.end(body);
    });
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  return { url: `http://127.0.0.1:${server.address().port}/v1`, requests, close: () => new Promise((r) => server.close(r)) };
}

export async function capture({ binary, repo, ai = null, seconds = 20, intervalMs = 250, allowUnpainted = false, log = console.log }) {
  if (!existsSync(binary)) throw new Error(`desktop binary not found: ${binary} (build it: npm run build -w apps/desktop)`);
  const sampleOnce = process.platform === "darwin" ? sampleMac : process.platform === "win32" ? (pid) => sampleWindows(pid) : null;
  if (!sampleOnce) throw new Error(`network capture is not implemented for ${process.platform}`);
  const dir = mkdtempSync(join(tmpdir(), "rpt-net-"));
  if (repo) writeFileSync(join(dir, "repositories.json"), tabsFile(repo));
  if (ai) writeFileSync(join(dir, "ai.json"), aiSettingsFile(ai));
  const marksFile = join(dir, "marks.log");
  const before = baseline();
  const child = spawn(binary, [], {
    env: {
      ...process.env,
      RPT_CONFIG_DIR: dir,
      // Measurement mode (first-frame mark) also switches the background fetch off, so only the
      // empty-profile scenario uses it.
      ...(ai ? { RPT_AI_CANARY: "1" } : {}),
      ...(repo ? {} : { RPT_PERF_DIR: dir, RPT_PERF_T0: String(Date.now()) }),
    },
    stdio: ["ignore", "ignore", "pipe"],
  });
  let stderr = "";
  child.stderr.on("data", (d) => (stderr = (stderr + d).slice(-4000)));
  const seen = new Map(); // "pid proto local->remote" → connection
  let samples = 0;
  let maxPids = 0;
  let firstFrame = false;
  let unpainted = false;
  const started = Date.now();
  // Empty profile: until the first frame (at most 30 s), then `seconds` more. With a repository
  // there is no mark: the fetch's first pass is at 8 s, so sample `seconds` + 10 s.
  let endAt = started + (repo ? (seconds + 10) * 1000 : 30_000);
  try {
    while (Date.now() < endAt) {
      if (child.exitCode !== null) throw new Error(`the app exited early (code ${child.exitCode})`);
      const r = sampleOnce(child.pid, before);
      samples++;
      maxPids = Math.max(maxPids, r.pids.length);
      for (const c of r.connections) seen.set(`${c.pid} ${c.proto} ${c.local}->${c.remote}`, c);
      if (!repo && !firstFrame && !unpainted && Date.now() >= endAt - 1000 && !allowUnpainted) break;
      if (!repo && !firstFrame && !unpainted && Date.now() >= endAt - intervalMs * 2 && allowUnpainted) {
        unpainted = true;
        endAt = Date.now() + seconds * 1000;
        log(`  WARNING: no first frame after 30 s (screen locked or display off?); sampling ${seconds} s anyway, the UI was not proven loaded`);
      }
      if (!repo && !firstFrame && !unpainted && existsSync(marksFile) && "first-frame" in parseMarks(readFileSync(marksFile, "utf8"))) {
        firstFrame = true;
        endAt = Date.now() + seconds * 1000;
        log(`  first frame after ${Date.now() - started} ms; sampling ${seconds} s`);
      }
      await sleep(intervalMs);
    }
    if (!repo && !firstFrame && !unpainted) {
      throw new Error("the app never reached its first frame (is the screen locked?), so nothing was proven; --allow-unpainted samples anyway");
    }
    return { samples, maxPids, unpainted, connections: [...seen.values()] };
  } catch (e) {
    throw new Error(`${e.message}${stderr ? `\napp stderr:\n${stderr}` : ""}`);
  } finally {
    await stop(child);
    rmSync(dir, { recursive: true, force: true });
  }
}

/** The IPs of the hosts of the remotes of `repo`, plus the hosts. */
export async function allowedFor(repo) {
  const out = sh("git", ["-C", repo, "config", "--get-regexp", "^remote\\..*\\.(url|pushurl)$"]);
  const hosts = new Set();
  for (const line of out.split("\n")) {
    const url = line.split(/\s+/)[1];
    const h = url && remoteHost(url);
    if (h) hosts.add(h.toLowerCase());
  }
  return resolveHosts(hosts);
}

/** The IPs of `hosts` (names are resolved with dns.lookup, IP literals stay), plus the hosts. */
export async function resolveHosts(hosts) {
  const names = [...new Set([...hosts].map((h) => h.toLowerCase()))];
  const ips = new Set();
  for (const h of names) {
    if (isIP(h)) ips.add(h);
    else {
      for (const a of await lookup(h, { all: true }).catch(() => [])) ips.add(a.address.toLowerCase());
    }
  }
  return { hosts: names, ips };
}

export function parseArgs(argv) {
  const opts = {
    binary: resolve(ROOT, "target", "release", process.platform === "win32" ? "rpt-desktop.exe" : "rpt-desktop"),
    seconds: 20,
    repo: null,
    allowUnpainted: false,
    ai: false,
    aiUrl: null,
    allowHosts: [],
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === "--binary") opts.binary = resolve(argv[++i]);
    else if (a === "--seconds") opts.seconds = Number(argv[++i]);
    else if (a === "--allow-unpainted") opts.allowUnpainted = true;
    else if (a === "--with-ai") {
      opts.ai = true;
      if (argv[i + 1] && !argv[i + 1].startsWith("--")) opts.aiUrl = argv[++i];
    } else if (a === "--with-repo") opts.repo = resolve(argv[++i]);
    else if (a === "--allow-host") {
      const h = argv[++i];
      if (!h || h.startsWith("--")) throw new Error("--allow-host needs a host name or address");
      opts.allowHosts.push(h.replace(/^\[|\]$/g, ""));
    } else throw new Error(`unknown argument: ${a}`);
  }
  return opts;
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  let allowed = new Set();
  let stub = null;
  if (opts.ai) {
    opts.repo ??= ROOT;
    if (opts.aiUrl) {
      const host = new URL(opts.aiUrl).hostname.replace(/^\[|\]$/g, "");
      if (!isLoopback(host)) throw new Error(`--with-ai needs a loopback provider stub, not ${host}`);
    } else {
      stub = await startAiStub();
      opts.aiUrl = stub.url;
    }
    opts.aiBase = opts.aiUrl;
    console.log(`scenario: AI provider stub at ${opts.aiUrl}; the app explains HEAD of ${opts.repo}`);
  }
  if (opts.repo) {
    const a = await allowedFor(opts.repo);
    allowed = a.ips;
    console.log(`scenario: repository ${opts.repo}; allowed remote hosts: ${a.hosts.join(", ") || "none"} (${[...a.ips].join(", ") || "no addresses"})`);
  } else if (opts.allowHosts.length === 0) {
    console.log("scenario: empty profile; no remote endpoint is allowed");
  }
  if (opts.allowHosts.length > 0) {
    const a = await resolveHosts(opts.allowHosts);
    allowed = new Set([...allowed, ...a.ips]);
    console.log(`allowed by --allow-host: ${a.hosts.join(", ")} (${[...a.ips].join(", ") || "no addresses"})`);
  }
  const r = await capture({ ...opts, ai: opts.ai ? opts.aiUrl : null }).finally(() => stub?.close());
  console.log(`${r.samples} samples, up to ${r.maxPids} processes, ${r.connections.length} distinct connections with a peer`);
  for (const c of r.connections) console.log(`  ${c.command || c.pid} (${c.pid}) ${c.proto} ${c.local} -> ${c.remote}`);
  const bad = violations(r.connections, allowed);
  if (bad.length > 0) {
    console.error(`\nFAIL: ${bad.length} connection(s) to a non-loopback remote endpoint:`);
    for (const c of bad) console.error(`  ${c.command || c.pid} (${c.pid}) ${c.proto} ${c.local} -> ${c.remote}`);
    process.exit(1);
  }
  if (stub) {
    if (stub.requests.length === 0) {
      console.error("\nFAIL: the AI provider stub got no request (the canary call did not reach the chosen provider)");
      process.exit(1);
    }
    console.log(`the chosen provider got ${stub.requests.length} request(s); nothing else was contacted`);
  }
  if (r.unpainted) console.log("note: the UI never painted (see the warning above); the result covers the started processes only");
  console.log("network check passed: no connection beyond loopback" + (opts.repo ? " and the repository's remote hosts" : "") + (opts.allowHosts.length > 0 ? " and the hosts allowed by --allow-host" : ""));
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main().catch((e) => {
    console.error(e.message);
    process.exit(1);
  });
}
