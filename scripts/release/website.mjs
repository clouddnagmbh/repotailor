// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

// Builds the static website (wave 4, strand H-6): website/ (layout, pages, docs as Markdown,
// style sheet) plus the generated pages (download from the version, benchmark from
// perf/budgets.toml and the measurements). No script, no external font, no tracker, no request to a
// third party: `--check` fails on any `src`/`href`/`url()` that is not local, except links to
// github.com, and when the benchmark page lacks a metric of perf/budgets.toml.
//
// Usage: node scripts/release/website.mjs [--check] [--out <folder>] [--require-measured]
//   --check             build in memory and verify; writes nothing
//   --out <folder>      write the site (default target/website); publish its content to the branch gh-pages (RELEASING.md)
//   --require-measured  also fail when a metric has no value for macOS and for Windows (the release build)
// Measurements: perf/results.macos.json and perf/results.windows.json (each as scripts/perf/run.mjs
// writes it); without them, perf/results.json counts for the platform this runs on. The worse of
// the two values counts against the budget.

import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

import { parseBudgets } from "../check-perf-budgets.mjs";
import { REPOSITORY, artifacts, downloadUrl } from "./config.mjs";
import { ROOT, agreedVersion, parseArgs } from "./lib.mjs";
import { escapeHtml, renderMarkdown } from "./md.mjs";

const SITE = join(ROOT, "website");
const PLATFORMS = [["macos", "macOS"], ["windows", "Windows"]];
const GITHUB = `https://github.com/${REPOSITORY.split("/")[0]}/`;

/** Per platform the metrics measured there: { macos: {…}|null, windows: {…}|null }. */
export function loadResults(root = ROOT, hostPlatform = process.platform) {
  const host = hostPlatform === "darwin" ? "macos" : hostPlatform === "win32" ? "windows" : null;
  const out = {};
  for (const [id] of PLATFORMS) {
    const own = join(root, "perf", `results.${id}.json`);
    const generic = join(root, "perf", "results.json");
    if (existsSync(own)) out[id] = JSON.parse(readFileSync(own, "utf8"));
    else if (host === id && existsSync(generic)) out[id] = JSON.parse(readFileSync(generic, "utf8"));
    else out[id] = null;
  }
  return out;
}

/** One row per budget: values per platform, the worse one, and the status against the budget. */
export function benchmarkRows(budgets, results) {
  return Object.entries(budgets).map(([name, b]) => {
    const values = Object.fromEntries(PLATFORMS.map(([id]) => [id, typeof results[id]?.[name] === "number" ? results[id][name] : null]));
    const measured = Object.values(values).filter((v) => v !== null);
    const worst = measured.length > 0 ? Math.max(...measured) : null;
    const status = worst === null ? (typeof b.pending === "string" ? "pending" : "not measured") : worst <= b.max ? "within budget" : "over budget";
    return { name, description: b.description ?? "", unit: b.unit ?? "", max: b.max, release: b.gate === "release", values, worst, status };
  });
}

const fmt = (v) => (v === null ? "&ndash;" : String(Math.round(v * 100) / 100));

export function benchmarkContent(rows) {
  const body = rows
    .map((r) => {
      const cls = r.status === "within budget" ? "status-ok" : r.status === "over budget" ? "status-over" : "status-none";
      return `<tr id="${r.name}"><td><code>${r.name}</code>${r.release ? " <small>(release gate)</small>" : ""}<br><small>${escapeHtml(r.description)}</small></td>` +
        `<td class="num">&le; ${r.max} ${escapeHtml(r.unit)}</td>` +
        PLATFORMS.map(([id]) => `<td class="num">${fmt(r.values[id])}</td>`).join("") +
        `<td class="num">${fmt(r.worst)}</td><td class="${cls}">${r.status}</td></tr>`;
    })
    .join("\n");
  return `<h1>Benchmarks</h1>
<p class="lead">Every number RepoTailor promises, the budget it has to stay under, and what we measured on macOS and Windows. The worse of the two counts.</p>
<p>The budgets are release gates: a release is not built when one is exceeded or not measured. They live in <a href="${GITHUB}repotailor/blob/main/perf/budgets.toml"><code>perf/budgets.toml</code></a> and the measurement method is described in <a href="${GITHUB}repotailor/blob/main/perf/README.md"><code>perf/README.md</code></a>. You can run the same measurements yourself with <code>node scripts/perf/run.mjs</code>.</p>
<div class="table-wrap"><table>
<thead><tr><th>Metric</th><th class="num">Budget</th>${PLATFORMS.map(([, label]) => `<th class="num">${label}</th>`).join("")}<th class="num">Worse</th><th>Status</th></tr></thead>
<tbody>
${body}
</tbody></table></div>
<p><small>Release builds, warm, medians as defined per metric. Start and memory are measured on a quiet machine, with one repository open. &ndash; means no measurement for that platform yet.</small></p>`;
}

