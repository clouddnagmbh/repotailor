# Welle 0 – Fundament

**Ziel:** `tailor-kit` existiert, RequestTailor läuft darauf, RepoTailor startet und zeigt ein Repository an.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Jeder Abnahmepunkt nennt den Test oder die Vorführung, die ihn entscheidet. Status: ☐ offen · ◐ teilweise · ☑ grün.

## Stränge

| Strang | Repo | Inhalt | Abhängig von |
| --- | --- | --- | --- |
| K1 Git-Nähte | requesttailor | `tk-git-types`, `tk-git` mit N1, N2, N3, N7, N8 | Sperre in RequestTailor |
| K2 Dienste | requesttailor | `tk-net`, `tk-secrets`, `tk-scan`, `tk-ai`, `tk-review` mit N4, N5 | Sperre in RequestTailor |
| K3 UI-Pakete | requesttailor | `packages/{ui,shell,git-ui,ai-ui}` mit N6, N9, Mock-Git als Test-Backend | Sperre in RequestTailor |
| K4 Umzug | tailor-kit | Repo mit Historie (`git filter-repo`), eigene CI, Tag `v0.1.0`, RequestTailor bindet ein | K1 bis K3 |
| G1 Gerüst | repotailor | Workspace, `CLAUDE.md`, Lizenzdateien, CI für macOS und Windows, Lizenz-Gates, Budget-Harness, Marke | – |
| G2 Hülle | repotailor | `rpt-app` (Repo-Set, `Backend`-Typen, Vertragstest), `rpt-desktop` (`builder()`, Befehle), `apps/ui` (Shell, Zustand, Mock), `apps/dev` (Playwright) | G1; Anschluss an den echten Kern nach K4 |

