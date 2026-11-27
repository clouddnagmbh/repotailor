# CLAUDE.md

GitTailor ist ein eigenständiger Git-Client für macOS und Windows mit Rust-Kern, Tauri 2 und Svelte 5, dazu CLI (`gittailor`) und MCP-Server auf demselben Kern. Dieses Repo ist der **öffentliche Kern unter Apache 2.0**. Es baut allein die vollständige Free-Edition. Gemeinsamer Code mit RequestTailor lebt im Repo `tailor-kit` (Submodul `kit/`).

Konzept und Implementierungsanleitung liegen nur lokal in `docs/KONZEPT.md` und `docs/IMPLEMENTIERUNG.md` (per `.gitignore` ausgeschlossen, weil Preise und Pro-Pläne darin stehen; Ziel ist `gittailor-pro`). Öffentlich sind die Gate-Dokumente in `docs/wellen/`.

## Lizenzgrenze (nicht verhandelbar)

- Alles hier ist Apache 2.0 und kennt **keine Bezahlfunktion**: keine Lizenzprüfung, keine Platzhalter für Pro-Features, kein Login-Dialog. Pro-Code entsteht nur im privaten Repo `gittailor-pro`.
- Der Kern kennt höchstens die Schnittstelle „Feature freigeschaltet: ja/nein“, die ohne Pro-Modul immer die Free-Antwort gibt (ab Welle 5).
- Code fließt nur von privat nach öffentlich, nie per Copy-and-paste zurück. Was einmal öffentlich ist, bleibt es.
- **`requesttailor-pro` ist tabu.** Signierer, Submodule, LFS, Worktrees, weitere Hosts und die Oberflächen für Rebase, Staging und Merge gibt es dort proprietär (`modules/git-pro`); GitTailor baut sie neu (entschieden 26.11.2026). Kein Agent liest diesen Code als Vorlage. Die neu gebauten Funktionen liegen in diesem Repo, nicht in `tailor-kit`, bis der Projektverantwortliche anders entscheidet.
- Keine Abhängigkeit mit GPL, AGPL, LGPL, SSPL oder anderer Copyleft-Lizenz. `cargo-deny` und der npm-Lizenzcheck erzwingen das; die Allowlist steht einmal in `deny.toml` und gilt für Rust und npm. Eine Lizenz dort aufzunehmen ist eine bewusste Entscheidung mit Begründung im Commit. npm-Ausnahmen in `scripts/npm-license-exceptions.json` (derzeit `lightningcss`, MPL-2.0, Build-Werkzeug von Vite 8, aus RequestTailor übernommen). Neue Ausnahmen entscheidet der Projektverantwortliche, kein Agent. Crate-Ausnahmen in `deny.toml`: die fünf MPL-2.0-Crates von Tauri 2 (in RequestTailor am 21.11.2026 freigegeben, für GitTailor übernommen am 26.11.2026).
- Name und Logo „GitTailor“ stehen nicht unter Apache. „Git“ ist eine Marke der Software Freedom Conservancy; die Prüfung des Namens ist vor Welle 4 abgeschlossen.
- Jede neue Quelldatei beginnt mit dem Lizenzkopf:
  ```
  // SPDX-License-Identifier: Apache-2.0
  // Copyright 2026 The GitTailor Authors
  ```
  Aus RequestTailor übernommene Dateien (Vorlagen) behalten ihre Zeile „The RequestTailor Authors“; wer sie wesentlich ändert, ergänzt die GitTailor-Zeile darunter.
- Commits tragen ein DCO-Sign-off (`git commit -s`), die CI prüft das. Details: `CONTRIBUTING.md`; Markenregeln: `TRADEMARKS.md`.

## Arbeitsregeln

1. **Schnittstellen zuerst.** Jede Welle beginnt mit einem Schnittstellen-Commit (Typen, Traits, Dateistrukturen). Erst danach wird parallel gearbeitet.
2. **Stränge sind unabhängig.** Ein Strang ist ein eigener Branch oder Worktree. Stränge einer Welle fassen keine gemeinsamen Dateien an, außer den Schnittstellen aus Regel 1.
3. **Tests vor Code.** Zuerst die Abnahmetests aus dem Gate (`docs/wellen/welle-N.md`), dann die Umsetzung. Die Tests entscheiden, nicht der Eindruck.
4. **Gate heißt vorführen.** Fertig ist eine Welle, wenn die CI grün ist und die Abnahme einmal von Hand vorgeführt wurde.
5. **Nichts mitnehmen.** Was das Gate nicht fordert, wandert in eine spätere Welle oder ein Issue.
6. **Lizenzgrenze beachten.** Siehe oben.

Am Ende jedes Auftrags melden: welche Abnahmepunkte grün sind, welche offen, und was bewusst ausgelassen wurde.

## Produktprinzipien

Sie entscheiden jede Feature-Frage.

1. **Das Repository ist die Wahrheit.** GitTailor hält keinen eigenen Zustand, den `git` nicht lesen kann. Eigene Daten liegen in `refs/gittailor/…` oder `.git/gittailor/`, nie in einer Datenbank neben dem Repo. `git status` auf der Kommandozeile stimmt immer mit der App überein.
2. **Kein Account, nie.** Free baut keine Verbindung zu CloudDNA-Servern auf, nur zum Git-Host und zum KI-Anbieter des Nutzers.
3. **Nichts geht verloren.** Jede Aktion, die Refs oder Arbeitsdateien ändert, hat einen Plan, einen Sicherungspunkt und ein Undo. Eine Aktion ohne Undo wird nicht ausgeliefert.
4. **Secrets bleiben lokal.** Schlüsselbund, nie Dateien, nie Protokolle. KI-Aufrufe sind maskiert und zeigen vorab, was gesendet wird.
5. **Performance ist ein Feature mit Budget.** Budgets sind Release-Gates.
6. **Parität über App, CLI und MCP.** Alle drei nutzen `gt-app`.
7. **Der Kern bleibt schlank.** Sprach- und Domänenwissen (auch SAP) kommt als Plugin.
8. **Fairness-Garantie.** Was einmal kostenlos ist, wandert nie hinter eine Bezahlschranke.