function fill(template, values) {
  return template.replace(/\{\{([A-Za-z0-9_]+)\}\}/g, (_, k) => {
    if (!(k in values)) throw new Error(`no value for {{${k}}}`);
    return values[k];
  });
}

const NAV = [["index.html", "Home"], ["download.html", "Download"], ["docs/index.html", "Docs"], ["benchmark.html", "Benchmarks"], ["privacy.html", "Privacy"]];

/** All files of the site: { "index.html": text, … } (text files only; binary assets are copied by `write`). */
export function buildSite({ version, budgets, results, root = ROOT }) {
  const site = join(root, "website");
  const layout = readFileSync(join(site, "layout.html"), "utf8");
  const files = {};
  const page = (path, { title, description, content, current, mainClass = "" }) => {
    const base = "../".repeat(path.split("/").length - 1);
    const nav = NAV.map(([href, label]) => `<a href="${base}${href}"${current === href ? ' aria-current="page"' : ""}>${label}</a>`).join("")
      + `<a href="https://github.com/${REPOSITORY}">GitHub</a>`;
    files[path] = fill(layout, { title: escapeHtml(title), description: escapeHtml(description), base, nav, mainClass, content });
  };

  const [dmg, x64, arm64, sums] = artifacts(version);
  const dl = { version, url_dmg: downloadUrl(version, dmg), url_x64: downloadUrl(version, x64), url_arm64: downloadUrl(version, arm64), url_sums: downloadUrl(version, sums) };
  const fragment = (name) => fill(readFileSync(join(site, "pages", name), "utf8"), dl);

  page("index.html", { title: "RepoTailor: a Git client in which nothing gets lost", description: "A fast, open Git client for macOS and Windows with undo for every action, a time machine, dry runs and a conflict radar. No account, no telemetry.", content: fragment("index.html"), current: "index.html" });
  page("download.html", { title: `Download RepoTailor ${version}`, description: "Download RepoTailor for macOS and Windows, or install it with Homebrew or winget.", content: fragment("download.html"), current: "download.html" });
  page("privacy.html", { title: "RepoTailor privacy", description: "RepoTailor has no account, no telemetry and no update check. The website has no trackers.", content: fragment("privacy.html"), current: "privacy.html" });
  page("benchmark.html", { title: "RepoTailor benchmarks", description: "The performance budgets of RepoTailor and what is measured on macOS and Windows.", content: benchmarkContent(benchmarkRows(budgets, results)), current: "benchmark.html" });

  const docNames = readdirSync(join(site, "docs")).filter((f) => f.endsWith(".md")).sort();
  const docs = docNames.map((f) => {
    const id = f.replace(/^\d+-/, "").replace(/\.md$/, "");
    return { id, file: f };
  });
  const rewrite = (url) => {
    const m = url.match(/^(?:\.\/)?(?:\d+-)?([a-z0-9-]+)\.md(#.*)?$/);
    return m ? `${m[1]}.html${m[2] ?? ""}` : url;
  };
  const rendered = docs.map((d) => ({ ...d, ...renderMarkdown(readFileSync(join(site, "docs", d.file), "utf8"), { rewrite }) }));
  const sidebar = (current) => `<aside><nav aria-label="Documentation">${rendered.map((d) => `<a href="${d.id}.html"${d.id === current ? ' aria-current="page"' : ""}>${escapeHtml(d.title)}</a>`).join("")}</nav></aside>`;
  for (const d of rendered) {
    page(`docs/${d.id}.html`, { title: `${d.title} - RepoTailor docs`, description: `${d.title}: RepoTailor user documentation.`, content: `<div class="docs-layout">${sidebar(d.id)}<article>${d.html}</article></div>`, current: "docs/index.html" });
  }
  const index = `<h1>Documentation</h1><p class="lead">Everything you need to use RepoTailor, in the order you will need it.</p><ul>${rendered.map((d) => `<li><a href="${d.id}.html">${escapeHtml(d.title)}</a></li>`).join("")}</ul>`;
  page("docs/index.html", { title: "RepoTailor documentation", description: "User documentation of RepoTailor.", content: `<div class="docs-layout">${sidebar("")}<article>${index}</article></div>`, current: "docs/index.html" });
  files["404.html"] = fill(layout, { title: "Not found - RepoTailor", description: "Page not found.", base: "/", nav: "", mainClass: "", content: "<h1>Not found</h1><p><a href=\"/index.html\">Back to the start page</a></p>" });
  return files;
}

/** Problems of the built site: external references (other than links to github.com), scripts, missing metrics. */
export function checkSite(files, budgets, { requireMeasured = false, results = {} } = {}) {
  const problems = [];
  for (const [path, html] of Object.entries(files)) {
    if (/<script\b/i.test(html)) problems.push(`${path}: contains <script>`);
    if (/<(iframe|object|embed|form|link\b[^>]*rel="(?:preconnect|dns-prefetch|prefetch))/i.test(html)) problems.push(`${path}: iframe, object, embed, form or preconnect`);
    if (/@import|<style[^>]*>[\s\S]*url\(/i.test(html)) problems.push(`${path}: @import or url() in a style block`);
    for (const m of html.matchAll(/\b(src|href|action|srcset|poster)="([^"]*)"/gi)) {
      const url = m[2];
      if (/^(https?:)?\/\//i.test(url)) {
        const ok = m[1].toLowerCase() === "href" && url.startsWith("https://github.com/");
        if (!ok) problems.push(`${path}: external ${m[1]}="${url}"`);
      } else if (/^[a-z][a-z0-9+.-]*:/i.test(url) && !/^#/.test(url)) {
        problems.push(`${path}: unusual scheme ${m[1]}="${url}"`);
      }
    }
  }
  const bench = files["benchmark.html"] ?? "";
  for (const name of Object.keys(budgets)) {
    if (!bench.includes(`id="${name}"`)) problems.push(`benchmark.html: metric ${name} is missing`);
  }
  if (requireMeasured) {
    for (const name of Object.keys(budgets)) {
      for (const [id] of PLATFORMS) {
        if (typeof results[id]?.[name] !== "number") problems.push(`benchmark: ${name} has no value for ${id}`);
      }
    }
  }
  return problems;
}

/** Writes `files` and the static assets (style sheet, icon) to `out`. */
export function writeSite(files, out, root = ROOT) {
  rmSync(out, { recursive: true, force: true });
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(out, path)), { recursive: true });
    writeFileSync(join(out, path), text);
  }
  mkdirSync(join(out, "assets"), { recursive: true });
  const assets = join(root, "website", "assets");
  for (const f of readdirSync(assets)) copyFileSync(join(assets, f), join(out, "assets", f));
  // The domain for GitHub Pages; the custom domain is set up by the owner (RELEASING.md).
  writeFileSync(join(out, "CNAME"), "repotailor.com\n");
  writeFileSync(join(out, ".nojekyll"), "");
}

function main() {
  const args = parseArgs(process.argv.slice(2), { check: "flag", out: "value", "require-measured": "flag" });
  const version = agreedVersion();
  const budgets = parseBudgets(readFileSync(join(ROOT, "perf/budgets.toml"), "utf8"));
  const results = loadResults();
  const files = buildSite({ version, budgets, results });
  const problems = checkSite(files, budgets, { requireMeasured: Boolean(args["require-measured"]), results });
  if (problems.length > 0) {
    console.error(`website: ${problems.length} problem(s)`);
    for (const p of problems) console.error(`  ${p}`);
    process.exit(1);
  }
  if (args.check) {
    console.log(`website ok: ${Object.keys(files).length} pages, ${Object.keys(budgets).length} metrics, no third-party request`);
    return;
  }
  const out = resolve(ROOT, args.out ?? "target/website");
  writeSite(files, out);
  console.log(`website written: ${out} (${Object.keys(files).length} pages)`);
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    main();
  } catch (e) {
    console.error(`website: ${e.message}`);
    process.exit(1);
  }
}