K1 bis K3 laufen parallel, K4 danach. Stand 27.11.: K1 bis K3 sind in RequestTailor `main` gemergt (N1 bis N9, `tk-git` mit dünner RequestTailor-Seite `rt-git`, `tk-net`, `tk-secrets`, `tk-scan`, `tk-review`, `tk-ai`, `packages/{ui,shell,git-ui,ai-ui}`, Mock-Git, Domänenwort-Prüfung). K4: `tailor-kit` ist öffentlich (https://github.com/clouddnagmbh/tailor-kit), mit Historie per `git filter-repo` (jede Kit-Datei samt früheren Namen), eigener CI und Tag `v0.1.0` (`357ce23`). RequestTailor bindet das Kit auf Branch `k4/kit-submodule` als `kit/` ein (lokal geprüft, noch nicht gepusht); RepoTailor bindet es auf `v0.1.0` ein. G1 läuft sofort; G2 beginnt gegen das Mock-Backend.

**Herauslösen ohne Sperre.** Da RequestTailor weiterläuft, wird jede Naht (N1 bis N9) ein eigener kleiner Merge in RequestTailor: Trait oder Typ einführen, Aufrufer umstellen, CI grün, sofort nach `main`. Die neuen Crates entstehen dort unter ihren endgültigen Namen (`crates/tk-*`), zuerst als dünne Hüllen, die Code aus `rt-git`/`rt-app` Stück für Stück aufnehmen. Laufende Stränge in RequestTailor rebasen auf jeden dieser Merges; Konflikte bleiben klein, weil jeder nur eine Naht anfasst. K4 (Umzug mit `git filter-repo`, Submodul einbinden) geschieht in einer kurzen, angekündigten Sitzung, wenn alle Nähte in `main` sind, und ist der einzige Moment, in dem RequestTailor-Stränge kurz warten.

## Entscheidungen vor K1

| Punkt | Stand |
| --- | --- |
| Sperre in RequestTailor | **Keine Sperre** (entschieden 26.11.2026): RequestTailor wird parallel weiterentwickelt. Jede Naht ist ein kleiner, eigener Merge nach `main` (siehe unten); K4 ist ein kurzer Umstieg, keine Phase. |
| Git-Module von RequestTailor Pro | **Neu bauen** (entschieden 26.11.2026): bleibt proprietär in RequestTailor Pro und wird nicht gelesen, nicht kopiert, nicht umlizenziert. RepoTailor baut Signierer, Submodule, LFS, Worktrees, weitere Hosts und die Oberflächen für Rebase, Staging und Merge selbst. |
| Ort der neu gebauten Funktionen | Arbeitsstand: im Repo `repotailor` (`rpt-*`, `apps/ui`), nicht im Kit, damit RequestTailor Free nicht nebenbei bekommt, was RequestTailor Pro verkauft. Wandert erst nach ausdrücklicher Entscheidung ins Kit. |
| Staging und Signieren in RequestTailor Free | Bleibt wie heute (Folge der Entscheidung zu `git-pro`). |
| Tauri-2-Lizenzausnahmen (fünf MPL-2.0-Crates) | **Übernommen** (entschieden 26.11.2026), wie in RequestTailor am 21.11.2026 freigegeben. |
| Lizenzkopf | Arbeitsstand: neue Dateien „The RepoTailor Authors“, übernommene behalten ihre Zeile |
| Einbindung des Kits | Arbeitsstand: Submodul `kit/` auf Tag |

## Abnahme

### RequestTailor (K1 bis K4)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| R1 | CI grün auf demselben Stand wie vor der Herauslösung | `ci-ok` in RequestTailor | ☑ (Lauf 45943653255 auf `26340bb`: alle Jobs grün, `ci-ok`; der erste Lauf nach K4 (`fe6a033`) war rot: Docker-Kontext ohne `kit/`, SDK-Import unter NodeNext, einmal `plugins.e2e.ts`, behoben mit Kit `v0.1.2`) |
| R2 | Vertragstest unverändert | `crates/rt-app/tests/contract.rs`, `contract.generated.ts` ohne Diff | ☑ (`contract.generated.ts` ohne Diff nach K4) |
| R3 | Budgets unverändert gehalten | `node scripts/check-perf-budgets.mjs --require-all` in RequestTailor | ☑ (Jobs `perf (linux)`, `perf (macos)`, `perf (windows)` und `perf budgets` grün in Lauf 45943653255) |
| R4 | Kein geändertes Verhalten | bestehende Playwright- und Rust-Tests ohne Anpassung der Erwartungen | ☑ (K4 ohne angepasste Erwartung; die eine spätere Anpassung `/demo` in `git-files/files.spec.ts` gehört zur gewollten Mock-Korrektur in Kit `v0.1.1`, nicht zur Herauslösung) |
| R5 | RequestTailor bindet `tailor-kit` als Submodul `kit/` auf `v0.1.0` ein | `git submodule status`, CI grün | ☑ (`kit/` auf `v0.1.0` mit `fe6a033`, heute `v0.1.2`; CI grün) |

### tailor-kit (K4)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| T1 | Baut und testet allein (macOS, Windows, Linux als Prüfmaschine, wasm32 für KI-Schicht und UI-Pakete) | CI des Kits | ☑ (Lauf 45911090765 auf `357ce23`: Linux, macOS, Windows, wasm32, Frontend grün; lokal 27 Suites, 190 Tests) |
| T2 | Kein Wort „Collection“ außerhalb von Herkunftskommentaren | Prüfskript `scripts/check-domain-words.mjs` im Kit | ☑ (CI-Schritt im Kit, ohne Ausnahme) |
| T3 | Historie und DCO-Zeilen der verschobenen Dateien erhalten | `git log --follow` auf drei Stichproben, `check-dco.mjs` | ☑ (`GraphView.svelte` 12, `tk-git/src/merge.rs` 9, `tk-ai/src/providers/mod.rs` 2 Commits wie in RequestTailor; 125 Commits signiert) |
| T4 | Lizenz-, Kopf-, DCO-Prüfung und Kanarien grün | CI des Kits | ☑ (Jobs `licenses`, `lint`, `dco sign-off`, `secret scan`; `ci-ok` ist Pflicht-Status auf `main`) |

### RepoTailor (G1, G2)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| G-1 | Repo mit `CLAUDE.md`, `LICENSE`, `NOTICE`, `TRADEMARKS.md`, `CONTRIBUTING.md`, `brand/` | Sichtprüfung | ☑ (Logo seit 26.11. in `brand/`) |
| G-2 | Lizenz-Gates beißen: `cargo-deny` und npm-Check lehnen GPL ab | `ci/canary/run.sh` | ☑ lokal |
| G-3 | Jede Quelldatei trägt den SPDX-Kopf | `node scripts/check-license-headers.mjs` | ☑ lokal |
| G-4 | Jeder Commit hat ein DCO-Sign-off | `node scripts/check-dco.mjs` | ☑ lokal |
| G-5 | Budget-Harness: alle Budgets aus Abschnitt 7 der Anleitung stehen in `perf/budgets.toml`, die Prüfung bricht bei Überschreitung | `npm run test:scripts` (`check-perf-budgets.test.mjs`) | ☑ lokal |
| G-6 | Secret-Scan über die ganze Historie | `gitleaks git --config .gitleaks.toml .` | ☑ lokal |
| G-7 | CI läuft auf macOS und Windows, `ci-ok` als einziger Pflicht-Status | `.github/workflows/ci.yml` auf GitHub | ☑ (entschieden 27.11.: keine gehostete CI; lokales Gate `scripts/check-all.sh`, Workflow auf GitHub abgeschaltet; Remote `clouddnagmbh/repotailor`, privat) |
| G-8 | `rpt-app`: Repo-Set (öffnen, merken, Reihenfolge), `Backend`-Typen, Vertragstest Rust ↔ TypeScript | `cargo test -p rpt-app`, Vertragstest | ◐ (Repo-Set und Vertrag; Anschluss an `tk-git` nach K4) |
| G-9 | `rpt-desktop`: `builder()` registriert jeden Befehl dreifach (Handler, Rechte, `links`-Export für die Pro-Distribution); Test prüft die Vollständigkeit | `npm test -w apps/desktop` (`backend.test.ts`: Capability, `build.rs`, `generate_handler!` und `COMMANDS` gleich; Gegenprobe mit fehlendem Befehl schlägt an), `cargo test -p rpt-desktop` | ☑ lokal |
| G-10 | Oberfläche gegen das Mock-Backend: Repo öffnen, Graph, Änderungen, Dateibaum, Blame (lesend) | Playwright in `apps/dev` | ◐ (alle fünf Punkte laufen lokal grün: `apps/dev/e2e/{tabs,git-views}.spec.ts` auf dem Mock-Git des Kits, Szenario `showcase`; Git-Ansichten aus `@tailor-kit/git-ui`, Blame über die Datei-Ansicht. Offen: CI mit dem Submodul `kit/` (Kit-Repo noch nicht veröffentlicht, lokale Probekopie) und die Vorführung von Hand) |
| G-11 | Mit echtem Kern (nach K4): RepoTailor öffnet auf macOS und Windows ein vorhandenes Repository und zeigt Graph, Änderungen, Dateibaum und Blame | Vorführung auf beiden Systemen, Playwright gegen die Tauri-Hülle | ◐ (Stand 27.11.: der echte, rein lesende Kern hängt hinter den Ansichten. 21 Lesebefehle `git_*` auf `tk-git` mit dem RepoTailor-Profil, Schreiben lehnt der `TauriBackend` ab; Vertrag Rust ↔ Kit-TypeScript im Vertragstest. Grün auf macOS: `cargo test -p rpt-app --test git_read` (13, auf echtem Fixture-Repository, inkl. „kein Byte ändert sich“), `cargo test -p rpt-desktop --test git` (3, alle Befehle durch Tauris IPC und Capability), `npm test -w apps/desktop`, G-10-Playwright auf dem Mock unverändert. Offen: (1) Playwright gegen die Tauri-Hülle ist als `apps/dev/e2e-tauri/git-views.tauri.spec.ts` geschrieben und als Schritt im CI-Job `desktop (windows)` eingetragen (WebView2-Debugging-Port), aber noch nie gelaufen; auf macOS gibt es keinen Playwright-Zugang zu WKWebView. (2) Die Vorführung von Hand auf macOS und Windows: App starten, dieses Repository öffnen, Graph, Änderungen mit Diff, Dateibaum, Blame. Die App startete lokal (`npm run dev -w apps/desktop`) ohne Fehlerausgabe; die Oberfläche selbst wurde nicht gesehen. (3) Leistungsbudgets `git_status_large`/`git_graph_large` stehen weiter auf `pending = "wave 0, strand K4"`, kein Strang hat sie übernommen.) |
| G-12 | `cold_start` unter 500 ms und `idle_memory` unter 150 MB gemessen und gehalten | `node scripts/perf/run.mjs`, `check-perf-budgets.mjs --require-all --release` | ◐ (Messung steht. 26.11. auf belasteter Maschine, Load 50: `idle_memory` 77,7 MB ☑, `cold_start` 709 ms, auf ruhiger Maschine zu wiederholen) |
| G-13 | Kein Netzverkehr zu CloudDNA | Test: Start mit leerem Profil, Netz-Mitschnitt; Prüfskript sucht `clouddna` in Bundle und Binärdatei | ◐ (Binär-/Bundle-Suche `scripts/check-no-vendor-hosts.mjs` ☑. Netz-Mitschnitt `node scripts/check-network.mjs` (Release-Build vorher): Start mit leerem `RPT_CONFIG_DIR`, Abtastung alle 250 ms von App, Kindprozessen und WebKit-XPC-Diensten (macOS: `lsof`, Dienste per „nach dem Start entstanden“ zugeordnet; Windows: `Get-NetTCPConnection`, nur TCP), scheitert bei jedem Ziel außerhalb Loopback; `--with-repo <pfad>` erlaubt zusätzlich die Remote-Hosts des Repositorys. Parser und Allowlist in `check-network.test.mjs`. Stand 27.11. auf macOS: beide Läufe ohne eine einzige Verbindung mit Gegenstelle, aber bei gesperrtem Bildschirm (WebKit liefert dann keinen Animationsframe, `first-frame` kommt nie, auch `scripts/perf/run.mjs` scheitert so); die Läufe nutzten `--allow-unpainted`, „Oberfläche geladen“ ist also nicht bewiesen. Offen: Lauf bei entsperrtem Bildschirm auf macOS und Windows) |

## Vorführung

1. RequestTailor: CI-Lauf nach dem Einbinden des Kits zeigen, Vertragstest ohne Diff.
2. `tailor-kit`: CI-Lauf allein, `grep -ri collection` ohne Treffer außer Herkunftskommentaren.
3. RepoTailor auf macOS und Windows: App starten, dieses Repository öffnen, Graph scrollen, eine geänderte Datei im Diff, Dateibaum, Blame einer Datei. Budget-Bericht zeigen.