## Performance-Budgets

Die Schwellwerte stehen allein in `perf/budgets.toml`, Definitionen in `perf/README.md` (gleiche Messweise wie RequestTailor). `pending = "<Welle, Strang>"` nennt den Strang, der die Messung baut; er entfernt `pending` im selben Commit. `cold_start` und `idle_memory` sind Release-Gates (`gate = "release"`): die CI misst und berichtet, vor jedem Release gilt `node scripts/check-perf-budgets.mjs --require-all --release` auf ruhiger Maschine. Gemessen wird auf macOS und Windows, der schlechtere Wert zählt.

## Technische Leitplanken

| Bereich | Regel |
| --- | --- |
| Plattformen | Nur macOS und Windows als Artefakte. Linux höchstens als CI-Maschine für Prüfungen ohne Desktop-Build, nie als Artefakt. Kein wasm32, kein iOS. |
| Git-Engine | gitoxide über `tk-git`. Kein libgit2 (GPL), kein Pflicht-`git`. Echtes `git` nur in Tests als Vergleich. |
| Geteilter Code | Lebt in `tailor-kit`. Dieses Repo ändert `kit/` nie direkt: Änderung im Kit, Tag, Submodul-Zeiger anheben. |
| Backend | Zwei Umsetzungen der `Backend`-Schnittstelle: Tauri (echt) und Mock. Kein Web-Backend, kein Webclient als Produkt (entschieden 25.11.2026). |
| Vertrag | Rust-Typen in `gt-app` und TypeScript in `apps/ui` laufen nie auseinander; ein Vertragstest erzeugt und prüft `contract.generated.ts`. |
| Umschreiben | Jede umschreibende Aktion legt vorher einen Backup-Ref unter `refs/gittailor/backup/…` an. Force-Push nur als `--force-with-lease`. Geschützte Branches (`main`, `release/*`) sind standardmäßig gesperrt. |
| Namensraum | GitTailor schreibt `refs/gittailor/…` und `.git/gittailor/`, liest `refs/requesttailor/…` mit. |
| Datenschutz | Keine Telemetrie. Kein Netzverkehr außer Git-Host und KI-Anbieter des Nutzers; die Kanarien-Prüfung beweist das. |
| Plugins | Ausschließlich WASM (ab Welle 3, `tk-plugin-host`). |

## Struktur

Stand Welle 0 (Gerüst). Was noch nicht existiert, ist mit der Welle markiert, die es bringt.

```
kit/                  Submodul tailor-kit (Welle 0, Strang K4); vorerst lokale Probekopie, `.gitmodules` zeigt schon auf die endgültige URL. npm-Workspaces `kit/packages/*` (`@tailor-kit/{ui,shell,git-ui,ai-ui}`)
crates/gt-app         Befehlsschicht: Repo-Set, Profile, Operations-Protokoll, Vertragstypen (Welle 0, G2)
crates/gt-cli         CLI `gittailor`, MCP-Server (Welle 4)
crates/gt-ssh         SSH-Connector: russh, Agent, known_hosts, Schlüsselbund (Welle 1, A)
crates/gt-sign        CommitSigner und SignatureVerifier für SSH und GPG (Welle 1, D)
apps/ui               Oberfläche: Shell, Zustand, Backend-Schnittstelle, Mock (Welle 0, G2)
apps/desktop          Tauri-2-Hülle, Crate `gt-desktop` (Welle 0, G2)
apps/dev              Browser-Harness mit Mock-Backend, Playwright, nie ausgeliefert (Welle 0, G2)
plugins/              WASM-Plugins: Struktur-Diff, SAP (Welle 3)
scripts/              Prüfskripte ohne Abhängigkeiten (Lizenzen, Köpfe, DCO, Performance)
perf/budgets.toml     Performance-Budgets, einzige Quelle für die Schwellwerte
ci/canary             absichtlich verbotene Abhängigkeiten; die Lizenz-Gates müssen sie ablehnen
website/              statische Website mit Benchmark-Seite (Welle 4)
brand/                Logo (nicht Apache)
docs/wellen/          je Welle ein Gate-Dokument mit Abnahmetests
```

## Kern-Schnittstellen

Werden mit dem Schnittstellen-Commit jeder Welle hier eingetragen. Änderungen daran sind Schnittstellen-Änderungen (Arbeitsregel 1).

### Hülle (Welle 0, Strang G2)

- `gt_app::RepoSet` / `RepoTab`: die offenen Tabs in Reihenfolge und der aktive (`active` ist `None` genau dann, wenn keine Tabs offen sind). `open` fügt hinzu oder aktiviert ein schon offenes Repository (kein zweiter Tab, id = kanonischer Pfad des Arbeitsbaums), `activate`, `close` (aktiver Tab → rechter, sonst linker Nachbar), `reorder`. `load`/`save` auf einer JSON-Datei im Konfigurationsordner der App (`version` 1; fehlend = leer; beschädigt oder neuere Version = Fehler, nie überschrieben; Schreiben atomar). Das Finden des Arbeitsbaums zu einem Ordner ist Sache von `tk-git`.
- `gt_app::AppError`: `{ kind: "not-found" | "invalid" | "io" | "git" | "git-auth" | "unsupported", message }`. `From<GitError>` (seam N7): `Failed`, `SecretsFound`, `Host` → `git`; `Auth(host)` → `git-auth` (message = host); `Unsupported` → `unsupported`; `Io` → `io`. TypeScript: `AppError` in `types.ts`, `BackendError.kind` in `backend.ts`; both checked by the contract.
- Vertrag: `crates/gt-app/tests/contract.rs` schreibt echte serde-Werte nach `apps/ui/src/commands/contract.generated.ts`, annotiert mit den Typen aus `types.ts`; `npm run check -w apps/ui` scheitert bei Abweichung. Neu erzeugen: `GT_UPDATE_CONTRACT=1 cargo test -p gt-app --test contract`.
- `gt_app::find_worktree(path, home)`: der Arbeitsbaum zu einem Ordner (nächster Vorfahr mit `.git`; eine `.git`-Datei heißt `linked`), als `RepoTab`. Übergang bis `tk-git` (gitoxide-Discovery).
- `apps/ui/src/commands/backend.ts`: `Backend extends GitHostBackend` (`git`, `repositories`, `review` aus `@tailor-kit/git-ui/api`) mit `tabs: RepositoryTabsApi` (`list`, `pick` (Ordnerwahl der Hülle, Abbruch = unverändert), `open(path)`, `activate`, `close`, `reorder`; jede Antwort ist das ganze `RepoSet`), `BackendError` (`kind` des `AppError` oder `shell`). Zwei Umsetzungen: `TauriBackend` (`apps/desktop/src/backend.ts`; sein Git-Teil weist jeden Aufruf mit `BackendError` `shell` ab, bis der echte Kern mit G-11 kommt, keine Scheindaten) und `MockBackend` (`apps/ui/src/commands/mock.ts`, gleiche Regeln wie `RepoSet`, `mock.test.ts` wiederholt die Rust-Fälle; Git-Teil: das Mock-Git des Kits, ein Demo-Repository hinter jedem Tab, Szenario `showcase`, per `MockOptions.scenario` änderbar).
- `apps/ui/src/state/git-host.ts`: `createGitHost(app, views)` ist das `GitHost` des Kits (Naht N6) aus `AppState`; `GT_BRAND` (`GitTailor`, `application/x-gittailor-commit`, `refs/gittailor`, „repository“). Kein `content`, `unsaved()` = `[]`, `activeRepository` = aktiver Tab, `repositories` = die Tabs, Einstellungen der Ansichten nur im Speicher (nichts Neues wird abgelegt). Die Datei- und Änderungsansicht des Kits haben keinen eigenen Blame-Knopf; GitTailor liefert ihn als Git-Aktion „Blame“ (Erweiterungspunkt `gitActions`, Ziel `file`) und den Befehl „Git: Browse files“. `AppState` führt dazu `reloadCount`, `reload()`, `showDialog`/`closeDialog` (Dialoge der Ansichten im `DialogHost` des Kits).
- `apps/ui`: `startApp(target, backend)`; `AppState` übernimmt nach jeder Aktion die ganze Antwort des Backends. Hülle `shell/{AppShell,RepoTabs,Sidebar,StatusBar}.svelte`: `AppShell` setzt `setGitHost` und `provideGitViews`, die Seitenleiste ist das `GitPanel` des Kits, der Hauptbereich `GitViewHost` (Graph, Änderungen, Dateibaum, Blame); ein Tabwechsel schließt die offene Ansicht; Kürzel ⌘/Strg+O, ⌘/Strg+1…9, Strg+Tab. Stile: `@tailor-kit/ui/styles/{tokens,base}.css` (Namen `--rt-*`), dazu `styles/app.css` (Rahmen, Markenfarbe auf gefüllten Bedienelementen).
- `gt-desktop` (`apps/desktop/src-tauri`): `builder()` ist die ganze App ohne `run` (für `gittailor-pro`: `.plugin`, `.manage`). Befehle `tabs_{list,pick,open,activate,close,reorder}`, jeder dreifach registriert (`build.rs`, `generate_handler!`, `capabilities/default.json`) und in `COMMANDS` von `src/backend.ts`; `backend.test.ts` prüft, dass alle vier gleich sind. `build.rs` exportiert Befehle und Capabilities als `DEP_GT_DESKTOP_*` (`links = "gt-desktop"`). Tabs in `<app_config_dir>/repositories.json` (`$GT_CONFIG_DIR` für Tests und Messungen); jede Änderung wird erst geschrieben, dann geantwortet; eine beschädigte Datei wird nie überschrieben. Ordnerwahl auf der Rust-Seite, die Capability erlaubt keine Plugin-APIs.
- Messmodus (`gt_desktop::perf`): `GT_PERF_DIR` bekommt `marks.log`, `GT_PERF_T0` ist der Startzeitpunkt des Messskripts; die Marke `first-frame` schreibt `tabs_list`, das die Oberfläche im ersten Task nach dem ersten Frame aufruft (`afterFirstFrame` in `apps/ui/src/index.ts`). `scripts/perf/{run,desktop,memory}.mjs` (Vorlage aus RequestTailor) starten den Release-Build zehnmal mit einem offenen Repository (dieses Repo) und schreiben `perf/results.json`. `scripts/perf/git.mjs` baut die Fixture-Repositories (50 000 Dateien bzw. 100 000 Commits, echtes `git` nur dort) und misst über `crates/gt-app/examples/perf_{status,graph}.rs` den ausgelieferten Lesepfad `gt_app::git::read`: `git_status_large` und `git_graph_native` (nativer Teil von `git_graph_large`). Den Ansichtsteil messen `scripts/perf/graph-view.mjs` und `apps/dev/e2e-perf/graph.measure.ts` (Playwright, Chrome, Mock mit dem synthetischen Verlauf des Kits, `?graph=<n>`): `git_graph_large` = `git_graph_native` + erste Zeilen sichtbar bei 100 000 Commits, dazu `git_graph_frame` (p95 beim Scrollen, 10 000 Commits); beide ohne `pending`, siehe `perf/README.md`.
- `apps/dev`: die Oberfläche im Browser auf dem Mock (`npm run dev -w apps/dev`, Port 5180; `?open=<n>`, `?picks=<pfad>,-`), Playwright in `apps/dev/e2e/` mit installiertem Chrome: `tabs.spec.ts` (Hülle) und `git-views.spec.ts` (G-10: Panel, Graph, Änderungen mit Diff, Dateibaum, Blame). Wird nie ausgeliefert. Review- und KI-Teil folgen in späteren Wellen. Die `tsconfig.json` von `apps/*` setzen `noUncheckedIndexedAccess: true`; die Kit-Pakete sind Quellpakete, werden mit den Einstellungen des Produkts geprüft und bestehen das seit tailor-kit #3.

### Git-Kern (Welle 0, G-11, nur lesend)

- `gt_app::git`: `profile()`/`options()` (Profil von GitTailor für `tk-git`), `open(path)` (das ganze Repository zum Arbeitsbaum, Scope = Arbeitsbaum-Wurzel) und `git::read::*`, eine Funktion je Lesebefehl (`status`, `diff`, `log`, `branches`, `rev_parse`, `show`, `file_log`, `graph`, `refs`, `changes`, `file_diff`, `remotes`, `stashes`, `last_action`, `working_copy`, `file_tree`, `blob`, `blame`, `search_history`, `reflog`, `commit_info`). Sie antworten mit den Wire-Typen aus `tk-git-types` (`gt_app::git::types`) und `AppError`. Pfade: Repository-relativ mit führendem `/`, außer `status` und `diff` (ältere Schnittstelle: ohne `/`). App, CLI (Welle 4) und MCP nutzen dieselben Funktionen.
- Profil: `Product` `GitTailor` (Committer-Fallback `gittailor@localhost`, User-Agent `git/gittailor`, Scope-Wort „repository“); `RefNamespace::new("gittailor", &["requesttailor"])` (schreibt `refs/gittailor/…` und `.git/gittailor/`, liest `refs/requesttailor/backup/…` mit); kein `FileMerger`, kein `ScopeFiles`, noch kein `CommitScanner` (der Text-Scanner `tk-scan` hat keine fertige `CommitScanner`-Umsetzung; sie kommt mit dem ersten Schreibbefehl).
- Tauri-Befehle `git_{status,diff,log,branches,rev_parse,show,file_log,graph,refs,changes,file_diff,remotes,stashes,last_action,working_copy,file_tree,blob,blame,search_history,reflog,commit_info}` in `apps/desktop/src-tauri/src/git.rs`: wirken auf den aktiven Tab (`Tabs::active_path`; ohne Tab `not-found`), laufen auf einem Blocking-Thread, dreifach registriert wie die Tab-Befehle und in `COMMANDS`/`GIT_COMMANDS` von `src/backend.ts`. Kein Befehl schreibt: der `TauriBackend` lehnt jede schreibende `GitApi`-Methode mit `BackendError("shell", …)` ab („Schreiben kommt mit Plan, Sicherungspunkt und Undo in einer späteren Welle“), ebenso alles, was noch nicht angeschlossen ist (`review`, `repositories`, `treeAt` …).
- Nur-lesend ist geprüft: `crates/gt-app/tests/git_read.rs` (`reading_never_changes_the_repository`: kein Byte in `.git` oder im Arbeitsbaum ändert sich, kein `.git/gittailor`) und `apps/desktop/src-tauri/tests/git.rs` (alle Befehle durch Tauris IPC und Capability auf einer Mock-Runtime).
- Vertrag: `contract.generated.ts` enthält jetzt auch die Wire-Typen des Kits (`GitStatus`, `GitGraphPage`, `GitWorkingCopy`, `GitBlame` …), annotiert mit `@tailor-kit/git-ui/types`; weicht ein Rust-Typ vom TypeScript des Kits ab, scheitert `npm run check -w apps/ui`.
- Playwright gegen die Tauri-Hülle: `apps/dev/e2e-tauri/git-views.tauri.spec.ts` (`npm run e2e:tauri -w apps/dev`) hängt sich über `--remote-debugging-port` an WebView2 und läuft nur auf Windows (CI-Job `desktop (windows)`); WKWebView (macOS) und WebKitGTK haben keinen solchen Port, `tauri-driver` spricht WebDriver, das Playwright nicht kann. Auf macOS ersetzt `cargo test -p gt-desktop --test git` plus die Vorführung von Hand diesen Lauf.

### Täglicher Client (Welle 1, Schnittstellen-Commit)

Gate und Abnahmepunkte: `docs/wellen/welle-1.md`. Sechs Stränge auf eigenen Branches, jeder fasst nur seine Dateien an: A SSH (`wave1/a-ssh`, Kit `w1/ssh-transport`), B Staging (`wave1/b-staging`), C Repos (`wave1/c-repos`), D Signieren (`wave1/d-signing`), E Profile (`wave1/e-profiles`), F Commit und Sync (`wave1/f-commit-sync`, Kit `w1/commit-action`). Der Commit setzt alle gemeinsamen Dateien einmal vollständig; die Stränge füllen nur Rümpfe.

- `gt_app::ssh` (A): `SshKey`, `SshKeyRequest`, `SshAgentStatus`, `KnownHost`, `HostKeyPrompt`/`HostKeyDecision`/`HostKeyProblem`, Trait `HostKeyPrompter` (App: Dialog, CLI: Terminal, MCP und nicht interaktiv: ablehnen), Trait `SshService`. Schlüssel und `known_hosts` sind die Dateien in `~/.ssh` (Formate von OpenSSH), Passphrasen nur im Schlüsselbund (`tk-secrets`, Slot `gittailor/ssh/<fingerprint>`); ein geänderter Hostschlüssel wird nie automatisch vertraut. Die Umsetzung kommt als Crate `gt-ssh` (russh, `ring`), der Kit-Teil ist `tk_git_types::ssh::{SshTarget, SshStream, SshConnector}` mit `Repo::with_ssh` (Naht N10, Kit-Patch, siehe unten).
- `gt_app::profiles` (E): `Profile` (Identität, SSH-Schlüssel, `ProfileSigning`, `ProfileRule::{Folder, Remote}`), `ProfileList`, `ResolvedProfile` mit `ProfileReason` (`chosen` > `remote` > `folder` > `default` > `none`), Traits `ProfileLookup` (das fragen A, D und F; im Test eine Attrappe) und `ProfilesService`. Ablage `<config>/profiles.json` (Version 1, atomar, `.bak`, nie überschreiben bei beschädigt oder neuer), je Repository `.git/gittailor/profile`. Die Git-Konfiguration wird nie geschrieben, der Commit trägt die Identität selbst.
- `gt_app::signing` (D): `SigningFormat`, `SigningCapabilities` (`gpg` fehlt = nur SSH), `GpgKey`, `AllowedSigner`, Trait `SigningService`. SSH-Signatur in Rust (SSHSIG), GPG über das installierte `gpg` (kein Linken, Passphrase fragt `gpg-agent`); `CommitSigner` und `SignatureVerifier` des Kits kommen aus dem Crate `gt-sign`, geprüft wird gegen echtes `git verify-commit`.
- `gt_app::workspace` (C): `WorktreeInfo`, `SyncSettings` (Hintergrund-Fetch, mindestens 60 s), `CloneRequest`, Trait `WorkspaceService`; die Zusammenfassung je Tab ist das `GitRepoSummary` des Kits.
- `gt_app::undo` (alle): `Undo::{Journal, Inverse, Trash, Remote}` und `WRITE_COMMANDS`, die Klasse jedes schreibenden Befehls. **Undo-Vertrag von Welle 1:** was Refs oder Arbeitsdateien ändert, läuft über `GitApi.plan/apply` (Backup-Ref `refs/gittailor/backup/…`, Journal, `undo`); Index-Änderungen sind ihre eigene Gegenoperation; was Arbeit vernichtet (Zeilen verwerfen, Schlüssel, Profil, Unterzeichner löschen) hält vorher eine wiederherstellbare Kopie; Push ist nur Fast-forward, nie Force; sein Undo (entschieden 27.11.2026) setzt den Remote-Branch mit Lease gegen den gepushten Wert zurück, nur solange er noch dort steht, auf `main`/`master`/`release/*` nur mit `git config gittailor.undoProtectedPush true`; sonst abgelehnt mit dem Hinweis auf einen Revert-Commit (`git_push` ist `Journal`; `Remote` bleibt nur, was allein auf dem Git-Host lebt: `review_create`). `AppError::not_yet(strand, was)` ist die Antwort der Rümpfe.
- Befehle: je Strang eine Datei `apps/desktop/src-tauri/src/{ssh,staging,repos,signing,profiles,sync}.rs`, jeder Befehl schon dreifach registriert (`build.rs`, `generate_handler!`, Capability) und in `WAVE1_COMMANDS` von `apps/desktop/src/backend.ts`; die Rümpfe antworten `unsupported` („wave 1, strand X“). Der Strang ersetzt nur den Rumpf und behält Namen, Argumentnamen und Typen. `backend.test.ts` prüft die Dreifach-Registrierung und dass jeder Befehl entweder in `READ_ONLY` steht oder eine Klasse in `WRITE_COMMANDS` hat.
- TypeScript: `Backend` hat zusätzlich `ssh: SshApi`, `profiles: ProfilesApi`, `signing: SigningApi`, `workspace: WorkspaceApi` (`apps/ui/src/commands/backend.ts`, Typen in `types.ts`, Feldnamen wie in Rust, also `snake_case`). Mock: `apps/ui/src/commands/mock/{ssh,profiles,signing,workspace}.ts` (Lesen leer oder aus dem Mock-Git, Schreiben `unsupported`). Tauri: `apps/desktop/src/wave1/{ssh,profiles,signing,repos,staging,sync}.ts`; die Git-Schreibmethoden von B und F (und `verify` von D) bleiben bis zu ihrem Strang vom `TauriBackend` abgelehnt, der Strang verdrahtet sie in seiner Datei und nimmt sie aus dem Ablehnungstest.
- Oberfläche: `apps/ui/src/extensions/{ssh,staging,repos,signing,profiles,sync}.ts` (je Strang eine `GitExtension` des Kits oder `null`, gesammelt in `extensions/index.ts`, eingehängt in `createGitHost`) und `apps/ui/src/settings/{ssh,signing,profiles}.ts` (je Seite `SettingsPage | null`, gesammelt in `settings/pages.ts`). Strang C baut Menüeintrag und Ansicht der Einstellungen und die Hülle (`shell/**`).
- Strang C (Repos, gebaut): `gt_app::workspace` hat die Funktionen `summary(id, pfad)` (das `GitRepoSummary`; Branch auch ohne ersten Commit, `operation` aus `.git`), `worktrees(pfad)` (liest `.git/worktrees/*`, Hauptbaum zuerst, gleich `git worktree list --porcelain`), `SyncSettings::{load,save}` (`<config>/settings.json`, Version 1, andere Schlüssel bleiben, beschädigt oder neuer wird nie überschrieben), `recent`/`record_recent` (`<config>/recent.json`, die letzten 20; `Tabs::change` trägt jede Änderung ein), `Activity` (wer eine Aktion auf einem Repository ausführt, hält `activity().begin(<Tab-Id>)`; der Hintergrund-Fetch ruht dann), `BackgroundFetch::tick` (nur offene Tabs, nur das Remote, nur Fälligkeit nach `interval_secs`; Fehler leise in `issues()`, `unsupported` (SSH bis Strang A) ohne Zeichen), `clone_repository`/`init_repository`. Neue Lesebefehle `repos_recent` und `repos_fetch_issues` (`WorkspaceApi.recent()`, `.fetchIssues()`, Typ `FetchIssue`). Undo-Klasse des Fetch: schreibt nur `refs/remotes/*`, vom Kit als nicht undo-fähig geplant (`GitPlan.undoable = false`, kein Journal), kein eigener Befehl, daher nicht in `WRITE_COMMANDS`. Seams: HTTPS-Zugangsdaten (`NoCredentials`, Strang F tauscht die Quelle in `repos.rs` aus), SSH (Strang A setzt den Connector in `gt_app::git::options`). UI: `shell/workspace.svelte.ts` (`WorkspaceState`), `QuickSwitcher` (⌘/Strg+P), `CloneDialog`, Seitenleiste mit Branches, Remotes, Tags, Stashes, Worktrees; Einstellungen `settings/{SettingsView.svelte,pages.ts,sync.ts}` (⌘/Strg+Komma, Hash `#settings/<id>`; die Seite `sync` ist die erste). Messung `repo_switch`: `node scripts/perf/run.mjs --only switch` (native Lesezeit plus Zeichnen der Hülle auf dem Mock in Chrome). `GT_DEV_PORT` verschiebt den Dev-Server der Playwright-Läufe (Standard 5180).
- Kit-Anteile: Naht N10 (SSH-Connector, `tk_git_types::ssh`, `Endpoint::Ssh`, `Repo::with_ssh`) und Fetch, Clone und Push über SSH sind im Kit (`v0.1.3`, `v0.1.4`). `GitAction::Commit` (Plan, Backup-Ref, Journal, Undo) baut Strang F im Kit (`w1/commit-action`). Dieses Repo ändert `kit/` nie direkt. Lizenzen der Kandidaten und die Entscheidungen: `docs/wellen/welle-1.md`.
- SSH (Strang A, gebaut): Crate `gt-ssh` (russh 0.65, Schlüssel, Agent, `known_hosts` mit Rückfrage über `HostKeyPrompter`, `~/.ssh/config`-Teilmenge, Passphrase im Schlüsselbund unter Dienst `GitTailor`, Slot `gittailor/ssh/<fingerprint>`). `gt_app::ssh::{install_connector, connector_for, clone}`: `git::open` setzt den Connector, `workspace::clone_repository` klont über `ssh::clone`. `gt_desktop::ssh::{setup, use_profiles}` im Setup; `gt_ssh::SshClient::for_worktree(&dyn ProfileLookup, pfad)` bietet nur den Schlüssel des Profils an.
- Signieren (Strang D, gebaut): Crate `gt-sign` (hängt von `gt-app` ab, nicht umgekehrt). SSH-Signaturen in Rust (`ssh-key`, SSHSIG wie `ssh-keygen -Y sign`), GPG über das installierte `gpg`. Ein Schreiber signiert nur, wenn er mit `gt_sign::open(pfad, env, profiles)` öffnet oder `.with_signing(gt_sign::signing(..))` setzt. `allowed_signers` im Format von OpenSSH (Undo-Klasse Trash). RSA/ECDSA signieren nur über den Agenten (Advisories der direkten Crates). Stash-Commits unsigniert bis Kit-Issue #8.
- Commit und Sync (Strang F): `gt_app::sync::Writer` (Profil über `ProfileLookup`, Identität nach `profiles::commit_identity`, dann die im Formular eingegebene, sonst wird der Commit abgelehnt; `committed` ruft nach jedem Commit `Profiles::finish_commit`; Signieren über den Trait `SignerSource`, in der App `gt_sign::signing`; Zugangsdaten über `StoredCredentials` aus dem Schlüsselbund, `gt_desktop::sync::credentials()` auch für andere Stränge). Jeder Schreibbefehl ist eine Kit-Aktion (`commit` = `GitAction::Commit`, `checkout` = `Switch`, `push` = `Push` oder `Publish` nach `origin`, `pull` = `Pull`) mit `Repo::with_push_undo(true)` und `with_author`. Secret-Scan vor jedem Commit: `SecretScanner` (`CommitScanner` auf `tk-scan`, Marker `gittailor-scan:allow`, `gittailor-scan:allow-next-line`). `config("gittailor.commit.templatetext")` liefert den Text der Datei aus `commit.template`. Pull Requests: `create_pull_request` über `tk-review` (GitHub; Token im Schlüsselbund, Slot `tk_review::token_slot`). Oberfläche: `extensions/sync.ts` (Vorlage, Conventional-Commit-Dialog, „Change last commit…“ über den Amend-Assistenten des Kits, „Create pull request…“ mit Token-Dialog, Hinweis nach dem Push, ⌘/Strg+Enter springt in die Nachricht), `extensions/MergeFilesView.svelte` ist die Ansicht `merge` (in `AppShell` als `hostView`). Tests: `commit_scan`, `sync`, `undo_sync`, `pull_request` (gt-app), `tests/sync.rs` (gt-desktop), `apps/dev/e2e/{commit,conflict,keystrokes}.spec.ts`; Dev-Harness `?scenario=`, `?identity=1`, `?template=1`, `?incoming=conflict`, `?review=github`. `commit_keystrokes` misst `node scripts/perf/run.mjs --only keystrokes`.
- Staging (Strang B): `gt_app::staging` öffnet das Repository mit dem Profil und ruft die Index-Operationen des Kits (`index_diff`, `stage`, `unstage`, `stage_patch`, `unstage_patch`, `discard_patch`); `restore_discard(worktree, path)` bringt die Zeilen des letzten Verwerfens zurück (Sicherungspunkt `refs/gittailor/backup/<unix>/discard[-n]` vom Kit, Wiederherstellen als Aktion `RestoreFiles` mit eigenem Backup und Journal). Zusätzlicher Befehl `git_restore_discard { path }` (Klasse `Journal`) und auf `git` ein Zusatzmethode `restoreDiscard(path)` (`apps/ui/src/staging/api.ts`, `StagingGit`; Tauri in `wave1/staging.ts`, Mock in `commands/mock/staging.ts`). Oberfläche in `apps/ui/src/staging/`: `StagingList` (Liste im Commit-Formular, nur im Modus „Stage before committing“; Standard bleibt „ohne Staging“), `StagingView` (Hunks und Zeilen, Maus und Tastatur). Tests: `staging_compare`, `discard_undo` (Vergleich mit echtem `git`), `apps/dev/e2e/staging.spec.ts`; der Dev-Harness kennt `?readme=multi` für ein Mehrzeilen-Beispiel.
- Abnahme-Gerüste (übersprungen, benannt nach den Punkten): `crates/gt-app/tests/wave1_gate.rs`, `apps/dev/e2e/wave1-gate.spec.ts`.

### Sicherheitsnetz (Welle 2, Schnittstellen-Commit)

Gate, Datenmodell, Undo-Invarianten und Abnahmepunkte: `docs/wellen/welle-2.md`. Sechs Stränge, jeder fasst nur seine Dateien an (Liste im Gate-Dokument): A Zeitmaschine (`wave2/a-timemachine`, Kit `w2/state`), B Undo für alles (`wave2/b-undo`, Kit `w2/undo-all`), C Probelauf (`wave2/c-dryrun`, Kit `w2/dry-run`), D Konflikt-Radar (`wave2/d-radar`, Kit `w2/forecast`), E Wechsel ohne Stash (`wave2/e-parking`), F Secret-Schutz (`wave2/f-secrets`). Kit-Teile je Strang in einer neuen Kit-Datei; `w2/state` wird zuerst gemergt und getaggt (B und E brauchen es).

- **Datenmodell (Prinzip 1)**, Konstanten und Namen in `gt_app::oplog`: Operations-Protokoll `refs/gittailor/oplog` (Commit-Kette über den ersten Elternteil, Baum `operation.json` + `refs` = Ref-Stand danach, zweiter Elternteil = Schnappschuss davor); Schnappschüsse `refs/gittailor/snapshots/<arbeitsbaum>/<unix>-<n>` (Elternteil `HEAD`, Baum `files/`, `index/`, `refs`, `snapshot.json`; ändert nie `.git/index` oder Arbeitsdateien); Geparktes `refs/gittailor/parked/<arbeitsbaum>/<branch>` (wie ein `git stash`-Commit, `/` als `%2F`, `%` als `%25`); `.git/gittailor/pending.json` (Write-ahead der laufenden Operation, atomar); `.git/gittailor/config` (Git-Config-Format, `[timeMachine]`, `[parking]`; `.git/config` bleibt unberührt). `<arbeitsbaum>` = `main` oder `wt-<Name>`. Das Kit-Journal `.git/gittailor/actions.jsonl` bleibt das Undo einer einzelnen Kit-Aktion.
- `gt_app::oplog` (A): `Operation` (`action` = `GitAction`-Tag oder eigener Tag wie `stage`, `restore`, `undo`, `redo`, `accept-dry-run`, `switch-parked`, `rescue-secret`; `kit_undo` = Journal-Ids der Schritte; `undoes`; `stale` nur beim Lesen), `OperationSource` (`app`/`cli`/`mcp`), `OperationStart`, `PendingOperation`, `OperationResult` (Antwort jedes Befehls, der eine Operation ausführt), `Recovery`/`RecoveryChoice` (`back`/`keep`), Trait `OperationLog` (`begin` → Kit-Schritte mit `step` → `finish`; `list`, `get`, `recovery`, `resolve_recovery`), `crash_point(schritt)` (nur Debug-Builds, `GT_CRASH_AT`) für den Abbruchtest.
- `gt_app::timemachine` (A): `Snapshot`, `SnapshotReason` (`timer`, `before-action` (immer, auch abgeschaltet), `manual`), `TimelineEntry` (`kind` `operation`/`snapshot`), `TimelineQuery`/`TimelinePage`, `RestorePoint` (Schnappschuss, oder Operation mit `before`), `TimeMachineSettings` (Standard: an, 5 min, 14 Tage, 10 MiB je Datei), Trait `TimeMachineService`.
- `gt_app::undo` (B; die Tabelle `WRITE_COMMANDS` gehört dem Schnittstellen-Commit): neue Klassen `Log` (Undo über das Protokoll, `UndoApi.undo`) und `Own` (schreibt nur eigene Zeitpunkte, `tm_snapshot`); `UndoState { undo, redo }`, Trait `UndoService`. Undo ist selbst eine Operation, ihr Undo das Redo; veraltet heißt abgelehnt ohne Änderung.
- `gt_app::dryrun` (C): `DryRun` (auch Vorschau von Wiederherstellen und Rettung; `graph` ist ein `GitGraphPage` für die Graphansicht des Kits, `exact` = Übernehmen ergibt dieselben Ids), Trait `DryRunService`. Probeläufe nur im Speicher; `.git` bleibt byte-gleich.
- `gt_app::radar` (D): `ForecastTarget` (`upstream`, `default-branch`, `pull-request`), `ConflictForecast` (Dateien als `GitMergeFile` des Kits, `uncommitted`), `ConflictRadar`, Trait `ConflictRadarService`. Kein eigener Netzverkehr, Ergebnis nur im Speicher. Umgesetzt (Kit `v0.1.6`: `Repo::merge_forecast` mit Umbenennungserkennung im Objektspeicher im Speicher, Konfliktdateien wie `git merge-tree --write-tree --name-only`; `Repo::default_branch`, `Repo::review_heads`): `radar::targets`/`input`/`compute`, `Radar` (Ergebnis je Arbeitsbaum, `tick` rechnet nach einer Änderung von `HEAD`, Ziel-Refs oder geänderten Pfaden erst nach `DEBOUNCE` Ruhe, ruht bei `Activity`; `set_pull_requests` nimmt die zuletzt vom Host gelisteten offenen PRs, ohne Liste zählt jeder Review-Ref). Desktop: `radar::setup` verwaltet `RadarState` und einen Thread, der alle 2 s den aktiven Tab ansieht (aus bei `GT_PERF_DIR`). Oberfläche: `apps/ui/src/radar/` (`RadarStore` fragt `get` nach jedem Neuladen und alle 5 s), Erweiterung `radar`: Aktion im Panel („2 files collide with main“), Hinweis im Graph, Ansicht `radar/forecast`; „Try the merge…“ öffnet die Ansicht `dryrun/preview` von Strang C mit `props.action` (`{ action: "merge", from }`).
- `gt_app::parking` (E): `ParkedChanges`, `ParkingSettings`, `SwitchOutcome`, Trait `ParkingService`; Nähte `adjust_plan` (in `Writer::plan`) und `intercept` (in `Writer::apply`, Rumpf `None`; E ruft danach `Writer::apply_unhooked`, nie `apply`).
- `gt_app::rescue` (F): `CommitFinding` (`SecretFinding` des Kits plus `commit`), `OutgoingScan`, `RescueRequest` (Funde, nie der Wert), Trait `SecretProtectionService`; Naht `check_push` in `Writer::push` (Rumpf `Ok(())`).
- `AppError::coming(welle, strang, was)` ist die Antwort der Rümpfe („… (wave 2, strand X)“); `not_yet` bleibt für Welle 1.
- Befehle: je Strang `apps/desktop/src-tauri/src/{timemachine,undo,dryrun,radar,parking,rescue}.rs` mit `tm_*`, `undo_*`, `dryrun_*`, `radar_*`, `parking_*`, `secrets_*`, dreifach registriert und in `WAVE2_COMMANDS`; Lesen und Probeläufe in `READ_ONLY`, alles andere mit Klasse in `WRITE_COMMANDS`. `timemachine::setup` (Zeitgeber) und `radar::setup` (Hintergrund) stehen schon in `builder()` und tun bis zum Strang nichts. Den Rest von `crates/gt-app/src/sync.rs` und `apps/desktop/src-tauri/src/sync.rs` besitzt in Welle 2 Strang B.
- TypeScript: `Backend` hat zusätzlich `timeMachine: TimeMachineApi`, `undo: UndoApi`, `dryRun: DryRunApi`, `radar: ConflictRadarApi`, `parking: ParkingApi`, `secrets: SecretProtectionApi`; Typen in `types.ts` (`SecretFinding` dort aus dem Kit weitergereicht). Mock: `apps/ui/src/commands/mock/{timemachine,undo,dryrun,radar,parking,rescue}.ts` (Lesen leer, Rechnen und Schreiben `unsupported`). Tauri: `apps/desktop/src/wave2/<strang>.ts`.
- Oberfläche: `apps/ui/src/extensions/{timemachine,undo,dryrun,radar,parking,rescue}.ts` (gesammelt in `wave2Extensions`, eingehängt in `createGitHost`; ⌘/Strg+Z installiert B in seiner Erweiterung wie `commitShortcut`), Einstellungsseiten `apps/ui/src/settings/{timemachine,parking}.ts`.
- Messung: `node scripts/perf/run.mjs --only snapshot,forecast` (`scripts/perf/{snapshot,forecast}.mjs` melden „pending“, bis A und D sie bauen und `pending` aus `perf/budgets.toml` nehmen). Der Teil `switch` läuft wieder (die Verzweigung fehlte seit dem Merge von Strang F).
- Abnahme-Gerüste: `crates/gt-app/tests/wave2_gate.rs`, `apps/dev/e2e/wave2-gate.spec.ts`.

## Befehle

Toolchain ist in `rust-toolchain.toml` gepinnt (gleicher Kanal wie RequestTailor und tailor-kit); Upgrades sind ein eigener Commit.

```sh
cargo build --workspace --all-targets --locked
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo deny --all-features check
npm ci --ignore-scripts && npm run check:licenses && npm run test:scripts
npm run check -w apps/ui && npm test -w apps/ui     # TypeScript inkl. Vertrag, Unit-Tests
npm run check -w apps/dev && npm run e2e -w apps/dev # Playwright auf dem Mock (installiertes Chrome)
npm run e2e:tauri -w apps/dev                        # Playwright gegen die Tauri-Hülle (nur Windows, Release-Build vorher)
npm run check -w apps/desktop && npm test -w apps/desktop
npm run dev -w apps/desktop                          # Desktop-App lokal (Tauri, Port 1430)
npm run build -w apps/desktop                        # Release-Build ohne Bundle
GT_UPDATE_CONTRACT=1 cargo test -p gt-app --test contract   # Vertrag neu erzeugen
node scripts/check-license-headers.mjs
node scripts/check-no-vendor-hosts.mjs              # keine CloudDNA-Hosts in Binärdatei und Bundle (nach dem Release-Build)
node scripts/check-network.mjs                    # Netz-Mitschnitt G-13: Start mit leerem Profil, nur Loopback erlaubt (Release-Build vorher); --with-repo <pfad> erlaubt die Remote-Hosts des Repositorys
node scripts/check-dco.mjs origin/main..HEAD
node scripts/check-perf-budgets.mjs --require-all
node scripts/perf/run.mjs --check                   # misst cold_start, idle_memory, git_status_large, git_graph_native, git_graph_large, git_graph_frame (Release-Build vorher bauen); --only status,graph,graph-view nur die Git-Teile, snapshot,forecast die Teile von Welle 2
gitleaks git --no-banner --redact --config .gitleaks.toml .
ci/canary/run.sh
```

Keine gehostete CI (entschieden 27.11.2026): der Workflow `.github/workflows/ci.yml` bleibt als Beschreibung im Repo, ist auf GitHub abgeschaltet. Das lokale Gate ist `scripts/check-all.sh` (`--fast` ohne Playwright); es führt die Befehle oben der Reihe nach aus, Warnungen sind Fehler (`RUSTFLAGS=-D warnings`). „CI grün“ in Gates und Arbeitsregel 4 heißt: `scripts/check-all.sh` grün auf macOS, die Windows-Prüfungen (`e2e:tauri`, Desktop-Build, Messung) von Hand auf Windows. Remote: `github.com/clouddnagmbh/gittailor` (privat), `gittailor-pro` (privat).

## Konventionen

- Code, Kommentare, Commit-Messages und öffentliche Doku auf Englisch (das Repo wird öffentlich); diese Datei und `docs/wellen/` sind auf Deutsch.
- `unsafe` ist workspace-weit verboten (`deny`); eine Ausnahme braucht `#[allow(unsafe_code)]` mit Begründung direkt daneben.
- Neue Crates erben `version`, `edition`, `license` und `[lints]` aus dem Workspace.
- Crate-Präfix `gt-`, Kit-Crates `tk-`. Die Namen sind bis zur Markenprüfung vorläufig (Welle 4).
