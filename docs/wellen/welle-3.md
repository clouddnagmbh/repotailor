# Welle 3 – Profi-Umfang

**Ziel:** Kein Umsteiger von Fork oder Tower vermisst etwas. Interaktiver Rebase (auch per Drag-and-drop im Graph), Force-Push nur mit Lease, gestapelte Branches und Git-Flow, Submodule, Sparse Checkout und Worktrees, Git LFS, Hooks mit sichtbarer Ausgabe und externe Werkzeuge, Struktur-Diff und Merger als WASM-Plugins, Pull Requests auf Bitbucket, Azure DevOps und Gitea/Forgejo. Alles unter den Regeln von Welle 2: jede schreibende Aktion ist eine Operation mit Schnappschuss davor und Undo, jede umschreibende hat einen Probelauf.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Jeder Abnahmepunkt nennt den Test oder die Vorführung, die ihn entscheidet. Status: ☐ offen · ◐ teilweise · ☑ grün. Die Abnahmeliste aus Nutzersicht ist [`docs/UMSTEIGER-CHECKLISTE.md`](../UMSTEIGER-CHECKLISTE.md); jede ihrer Zeilen verweist auf einen Punkt hier oder auf eine frühere Welle.

## Ausgangslage (Stand 27.11.2026, Kit `v0.2.2`, Welle 2 vollständig)

| Vorhanden | Folge für Welle 3 |
| --- | --- |
| Kit: `pick`, `write_tree`, `write_commit`, `GitAction::Rewrite` (Branch auf einen im Speicher gebauten Tipp, Backup, Journal, Undo; blockiert `published`), Probelauf im Objektspeicher (`Repo::dry_run`, `accept`), Prognose (`merge_forecast`) | Rebase ist eine Folge von Picks im Speicher; erst am Ende bewegt sich der Branch (KONZEPT, Architektur). Probelauf, Radar und Undo bekommen dieselbe Grundlage. |
| Kit: Push nur Fast-forward; Undo eines Push setzt mit Lease zurück (`with_push_undo`) | Force-with-lease baut auf derselben Lease-Mechanik; Opt-in des Produkts wie `with_push_undo`. |
| RepoTailor: `sync::is_protected` (fest `main`, `master`, `release/*`), `repotailor.undoProtectedPush` | Strang B macht daraus ein Regelwerk je Repository. |
| RepoTailor: Operations-Protokoll, Schnappschüsse, `undo::record`, `rpt_desktop::timemachine::install_operation_log`, `dryrun::DryRuns` | **Jede** neue Schreibaktion läuft als Operation über `rpt_app::undo::record` (Schnappschuss davor, Protokolleintrag, Undo über `UndoApi`); jede umschreibende bietet einen Probelauf (`DryRun`). |
| Kit: `FileMerger` (Naht N1), RepoTailor setzt keinen | Strang G hängt die Merger-Plugins dort ein. |
| Kit: `tk-review` mit `ReviewProvider` (GitHub, GitLab), `ReviewKind` geschlossen | Strang H setzt im Kit nur die Kennungen der neuen Hosts; die Umsetzungen liegen hier (Lizenzgrenze). |
| RequestTailor: `crates/rt-plugin` (wasmi 2, Fuel, 64 MiB, eine Instanz je Aufruf, Manifest als Custom Section, Host-Aufrufe mit Rechten), `crates/rt-plugin-sdk` | Strang G löst den allgemeinen Teil als `tk-plugin-host` ins Kit heraus. RequestTailor nutzt das Kit noch nicht (eigenes `rt-git`); seine Umstellung ist ein eigener, späterer Schritt. |
| Kit-UI: Graphzeilen sind `draggable` (MIME der Marke), es gibt kein Ablageziel; `ImageDiff`, Wortdiff, `FileCompare` vorhanden | Strang A ergänzt im Kit einen Erweiterungspunkt für Ablagen im Graph. |

## Entscheidungen dieses Schnittstellen-Commits

1. **Rebase-Engine im Kit, Oberflächen in RepoTailor.** `GitAction` ist der Typ des Kits; Probelauf, Prognose und Undo arbeiten im Kit auf ihm (Regel aus Welle 2: Git-Protokollteile ins Kit). KONZEPT („so profitiert RequestTailor von SSH, Rebase und LFS mit“) und IMPLEMENTIERUNG („Rebase-Plan als `GitAction`“) tragen das. Die Lizenzgrenze nennt nur die *Oberflächen* für Rebase: Editor, Fortschritt und Drag-and-drop baut RepoTailor. RequestTailor Free bekommt damit eine Aktion ohne Oberfläche; ob es sie anbietet, entscheidet RequestTailor.
2. **Gestoppter Rebase im Format von Git.** Hält ein Schritt an (Konflikt, `edit`, `reword` ohne Nachricht), schreibt das Kit `.git/rebase-merge/` wie `git rebase -i`. `git status` zeigt „interactive rebase in progress“, `git rebase --continue/--abort` übernehmen, und RepoTailor setzt einen von `git rebase` begonnenen Rebase fort (Prinzip 1).
3. **Force-Push heißt `--force-with-lease=<ref>:<erwartet>` plus `--force-if-includes`.** Der erwartete Wert ist der, den der Nutzer im Plan gesehen hat, nicht der Tracking-Ref zum Zeitpunkt des Push (der Hintergrund-Fetch bewegt ihn still). Ein Force-Push ohne Lease existiert im Code nicht. Produkt-Opt-in `Repo::with_force_push`, Muster `with_push_undo`.
4. **Geschützte Branches** stehen in `.git/repotailor/config`: `[protected] branch = <muster>` (mehrfach, ersetzt dann die Vorgabe `main`, `master`, `release/*`), `[protected] none = true` hebt alles auf. Lesbar mit `git config -f .git/repotailor/config --get-all protected.branch`. Das Kit bekommt die Muster über `Repo::with_protected`. `.repotailor.yml` (Welle 4, D) legt Team-Regeln darüber.
5. **Stapel-Metadaten** in `.git/repotailor/config`: `[stack "<branch>"] parent = <branch>` und `base = <id>` (Spitze des Elternteils beim letzten Nachziehen; die Commits danach gehören dem Kind). Kein Ref, keine Datenbank, keine Netzübertragung. Was eine Operation an den Metadaten ändert (gelöschter Branch, Nachziehen), hält `undo::record` je Operation in `.git/repotailor/stacks/<schnappschuss>.json`; Undo setzt die Einträge zurück, die noch so stehen, wie die Operation sie hinterließ, und das Redo (Undo des Undo) wieder vor. Git-Flow liest und schreibt dagegen die Schlüssel von git-flow AVH in `.git/config` (`gitflow.branch.master`, `gitflow.branch.develop`, `gitflow.prefix.*`), damit `git flow` auf der Kommandozeile dasselbe sieht; das Kit-Journal hält `.git/config` für das Undo.
6. **Submodule, Sparse Checkout, Worktrees, LFS, Hooks und weitere Hosts liegen in diesem Repo** (Lizenzgrenze, entschieden 26.11.2026). Das Kit bekommt nur allgemeine Nähte: `GitAction`-Varianten (A, B), einen Inhaltsfilter (`ContentFilter`, E), die Kennungen der Hosts (H), den Plugin-Host (G). Was Git selbst als Datei festlegt, schreibt RepoTailor in Gits Format: `.git/modules/`, `.git/worktrees/`, `.git/info/sparse-checkout`, `.gitattributes`, `.git/lfs/objects/`.
7. **Plugins nur als WASM** über `tk-plugin-host` (wasmi, wie RequestTailor). Auch der tree-sitter-Diff ist ein Plugin (Prinzip 7, Leitplanke „Plugins“): Laufzeit und Grammatiken werden nach `wasm32-unknown-unknown` übersetzt (C-Teil mit clang für wasm32, nur beim Bau des Plugins). Die Leitplanke „kein wasm32“ gilt für Produkt-Artefakte, nicht für Plugins. Die mitgelieferten Plugins `structure` und `lockfile` sind standardmäßig an.
8. **LFS als eigener Client** der Batch-API über `tk-net` (gleicher HTTP-Stack, gleiche Zugangsdaten wie HTTPS-Git; über SSH mit `git-lfs-authenticate` über `rpt-ssh`). Kein `git-lfs` zur Laufzeit. Kandidat zum Wiederverwenden höchstens `git-lfs-pointer` (MIT, reine Zeigerformat-Logik); `git-lfs-api`/`-transfer`/`-creds` scheiden aus (eigener `reqwest`/`tokio`-Stack, Zugangsdaten über `git credential`, also Pflicht-`git`).
9. **Hooks** laufen als Prozesse mit sichtbarer Ausgabe an genau den Stellen, an denen `git` sie ausführt (Vergleichstest). Unter Windows braucht ein Hook-Skript `sh`: gesucht wird das `sh.exe` von Git for Windows, dann `PATH`; fehlt es, sagt die App das beim Öffnen des Repositorys in einfachen Worten und nennt die betroffenen Hooks.

## Stränge

Jeder Strang ist ein eigener Branch (und Worktree). Er fasst nur die Pfade unter „Dateien“ an; die gemeinsamen Dateien (Befehlslisten in `build.rs`, `lib.rs`, Capability, `backend.ts` beider Seiten, `WRITE_COMMANDS`, Vertrag, `types.ts`, `mock.ts`, `extensions/index.ts`, `settings/pages.ts`, `scripts/perf/run.mjs`, die Nähte in `sync.rs` und `git.rs`) setzt der Schnittstellen-Commit einmal vollständig. Kit-Teile je Strang in einer **neuen** Kit-Datei, außer wo die Tabelle eine bestehende nennt.

| Strang | Repo, Branch | Inhalt | Dateien (nur diese) | Abhängig von |
| --- | --- | --- | --- | --- |
| A Rebase | tailor-kit `w3/rebase`; repotailor `wave3/a-rebase` | Kit: Engine in `tk-git/src/rebase.rs` (Picks im Speicher, Autosquash, Leere Schritte auslassen, `.git/rebase-merge/` schreiben und lesen, `Repo::rebase_state`, Continue, Skip, Abort eines Rebase), Probelauf des Rebase (Arm in `dry_run.rs`), `PullRebase`; Erweiterungspunkt `graphDrops` in `packages/git-ui` (Ablage auf Commit oder Branch im Graph). RepoTailor: `RebaseService` (Todo für den Editor, Vorschau, Start, Fortschritt, Continue/Skip/Abort, Pull mit Rebase, `pull.rebase`/`branch.<name>.rebase` über die Naht `rebase::pull_mode`), interaktiver Editor (Reihenfolge per Drag-and-drop und Tastatur, Squash, Fixup, Reword, Edit, Drop, Autosquash), Fortschrittsleiste, Drag-and-drop im Graph (Commit auf Branch = Cherry-pick, Branch auf Branch = Merge oder Rebase, Commits umsortieren = interaktiver Rebase), Vergleichstest gegen echtes `git` | Kit: `crates/tk-git/src/rebase.rs`, `crates/tk-git/src/dry_run.rs` (nur Rebase-Arme), `crates/tk-git/tests/rebase.rs`, `packages/git-ui/src/extensions.ts` (nur `graphDrops`), `packages/git-ui/src/graph/**`. RepoTailor: `crates/rpt-app/src/rebase.rs`, `crates/rpt-app/tests/{rebase,rebase_compare}.rs`, `crates/rpt-app/examples/perf_rebase.rs`, `apps/desktop/src-tauri/src/rebase.rs`, `apps/desktop/src/wave3/rebase.ts`, `apps/ui/src/commands/mock/rebase.ts`, `apps/ui/src/rebase/**`, `apps/ui/src/extensions/rebase.ts`, `scripts/perf/rebase.mjs`, `apps/dev/e2e/rebase.spec.ts` | **Kit-Schnittstelle `w3/interfaces` getaggt** (alle Stränge) |
| B Force-with-lease | tailor-kit `w3/force-push`; repotailor `wave3/b-lease` | Kit: `GitAction::ForcePush` (Lease gegen `expect`, `force-if-includes`, Backup-Ref der überschriebenen Remote-Spitze `refs/repotailor/backup/<unix>/remote-<remote>-<branch>`, Undo mit Lease), Sperre geschützter Branches für `ForcePush` (und die Prüffunktion, die A für `Rebase` nutzt). RepoTailor: `ProtectedBranches` (Datei und Seite in den Einstellungen), Plan „Force push with lease…“ mit den Commits, die auf dem Remote verschwinden, Angebot nach abgelehntem Push wegen eigener Umschreibung | Kit: `crates/tk-git/src/force_push.rs`, `crates/tk-git/tests/force_push.rs`. RepoTailor: `crates/rpt-app/src/lease.rs`, in `crates/rpt-app/src/sync.rs` nur `is_protected`, `protected_push_refusal`, `protected_undo_allowed`, `crates/rpt-app/tests/lease.rs`, `apps/desktop/src-tauri/src/lease.rs`, `apps/desktop/src/wave3/lease.ts`, `apps/ui/src/commands/mock/lease.ts`, `apps/ui/src/lease/**`, `apps/ui/src/extensions/lease.ts`, `apps/ui/src/settings/protected.ts`, `apps/dev/e2e/lease.spec.ts` | Kit-Schnittstelle |
| C Gestapelte Branches und Git-Flow | repotailor `wave3/c-stacks` | Stapel-Metadaten (Entscheidung 5), Stapel-Ansicht (unten nach oben, „muss nachgezogen werden“, PR-Zustand), Branch auf dem Stapel anlegen, Nachziehen nach Änderung unten (`rebase --onto <eltern> <base> <branch>` für jeden Branch darüber, **eine** Operation, Probelauf), Stapel pushen (Force-with-lease je Branch), PR-Kette (fehlende PRs mit Ziel = Elternteil). Git-Flow: Konfiguration wie git-flow AVH, `init`, `start`/`finish` für feature, release, hotfix (je eine Operation) | `crates/rpt-app/src/{stacks,flow}.rs`, `crates/rpt-app/tests/{stacks,flow}.rs`, `apps/desktop/src-tauri/src/stacks.rs`, `apps/desktop/src/wave3/stacks.ts`, `apps/ui/src/commands/mock/stacks.ts`, `apps/ui/src/stacks/**`, `apps/ui/src/extensions/stacks.ts`, `apps/dev/e2e/stacks.spec.ts` | Nachziehen: Kit-Engine von A (bis dahin Attrappe im Test); Stapel pushen: B |
| D Submodule, Sparse Checkout, Worktrees | repotailor `wave3/d-submodules` | Submodule anzeigen (Zustand wie `git submodule status --recursive`), initialisieren und aktualisieren (rekursiv, Klon nach `.git/modules/<name>` mit den Zugangsdaten des Profils), hinzufügen und entfernen, als eigenen Tab öffnen, Zeiger committen; Sparse Checkout (Cone-Muster setzen und zeigen, wie `git sparse-checkout set --cone`); Worktrees anlegen und entfernen (Entfernen mit Schnappschuss seiner Änderungen vorher). Abschnitt „Submodules“ der Seitenleiste | `crates/rpt-app/src/submodules.rs` (dazu `crates/rpt-app/src/submodules/**`), `crates/rpt-app/tests/{submodules,sparse,worktrees}.rs`, `apps/desktop/src-tauri/src/submodules.rs`, `apps/desktop/src/wave3/submodules.ts`, `apps/ui/src/commands/mock/submodules.ts`, `apps/ui/src/submodules/**`, `apps/ui/src/extensions/submodules.ts`, `apps/ui/src/shell/Sidebar.svelte` (nur der Abschnitt), `apps/dev/e2e/submodules.spec.ts` | – (`gix` ist schon Abhängigkeit von `rpt-app`) |
| E LFS | tailor-kit `w3/content-filter`; repotailor `wave3/e-lfs` | Kit: Naht `tk_git_types::filter::ContentFilter` (`smudge`/`clean` je Attribut `filter=<name>`), angewandt beim Auschecken, Commit, Lesen von Blobs, Status und Schnappschuss; ohne Filter unverändert. RepoTailor: Zeigerformat (Spezifikation v1), Batch-API (Download, Upload, Fortschritt), Objekte in `.git/lfs/objects/`, Smudge bei Checkout/Switch/Clone/Pull, Clean beim Commit, Upload vor dem Push (Naht `lfs::before_push`), `track`/`untrack` in `.gitattributes`, LFS-Ansicht und Fortschritt in der Statuszeile | Kit: `crates/tk-git-types/src/filter.rs`, `crates/tk-git/src/filter.rs` und die Aufrufe in `worktree.rs`, `commit_action.rs`, `blob.rs`, `status.rs`, `state.rs`. RepoTailor: `crates/rpt-app/src/lfs.rs` (dazu `crates/rpt-app/src/lfs/**`), in `crates/rpt-app/src/git.rs` nur die Zeile `.with_content_filter(…)` in `open`, `crates/rpt-app/tests/lfs.rs` (dazu `tests/lfs_support/**`), `apps/desktop/src-tauri/src/lfs.rs`, `apps/desktop/src/wave3/lfs.ts`, `apps/ui/src/commands/mock/lfs.ts`, `apps/ui/src/lfs/**`, `apps/ui/src/extensions/lfs.ts`, `apps/dev/e2e/lfs.spec.ts` | Kit `w3/content-filter` zuerst (klein, Tag) |
| F Hooks und externe Werkzeuge | repotailor `wave3/f-hooks` | Hooks (`core.hooksPath`, Reihenfolge, Argumente, stdin und Umgebung wie `git`; abbrechende Hooks halten die Aktion an, bevor etwas geändert ist; `commit-msg` darf die Nachricht ändern), Ausgabe live in einem Bereich (Ereignis `hooks://output`, `HookOutput`), letzte Läufe, Abbrechen, „Hooks einmal überspringen“ (wie `--no-verify`), Shell-Prüfung unter Windows. Externe Diff- und Merge-Werkzeuge aus `diff.tool`/`merge.tool` (Ergebnis des Merge-Werkzeugs als Operation), „In Terminal/Finder/Explorer/Editor öffnen“ | `crates/rpt-app/src/hooks.rs` (dazu `crates/rpt-app/src/hooks/**`), `crates/rpt-app/tests/{hooks,tools}.rs`, `apps/desktop/src-tauri/src/hooks.rs`, `apps/desktop/src/wave3/hooks.ts`, `apps/ui/src/commands/mock/hooks.ts`, `apps/ui/src/hooks/**`, `apps/ui/src/extensions/hooks.ts`, `apps/ui/src/settings/hooks.ts`, `apps/dev/e2e/hooks.spec.ts` | – |
| G Struktur-Diff und Plugins | tailor-kit `w3/plugin-host` und `w3/large-diff`; repotailor `wave3/g-structure`; RequestTailor später (eigener Schritt, siehe unten) | Kit: neues Crate `tk-plugin-host` (allgemeiner Teil von `rt-plugin`: wasmi-Laufzeit, Fuel, Speichergrenze, ABI mit vom Produkt gewählten Namen von Section und Exporten, Host-Aufrufe über einen Trait, Rechte für Netz-Hosts, Plugin-Ordner mit mitgeliefert/installiert/an); virtualisierte Diff-Ansicht für 10-MB-Dateien. RepoTailor: Plugin-API v1 mit den Beiträgen `differ` und `merger`, `FileMerger` aus den Merger-Plugins (Naht `plugins::file_merger` in `git::open`), Plugins `structure` (JSON, YAML, XML, CSV, TOML als Struktur; tree-sitter-Diff; „Formatierung ignorieren“; verschobener Code) und `lockfile` (package-lock, yarn.lock, pnpm-lock, Cargo.lock), Umschalter „Lines / Structure“, Seite „Plugins“ | Kit: `crates/tk-plugin-host/**`, `packages/git-ui/src/viewers/TextDiff.svelte`, `packages/git-ui/src/diff/**`. RepoTailor: `crates/rpt-app/src/plugins.rs`, `crates/rpt-plugins/**`, `crates/rpt-plugin-sdk/**`, `plugins/{structure,lockfile}/**`, `crates/rpt-app/tests/plugins.rs`, `apps/desktop/src-tauri/src/plugins.rs` (und die Zeile `rpt_plugins::install(…)` in dessen `setup`), `apps/desktop/src/wave3/plugins.ts`, `apps/ui/src/commands/mock/plugins.ts`, `apps/ui/src/structure/**`, `apps/ui/src/extensions/structure.ts`, `apps/ui/src/settings/plugins.ts`, `scripts/perf/large-diff.mjs`, `apps/dev/e2e-perf/large-diff.measure.ts`, `apps/dev/e2e/structure.spec.ts`; `Cargo.toml` (Mitglied), `deny.toml` nur wenn eine Lizenz fehlt (Entscheidung des Projektverantwortlichen) | Kit `w3/plugin-host` zuerst |
| H Weitere Hosts | tailor-kit `w3/review-kinds`; repotailor `wave3/h-hosts` | Kit: `ReviewKind::{Bitbucket, Azure, Gitea}` (nur Kennungen), Erkennung aus Remote-URLs (`bitbucket.org`, `dev.azure.com`, `ssh.dev.azure.com:v3/…`, `*.visualstudio.com`, `codeberg.org`, eigene Hosts), TypeScript-Union; `provider` antwortet für die neuen Arten mit einem Hinweis. RepoTailor: Crate `rpt-hosts` mit `ReviewProvider` für Bitbucket (Cloud und Data Center), Azure DevOps (Services und Server), Gitea/Forgejo; Hostliste der Nutzer (`<config>/hosts.json`), Seite „Hosts“; die Review-Befehle wählen den Provider über die Naht `hosts::provider` | Kit: `crates/tk-review/src/{lib,detect}.rs` (nur Kennungen und Erkennung), `packages/git-ui/src/types.ts` (nur `ReviewKind`). RepoTailor: `crates/rpt-hosts/**`, `crates/rpt-app/src/hosts.rs`, `crates/rpt-app/tests/hosts.rs`, `apps/desktop/src-tauri/src/hosts.rs`, `apps/desktop/src/wave3/hosts.ts`, `apps/ui/src/commands/mock/hosts.ts`, `apps/ui/src/extensions/hosts.ts`, `apps/ui/src/settings/hosts.ts`, `apps/dev/e2e/hosts.spec.ts`; `Cargo.toml` (Mitglied) | Kit `w3/review-kinds` zuerst |

**Nähte (gesetzt im Schnittstellen-Commit):** `crates/rpt-app/src/sync.rs`: vor jedem Kit-Schritt eines `Writer` (`apply_unhooked`, `push`) läuft `Writer::before_kit` (`rescue::check_push` und `lfs::before_push` für Push und Publish, danach `hooks::before_action`, das die Aktion ersetzen darf, etwa die von `commit-msg` geänderte Nachricht), danach `hooks::after_action`; `Writer::pull` fragt `rebase::pull_mode` (Rumpf: immer `merge`). `crates/rpt-app/src/git.rs`: `open` setzt `with_merger(plugins::file_merger())` (Rumpf: keiner). Die Review-Funktionen in `sync.rs` fragen `hosts::detect` und `hosts::provider` (Rumpf: das Kit, also GitHub und GitLab). Sonst gehört `sync.rs` in Welle 3 niemandem; B besitzt die drei Funktionen der geschützten Branches. Desktop: `hooks::setup` (Ereignis `hooks://output`, F) und `plugins::setup` (lädt die Plugins, ruft `rpt_app::plugins::install_merger`, G) stehen schon in `builder()` und tun bis zum Strang nichts.

**Reihenfolge der Kit-Merges:** zuerst `w3/interfaces` (dieser Commit, Tag `v0.3.0`, Zeiger anheben in dem Strang, der ihn zuerst braucht, oder vom Koordinator), dann in beliebiger Folge `w3/content-filter` (E), `w3/review-kinds` (H), `w3/plugin-host` (G), `w3/force-push` (B), `w3/rebase` (A), `w3/large-diff` (G); je Tag und Zeiger anheben. Wer den Zeiger auf `v0.3.0` anhebt, ergänzt die neuen `GitAction`-Varianten in RepoTailors erschöpfenden `match`-Ausdrücken (falls einer bricht).

**RequestTailor (eigener Schritt, Freigabe des Projektverantwortlichen):** `tk-plugin-host` entsteht im Kit aus dem allgemeinen Teil von `rt-plugin/src/host/{runtime,manifest,permissions,dir}.rs` (Dateien behalten die Zeile „The RequestTailor Authors“). RequestTailor stellt `rt-plugin` erst dann auf `tk-plugin-host` um, wenn es das Kit als Submodul nutzt; seine Plugin-API, das ABI (`rt_call`, Section `rt-plugin`) und die Plugins bleiben unverändert (der Host bekommt die Namen als Parameter). Der Push dorthin braucht die Freigabe des Projektverantwortlichen und ist kein Teil des Gates von Welle 3.

## Der Schnittstellen-Commit

Branch `wave3/interfaces`, dazu Kit-Branch `w3/interfaces`. Inhalt (Einzelheiten in `CLAUDE.md`, Abschnitt „Profi-Umfang“):

- **Kit `w3/interfaces`:** `tk_git_types::rebase` (`GitRebaseStep`, `GitRebaseStepKind`, `GitRebasePlanStep`, `GitRebasePreview`, `GitRebaseStop`, `GitRebaseState`), `GitAction::{Rebase, RebaseContinue, RebaseSkip, PullRebase, ForcePush}`, `GitBlockReason::Protected`, `GitPlan::rebase`, `Repo::{with_force_push, with_protected, rebase_state}`; die neuen Aktionen planen blockiert `unsupported` („RepoTailor wave 3, strand A/B“). TypeScript in `packages/git-ui/src/types.ts`, Titel der Assistenten in `wizards/open.ts`. Kit-Commit `4de2ac0` auf `w3/interfaces` (von `origin/main` `fb43bd6`).
- **`rpt-app`:** Module `rebase` (A), `lease` (B), `stacks` und `flow` (C), `submodules` (D), `lfs` (E), `hooks` (F), `plugins` (G), `hosts` (H): Typen, je ein Service-Trait, Rümpfe der Funktionen, die die Desktop-Befehle rufen (`AppError::coming(3, "X", …)`), Konstanten der Dateien und Schlüssel (getestet). Nähte in `sync.rs` und `git.rs` (oben). Alle neuen Befehle in `WRITE_COMMANDS` oder `READ_ONLY`.
- **Vertrag:** Fixtures aller neuen Typen in `contract.generated.ts`.
- **Desktop:** je Strang `apps/desktop/src-tauri/src/<strang>.rs`, alle Befehle dreifach registriert und in `WAVE3_COMMANDS`; jeder antwortet `unsupported` mit „wave 3, strand X“. TypeScript-Seite `apps/desktop/src/wave3/<strang>.ts`.
- **UI:** `Backend` bekommt `rebase`, `lease`, `stacks`, `submodules`, `lfs`, `hooks`, `plugins`, `hosts`; Mock-Rümpfe `apps/ui/src/commands/mock/<strang>.ts` (Lesen leer oder aus dem Mock-Git, Rechnen und Schreiben `unsupported`); `wave3Extensions` (je Strang eine Datei, Rumpf `null`); Einstellungsseiten `protected`, `hooks`, `plugins`, `hosts` (Rumpf `null`).
- **Messung:** `scripts/perf/run.mjs` kennt die Teile `rebase` und `large-diff`; ihre Skripte melden „pending“, bis A und G sie bauen. Die Startwerte `rebase_100` (unter 2 s) und `large_diff_frame` (p95 höchstens 20 ms) bleiben; vor A und G gibt es nichts zu messen.
- **Abnahme-Gerüste:** `crates/rpt-app/tests/wave3_gate.rs` und `apps/dev/e2e/wave3-gate.spec.ts`, übersprungen, benannt nach den Punkten unten.
- **`docs/UMSTEIGER-CHECKLISTE.md`:** die Abnahmeliste aus Sicht eines Umsteigers.

### Undo-Klassen der neuen Befehle

Regel (Welle 2, Invariante 1, ausdrücklich für Welle 3): was Refs, Index, Arbeitsdateien, `.git/config`, `.gitattributes`, Submodule oder Worktrees ändert, läuft über `rpt_app::undo::record` und hat Klasse `Log`. App-eigene Einstellungen (Hosts, Plugins an/aus, geschützte Branches, Stapel-Zuordnung) haben `Inverse`, Löschen mit Kopie `Trash`, was nur auf dem Git-Host lebt (`stacks_pull_requests`) `Remote`. Lesen, Probeläufe und Vorschauen stehen in `READ_ONLY`.

| Strang | Lesen und Probelauf (`READ_ONLY`) | Schreiben (Klasse) |
| --- | --- | --- |
| A | `rebase_todo`, `rebase_preview` (Probelauf, `DryRun`, übernehmen mit `dryrun_accept`), `rebase_progress` | `rebase_start`, `rebase_continue`, `rebase_skip`, `rebase_abort`, `rebase_pull` (`Log`) |
| B | `lease_protected`, `lease_plan` | `lease_set_protected` (`Inverse`), `lease_push` (`Log`) |
| C | `stacks_list`, `stacks_restack_plan` (`DryRun`), `flow_config` | `stacks_track`, `stacks_untrack` (`Inverse`); `stacks_create`, `stacks_restack`, `stacks_push`, `flow_init`, `flow_start`, `flow_finish` (`Log`); `stacks_pull_requests` (`Remote`) |
| D | `submodules_list`, `sparse_get` | `submodules_update`, `submodules_add`, `submodules_remove`, `submodules_commit` (Schnittstellenänderung von Strang D: Zeiger committen), `sparse_set` (`Log`; `git rm` lässt `.git/modules/<name>` stehen, das Undo setzt Index, `.gitmodules` und Arbeitsbaum zurück); `worktrees_remove` (`Trash`, Schnappschuss seiner Änderungen vorher); `worktrees_add` (`Inverse`) |
| E | `lfs_status`, `lfs_progress` | `lfs_pull`, `lfs_track`, `lfs_untrack` (`Log`) |
| F | `hooks_environment`, `hooks_list`, `hooks_runs`, `hooks_cancel` (beendet nur den Prozess), `tools_list`, `tools_diff`, `tools_open` | `hooks_skip_next` (`Inverse`, nur im Speicher), `tools_merge` (`Log`) |
| G | `plugins_list`, `structure_differs`, `structure_diff` | `plugins_set_enabled` (`Inverse`), `plugins_install` (`Inverse`; ohne Pfad die Dateiauswahl der Hülle auf der Rust-Seite), `plugins_remove` (`Trash`) |
| H | `hosts_list`, `hosts_detect` | `hosts_save`, `hosts_remove` (`Inverse`) |

## Abnahme

### Strang A – Rebase

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| A-1 | Kit: `Rebase` plant ohne Änderung an `.git` (byte-gleich): aufgelöstes Todo, Schritte mit Ergebnis-Ids und Konflikten im Speicher, `stops_at`; blockiert `published` ohne `allow_published`, `protected` auf geschützten Branches, `local-changes`, `in-progress` | `cargo test -p tk-git rebase` im Kit | ☑ |
| A-2 | **Vergleich (Gate):** 100 zufällig erzeugte Historien (Generator mit festem Startwert: 1–40 Commits, Umbenennungen, Löschungen, Binärdateien, Ausführbar-Bit, leere Commits, schon übernommene Commits, Merges im Ziel) mit zufälligen Todos (pick, reword, squash, fixup, drop, Umsortieren, Autosquash) gegen echtes `git rebase -i` (`GIT_SEQUENCE_EDITOR` schreibt dasselbe Todo, `GIT_EDITOR` dieselben Nachrichten, feste Zeitstempel): gleiche Bäume und Nachrichten je Commit, gleiche Autoren, gleicher Tipp; hält `git` an einem Konflikt an, hält RepoTailor am selben Schritt mit denselben Konfliktdateien an | `cargo test -p rpt-app --test rebase_compare` | ☑ |
| A-3 | Unverändert übernommene Commits auf gleichem Elternteil behalten ihre Id (wie `git rebase` ohne `--force-rebase`); der Backup-Ref hält den alten Tipp | `cargo test -p rpt-app --test rebase_compare` | ☑ |
| A-4 | Anhalten und Fortsetzen in beide Richtungen: ein in RepoTailor angehaltener Rebase (Konflikt, `edit`, `reword` ohne Nachricht) zeigt in `git status` „interactive rebase in progress“ und wird von `git rebase --continue` und `--abort` zu Ende gebracht; ein mit `git rebase -i` begonnener wird von RepoTailors Continue, Skip und Abort zu Ende gebracht; das Ergebnis gleicht dem reinen `git`-Lauf | `cargo test -p rpt-app --test rebase` (mit echtem `git`) | ☑ |
| A-5 | Jeder Befehl ist eine Operation (`undo::record`, Schnappschuss davor); Undo eines abgeschlossenen Rebase ergibt den Stand davor nach Invariante 2 von Welle 2; Undo eines Continue ergibt den angehaltenen Stand; Abort ergibt den Stand vor dem Start | `cargo test -p rpt-app --test rebase` | ☑ |
| A-6 | Probelauf: `rebase_preview` zeigt Ergebnisgraph, Dateien, Konflikte und `exact`; `.git` und Arbeitsbaum bleiben byte-gleich; `dryrun_accept` ergibt dieselben Commit-Ids | `cargo test -p rpt-app --test rebase` | ☑ |
| A-7 | Pull mit Rebase: `rebase_pull` und `git_pull` bei `pull.rebase=true` oder `branch.<name>.rebase=true` (sonst Merge) ergeben dasselbe wie `git pull --rebase` gegen ein lokales Remote | `cargo test -p rpt-app --test rebase` | ☑ |
| A-8 | Budget `rebase_100` (100 Commits ohne Konflikt, mit Backup-Ref) unter 2 s, `pending` entfernt | `node scripts/perf/run.mjs --only rebase`, `check-perf-budgets.mjs --require-all` | ☑ |
| A-9 | Oberfläche: interaktiver Editor (Umsortieren per Maus und Tastatur, Squash, Fixup, Reword, Edit, Drop, Autosquash, Vorschau vor dem Start), Fortschrittsleiste mit Continue, Skip, Abort, Drag-and-drop im Graph (Commit auf Branch: Cherry-pick; Branch auf Branch: Merge oder Rebase; Commit in der eigenen Linie verschieben: interaktiver Rebase), jeweils erst Plan, dann Ausführen, dann ⌘/Strg+Z | Playwright `rebase.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |

Stand Strang A (27.11.2026): Kit `v0.3.7`. A-2 zählt eine Eigenheit von `git` nicht als Abweichung: fällt das letzte `fixup` einer Squash-Kette als leer weg (`--empty=drop`), committet `git` (2.39) seine unbearbeitete Arbeitsnachricht samt Kommentarzeilen; RepoTailor gibt die Nachricht der Kette, verglichen werden dort Baum, Autor und Datum. Hooks wie `git rebase` (`pre-rebase`, `post-checkout`, `post-rewrite rebase`, Vergleich mit Marker-Hooks in `tests/rebase.rs`); bewusst nicht: `prepare-commit-msg` und `post-commit` je abgespieltem Commit und `post-rewrite amend` in Squash-Ketten (das Kit spielt im Speicher ab, die Zwischen-Commits gibt es nicht). Nicht gebaut: `--rebase-merges`, `exec`/`break`/`label`/`reset`/`merge`/`update-ref` im Todo, Fork-Point beim Pull (Merge-Basis), Patch-Id-Vergleich vor dem Abspielen (solche Commits werden leer und fallen weg), `git rebase <upstream> <branch>` checkt einen anderen Branch nicht aus (bewegt nur seinen Ref, für das Nachziehen von Strang C).

### Strang B – Force-with-lease

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| B-1 | Kit: `ForcePush` setzt den Remote-Branch nur, solange er auf `expect` steht; in den Fällen „unverändert“, „inzwischen bewegt“, „gelöscht“, „neu“ dieselbe Annahme oder Ablehnung wie `git push --force-with-lease=<ref>:<expect>` gegen ein lokales Bare-Remote; abgelehnt bleibt das Remote unverändert | `cargo test -p tk-git force_push` im Kit (Vergleich mit echtem `git`) | ☑ |
| B-2 | `force-if-includes`: hat der Tracking-Ref (Hintergrund-Fetch) Commits, die lokal nie übernommen wurden, wird abgelehnt mit „jemand hat inzwischen gepusht“, wie `git push --force-with-lease --force-if-includes` | `cargo test -p tk-git force_push` im Kit | ☑ |
| B-3 | Backup-Ref der überschriebenen Remote-Spitze; Undo setzt das Remote mit Lease gegen den gepushten Wert zurück, abgelehnt sobald jemand darauf gepusht hat; auf geschützten Branches gilt `repotailor.undoProtectedPush` wie in Welle 1 | `cargo test -p rpt-app --test lease` (lokales Remote) | ☑ |
| B-4 | Geschützte Branches nach Entscheidung 4: Vorgabe, eigene Muster, `none`; Force-Push dort und Rebase ihrer veröffentlichten Commits blockiert `protected`; ohne `with_force_push` plant `ForcePush` blockiert | `cargo test -p rpt-app --test lease`, `cargo test -p tk-git force_push` | ☑ |
| B-5 | Kein Code-Pfad pusht ohne Lease (Test über alle Push-Wege des `Writer` und des Kits: jede Remote-Aktualisierung, die keinen Fast-forward darstellt, trägt einen erwarteten Wert) | `cargo test -p rpt-app --test lease` | ☑ |
| B-6 | Oberfläche: nach einem Rebase eines veröffentlichten Branches bietet der abgelehnte Push „Force push with lease…“ mit Plan (Commits, die auf dem Remote verschwinden, erwarteter Wert, Backup); Einstellungsseite „Protected branches“ | Playwright `lease.spec.ts` auf dem Mock, Vorführung | ☑ (Mock; Vorführung offen) |

### Strang C – Gestapelte Branches und Git-Flow

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| C-1 | Metadaten nach Entscheidung 5, lesbar mit `git config -f .git/repotailor/config --get-regexp '^stack\.'`; Umbenennen und Löschen eines Branches halten sie stimmig (Kinder eines gelöschten hängen am Großelternteil); nichts davon in `.git/config` oder im Netz | `cargo test -p rpt-app --test stacks` | ☑ |
| C-2 | Nachziehen: nach Amend, Commit oder Rebase unten zieht `stacks_restack` jeden Branch darüber nach (`rebase --onto <eltern> <base> <branch>`); Bäume und Nachrichten gleich dem Ergebnis von echtem `git rebase --onto` je Branch; **eine** Operation, Undo stellt alle Branches nach Invariante 2 zurück; Probelauf zeigt alle | `cargo test -p rpt-app --test stacks` (Vergleich mit echtem `git`) | ☑ |
| C-3 | Stapel pushen: Force-with-lease je Branch von unten nach oben; die erste Ablehnung hält an, nichts danach wird gesendet | `cargo test -p rpt-app --test stacks` (lokales Remote) | ☑ |
| C-4 | PR-Kette: fehlende PRs werden mit Ziel = Elternteil angelegt (GitHub gegen lokalen Stub, die Hosts aus H), die Beschreibung nennt die Kette | `cargo test -p rpt-app --test stacks` | ☑ |
| C-5 | Git-Flow: `flow_init` schreibt die Schlüssel von git-flow AVH; `start`/`finish` für feature, release, hotfix ergeben dieselben Refs, Tags und Bäume wie die Befehlsfolge von git-flow AVH mit echtem `git` (`merge --no-ff`, Tag, Branch löschen); je eine Operation mit Undo | `cargo test -p rpt-app --test flow` | ☑ |
| C-6 | Oberfläche: Stapel-Ansicht (unten nach oben, voraus/zurück, „muss nachgezogen werden“, PR-Zustand), Branch auf dem Stapel anlegen, Nachziehen mit Probelauf, Stapel pushen, PR-Kette; Git-Flow im Branch-Menü | Playwright `stacks.spec.ts` auf dem Mock, Vorführung | ◐ (Mock; Vorführung offen) |

### Strang D – Submodule, Sparse Checkout, Worktrees

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| D-1 | Liste: Name, Pfad, URL, eingetragener und ausgecheckter Commit, Zustand (nicht initialisiert, aktuell, anderer Commit, geändert) gleich `git submodule status --recursive` und `git status` (auch verschachtelt) | `cargo test -p rpt-app --test submodules` | ☑ |
| D-2 | Initialisieren und Aktualisieren (rekursiv, HTTPS und SSH mit den Zugangsdaten des Profils): `HEAD`, Dateien und `.git/modules/<name>` wie nach `git submodule update --init --recursive`; lokale Änderungen in einem Submodul blockieren; eine Operation, Undo stellt jedes Submodul zurück | `cargo test -p rpt-app --test submodules` (lokale Remotes) | ☑ |
| D-3 | Hinzufügen (`.gitmodules`, Gitlink, `.git/modules`) und Entfernen (Kopie vorher) gleich `git submodule add` und `git rm` samt `git submodule deinit` | `cargo test -p rpt-app --test submodules` | ☑ |
| D-4 | Submodul als eigener Tab: Status, Graph, Commit wie in jedem Repository; das übergeordnete zeigt „neue Commits“ und committet den Zeiger | `cargo test -p rpt-app --test submodules`, Playwright `submodules.spec.ts` | ☑ |
| D-5 | Sparse Checkout: Cone-Muster zeigen und setzen; `.git/info/sparse-checkout`, `core.sparseCheckout`, `core.sparseCheckoutCone` und Arbeitsbaum wie nach `git sparse-checkout set --cone`; `git status` gleich; lokale Änderungen in entfernten Ordnern blockieren; Undo stellt Dateien und Konfiguration zurück | `cargo test -p rpt-app --test sparse` | ☑ |
| D-6 | Worktrees anlegen (neuer oder vorhandener Branch) und entfernen (Schnappschuss der Änderungen vorher): `.git/worktrees/<name>` wie `git worktree add/remove`, der neue öffnet als Tab | `cargo test -p rpt-app --test worktrees` | ☑ |

### Strang E – LFS

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| E-1 | Kit: `ContentFilter` wird nach `.gitattributes` (`filter=<name>`) beim Auschecken, Commit, Lesen von Blobs, Status und Schnappschuss angewandt; ohne Filter ist alles byte-gleich wie vorher | `cargo test -p tk-git content_filter` im Kit | ☑ |
| E-2 | Zeiger nach Spezifikation v1 byte-gleich lesen und schreiben (Testdaten aus der Spezifikation); Objekte unter `.git/lfs/objects/<aa>/<bb>/<oid>`, SHA-256 geprüft | `cargo test -p rpt-app --test lfs` | ☑ |
| E-3 | Batch-API gegen einen lokalen LFS-Stub: Download und Upload (HTTPS mit den gespeicherten Zugangsdaten, SSH über `git-lfs-authenticate`), Fortschritt, abgebrochener Download hinterlässt kein halbes Objekt | `cargo test -p rpt-app --test lfs` | ☑ |
| E-4 | Checkout, Switch, Clone und Pull zeigen echte Dateien (fehlende werden geladen); ohne Netz bleibt der Zeiger mit Hinweis, nie eine kaputte Datei; Commit legt den Zeiger ab; Push lädt fehlende Objekte vorher hoch und bricht ab, wenn das scheitert | `cargo test -p rpt-app --test lfs` | ☑ |
| E-5 | Ein mit echtem `git lfs` angelegtes Repository (Fixture) checkt byte-gleich aus; `git lfs` wird zur Laufzeit nicht gebraucht; Schnappschüsse der Zeitmaschine halten LFS-Dateien als Zeiger, deren Objekte bleiben | `cargo test -p rpt-app --test lfs` | ☑ |
| E-6 | `track`/`untrack` ändern `.gitattributes` wie `git lfs track` (Operation, Undo); LFS-Ansicht (Dateien, fehlende Objekte, „Download“) und Fortschritt in der Statuszeile | `cargo test -p rpt-app --test lfs`, Playwright `lfs.spec.ts` | ☑ |

### Strang F – Hooks und externe Werkzeuge

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| F-1 | Dieselben Hooks in derselben Reihenfolge mit denselben Argumenten, stdin und Umgebung (`GIT_INDEX_FILE` u. a.) wie echtes `git` bei Commit, Amend, Merge, Pull, Switch, Push, Rebase (`pre-rebase`, `post-rewrite`) — Marker-Hooks schreiben ein Protokoll, beide Läufe werden verglichen | `cargo test -p rpt-app --test hooks` | ☑ |
| F-2 | `pre-commit`, `commit-msg`, `pre-push`, `pre-rebase` mit Exit-Code ungleich 0 halten die Aktion an, bevor etwas geändert ist (keine Operation); `commit-msg` darf die Nachricht ändern; Exit-Codes der `post-*`-Hooks ändern nichts | `cargo test -p rpt-app --test hooks` | ☑ |
| F-3 | `core.hooksPath` (auch relativ) wird beachtet; „Hooks einmal überspringen“ wirkt wie `--no-verify` (nur `pre-commit`, `commit-msg`, `pre-push`) | `cargo test -p rpt-app --test hooks` | ☑ |
| F-4 | Ausgabe live (stdout und stderr in Reihenfolge), letzte Läufe, Abbrechen eines hängenden Hooks; die Oberfläche bleibt bedienbar | Playwright `hooks.spec.ts` auf dem Mock, Vorführung | ☑ (Mock; Vorführung offen) |
| F-5 | Windows: `sh` von Git for Windows oder aus `PATH` wird gefunden; fehlt es, nennt die App beim Öffnen die betroffenen Hooks in einfachen Worten | `cargo test -p rpt-app --test hooks` (Suche mit Attrappe), Vorführung auf Windows | ☑ (Suche; Vorführung auf Windows offen) |
| F-6 | Externe Werkzeuge: `diff.tool`/`merge.tool` mit `difftool.<t>.cmd`/`mergetool.<t>.cmd` und die bekannten Werkzeuge starten mit `$LOCAL`, `$REMOTE`, `$BASE`, `$MERGED`; das Ergebnis des Merge-Werkzeugs ist eine Operation mit Undo; „In Terminal/Finder/Explorer/Editor öffnen“ | `cargo test -p rpt-app --test tools` (Werkzeug-Attrappe), Vorführung | ☑ (Vorführung offen) |

### Strang G – Struktur-Diff und Plugins

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| G-1 | Kit: `tk-plugin-host` (wasmi, Fuel, Speichergrenze, eine Instanz je Aufruf, Prüfung vor dem Laden, ABI-Namen vom Produkt, Host-Aufrufe über Trait, Rechte, Plugin-Ordner); die Laufzeit-Tests von `rt-plugin` (WAT-Fixtures) laufen dort | `cargo test -p tk-plugin-host` im Kit | ☑ |
| G-2 | RepoTailor-Plugin-API v1 (`crates/rpt-plugins/API.md`): Manifest in der Section `rpt-plugin`, Beiträge `differ` (Muster, `diff`) und `merger` (Muster, `merge`), in v1 kein Netz, keine Dateien, kein Speicher; Absturz, Zeitüberschreitung oder Fuel-Ende fallen auf Zeilen-Diff bzw. Zeilen-Merge zurück, mit Hinweis | `cargo test -p rpt-plugins` | ☑ |
| G-3 | Merger als `FileMerger` (Naht N1): von einem eingeschalteten Merger beanspruchte Dateien mergen bei Merge, Pull, Cherry-pick, Revert, Rebase, Radar und Probelauf über ihn; alle anderen wie bisher | `cargo test -p rpt-app --test plugins` | ☑ |
| G-4 | Plugin `structure`: JSON, YAML, XML, CSV, TOML als Struktur (Schlüssel und Zeilen hinzugefügt, entfernt, geändert, verschoben), tree-sitter-Diff für die Sprachen der Lizenzliste unten, reine Umformatierung zeigt keine Änderung, verschobener Code wird als verschoben erkannt | `cargo test` in `plugins/structure` (Fixtures) | ◐ |
| G-5 | Plugin `lockfile`: package-lock.json, yarn.lock, pnpm-lock.yaml, Cargo.lock mergen je Eintrag; Konflikt nur, wo beide Seiten dasselbe Paket verschieden ändern, dann mit Hinweis zum Neuerzeugen (`npm install`, `cargo update -w`); das Ergebnis parst | `cargo test` in `plugins/lockfile` | ☑ |
| G-6 | Oberfläche: Umschalter „Lines / Structure“ in der Diff-Ansicht, Seite „Plugins“ (Liste, an/aus, `.wasm` installieren, entfernen) | Playwright `structure.spec.ts` auf dem Mock | ☑ |
| G-7 | Budget `large_diff_frame` (Diff einer 10-MB-Datei, p95 beim Scrollen) höchstens 20 ms, `pending` entfernt | `node scripts/perf/run.mjs --only large-diff`, `check-perf-budgets.mjs --require-all` | ☑ |

### Strang H – Weitere Hosts

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| H-1 | Kit: neue `ReviewKind`, Erkennung aller URL-Formen (HTTPS, SSH, Azure `v3/` und `_git/`, eigene Hosts) nach Tabelle | `cargo test -p tk-review detect` im Kit | ☑ |
| H-2 | `rpt-hosts`: Liste, PR lesen, Kommentare, Kommentieren, Review abgeben, CI-Status, PR anlegen für Bitbucket (Cloud, Data Center), Azure DevOps (Services, Server), Gitea/Forgejo gegen aufgezeichnete HTTP-Antworten eines lokalen Stubs; Token aus dem Schlüsselbund, nie in Fehlern oder Protokollen | `cargo test -p rpt-hosts` | ☑ |
| H-3 | Hostliste (`<config>/hosts.json`, Version 1, atomar, beschädigt oder neuer wird nie überschrieben) und Seite „Hosts“; PR anlegen und Liste funktionieren mit jedem Host auf dem Mock | `cargo test -p rpt-app --test hosts`, Playwright `hosts.spec.ts` | ☑ |
| H-4 | Von Hand: je ein PR auf bitbucket.org, dev.azure.com und codeberg.org anlegen und kommentieren | Vorführung | ☐ |

### Querschnitt (Schnittstelle und Gate)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| W3-1 | Vertrag Rust ↔ TypeScript für alle neuen Typen | `cargo test -p rpt-app --test contract`, `npm run check -w apps/ui` | ☑ (Schnittstellen-Commit) |
| W3-2 | Jeder neue Befehl dreifach registriert und in `COMMANDS`; jeder schreibende mit Klasse in `WRITE_COMMANDS` | `npm test -w apps/desktop` | ☑ (Schnittstellen-Commit) |
| W3-3 | **Umsteiger-Checkliste vollständig abgehakt** (`docs/UMSTEIGER-CHECKLISTE.md`): jede Zeile verweist auf einen grünen Punkt | Durchsicht der Liste, die genannten Tests | ◐ (Stand 27.11.: alle Zeilen der Welle 3 sind ☑ oder warten nur auf die Vorführung; Zeilen, die auf Punkte der Wellen 1 und 2 verweisen, stehen dort noch auf ☐, weil deren Gate-Dokumente nicht nachgeführt sind (Profile E, Hosts GitHub/GitLab und Pull Request F-6, Undo B, Probelauf C, Wechsel ohne Stash E) |
| W3-4 | Jeder schreibende Befehl der Klasse `Log` hinterlässt genau einen Protokolleintrag mit Schnappschuss davor, sein Undo ergibt den Stand davor; jeder umschreibende hat einen Probelauf | `cargo test -p rpt-app --test wave3_gate` (läuft über `WRITE_COMMANDS`) | ◐ (`cargo test -p rpt-app --test wave3_gate`: alle 20 Befehle der Klasse `Log` je eine Operation mit Schnappschuss, Undo gibt den Stand davor, Probelauf von Rebase, Neustapeln und Force-Push ändert kein Byte. Ausnahme: `lfs_pull`, siehe „Befunde“) |
| W3-5 | Prinzip 1: Eigenes nur unter `refs/repotailor/` und `.git/repotailor/`; sonst nur Dateien in Gits eigenem Format (Entscheidung 6); `git fsck` sauber; ein Klon trägt nichts Eigenes mit | `cargo test -p rpt-app --test wave3_gate` | ☑ (`wave3_gate`: je Befehl Refs nur in den Namensräumen, neue Dateien in `.git` nur unter `repotailor/` oder in Gits und LFS-Formaten, `git fsck --strict` sauber, Remote und Klon ohne `repotailor`; Plugin- und Host-Einstellungen nur im Konfigurationsordner) |
| W3-6 | Kein Pro-Code, keine Lizenz außerhalb der Allowlist (neue Crates: Liste unten) | `cargo deny --all-features check` (auch in `plugins/*`), `npm run check:licenses`, `node scripts/check-license-headers.mjs` | ☑ (27.11.: `cargo deny --all-features check` im Workspace und in `plugins/{structure,lockfile}` ok, `npm run check:licenses` ok, Kopfprüfung 424 Dateien ok; keine neue Ausnahme) |
| W3-7 | Kein Netzverkehr außer zum Remote, seinem LFS-Endpunkt und dem Git-Host des Remotes; Plugins haben kein Netz | `ci/canary/run.sh`, `node scripts/check-network.mjs --with-repo <pfad>` | ◐ (27.11.: `ci/canary/run.sh` ok; `check-network.mjs` ohne und mit `--with-repo`: 0 Verbindungen jenseits Loopback bzw. Remote-Host, aber mit `--allow-unpainted` bei gesperrtem Bildschirm, die Oberfläche wurde nicht gezeichnet; Plugins ohne Netz: `NoHostCalls` in `rpt-plugins`, `cargo test -p rpt-plugins` lehnt ein Manifest mit Netzrecht ab, Kit-Test `a_plugin_without_a_host_import_never_reaches_the_host`; Lauf bei entsperrtem Bildschirm offen) |
| W3-8 | Budgets `rebase_100` (A-8) und `large_diff_frame` (G-7) gehalten | `node scripts/check-perf-budgets.mjs --require-all` | ☑ (27.11., macOS, Last über 150 durch andere Läufe: `rebase_100` 950 ms (max 2000), `large_diff_frame` 16,7 ms (max 20); `--require-all` meldet die übrigen Budgets als nicht gemessen, kein Fehler dieser beiden) |
| W3-9 | **Gate vorgeführt** auf macOS und Windows: RepoTailor verwaltet sein eigenes Repository einschließlich des Submoduls `kit/`: Zustand von `kit/` sehen, `kit/` als Tab öffnen, dort einen Branch anlegen, committen, zurück, neuen Zeiger committen; einen Feature-Branch interaktiv aufräumen (Squash, Reword, Drop per Drag-and-drop), Probelauf, Start, Konflikt lösen, Continue, ⌘/Strg+Z; den Branch mit Lease pushen; einen Stapel aus zwei Branches nachziehen und pushen; einen Hook mit sichtbarer Ausgabe laufen lassen; eine LFS-Datei in einem Test-Repository ansehen; einen JSON-Diff als Struktur zeigen; einen PR auf einem der neuen Hosts anlegen | Vorführung von Hand | ☐ |
| W3-10 | `scripts/check-all.sh` grün | lokales Gate | ☑ (27.11., macOS, volle Fassung mit Playwright, auf main c18bca7 + wave3/close) |

## Lizenzen der Kandidaten (geprüft 27.11.2026 auf crates.io gegen `deny.toml`)

Alle innerhalb der Allowlist; **keine Ausnahme nötig**. Taucht beim Bau eine Abhängigkeit außerhalb auf, entscheidet der Projektverantwortliche (der Strang meldet, trägt nichts ein).

| Zweck | Crate (Version) | Lizenz |
| --- | --- | --- |
| Plugin-Laufzeit (wie RequestTailor) | `wasmi` 2.0 | MIT OR Apache-2.0 |
| WAT-Fixtures in Tests | `wat` 1.x | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT |
| tree-sitter-Laufzeit | `tree-sitter` 0.27 | MIT |
| Grammatiken | `tree-sitter-{rust,javascript,typescript,python,java,go,c,cpp,c-sharp,json,yaml,xml,html,css,bash,kotlin-ng,swift,php,ruby,scala,toml-ng,md,lua,haskell,dart,r,perl,sequel}` | MIT |
| Grammatik Elixir | `tree-sitter-elixir` 0.3 | Apache-2.0 |
| Struktur-Parser im Plugin | `quick-xml` 0.42 (MIT), `csv` 1.4 (Unlicense OR MIT, MIT gewählt), `saphyr` 0.4 oder `yaml-rust2` 0.13 (MIT OR Apache-2.0), `toml` 1.x (MIT OR Apache-2.0), `serde_json` | innerhalb |
| LFS | `sha2` 0.11 (MIT OR Apache-2.0); höchstens `git-lfs-pointer` 0.12 (MIT, jung: seit April 2026) | innerhalb |

Hinweis: Die Lizenz im Crate gilt für die mitgelieferten C-Quellen der Grammatik (`src/parser.c`); eine Grammatik ohne Crate oder mit anderer Lizenz kommt nur nach Prüfung dazu. Für ABAP gibt es keine Grammatik auf crates.io (SAP-Plugins: Welle 4, G).

## Bewusst ausgelassen (Arbeitsregel 5)

- Rebase mit `--rebase-merges` (Merges erhalten), `exec`- und `break`-Schritte im Editor, `--update-refs` außerhalb von Stapeln; Rebase-Planer mit KI (Pro, Welle 5).
- Umbiegen des PR-Ziels nach dem Merge des untersten Stapel-PRs (GitHub tut es selbst, wenn der Branch gelöscht wird); Stapel-Assistent (Pro, Welle 6); Git-Flow-Support-Branches.
- LFS-Dateisperren (`git lfs lock`) und LFS-Migration der Historie; Submodul-URL-Synchronisation (`git submodule sync`) als eigene Aktion; Sparse Checkout ohne Cone-Modus (nur anzeigen).
- Eingebautes Terminal (Welle 4 oder später); Hooks und geschützte Branches aus `.repotailor.yml` (Welle 4, D).
- Plugin-Rechte für Netz, Dateien oder Speicher; Plugin-Katalog; Neuerzeugen von Lockfiles durch Aufruf von `npm`/`cargo`; Struktur-Diff von Notebooks; SAP-Plugins (Welle 4, G).
- Rettung veröffentlichter Historie (Welle 2, F-3 bleibt abgelehnt); Force-Push ohne Lease (nie).
- Umstellung von RequestTailor auf `tk-plugin-host` (eigener Schritt mit Freigabe, siehe oben); Befehle für CLI und MCP (Welle 4).

## Offene Entscheidungen für den Projektverantwortlichen

1. **Weitere Hosts im Kit?** Die Lizenzgrenze (26.11.2026) legt Bitbucket, Azure DevOps und Gitea in dieses Repo; IMPLEMENTIERUNG nannte `tk-review`. So gebaut: Kennungen im Kit, Umsetzungen in `rpt-hosts`. Sollen sie später ins Kit (dann auch in RequestTailor Free)?
2. **LFS-Sperren und eingebautes Terminal.** Tower bietet LFS-Sperren, beide Clients ein Terminal-Fenster (Fork als externen Start). Hier ausgelassen; die Checkliste führt sie als „später“. Falls „kein Umsteiger vermisst etwas“ beide schon jetzt verlangt, wird D oder F erweitert.

## Neue Crates der Welle 3 (W3-6)

Alle innerhalb der Allowlist, keine Ausnahme eingetragen (Stand 27.11.2026, aus `Cargo.lock` und `cargo metadata`).

| Crate | Lizenz | Zweck |
| --- | --- | --- |
| `rpt-hosts`, `rpt-plugins`, `rpt-plugin-sdk`, `tk-plugin-host` | Apache-2.0 | eigener Code (Hosts, Plugin-Host, SDK; `tk-plugin-host` im Kit) |
| `wasmi` 2.0.3, `wasmi_core`, `wasmi_ir`, `wasmi_collections` | MIT OR Apache-2.0 | Plugin-Laufzeit |
| `wasmparser` 0.228 / 0.263, `wasm-encoder` 0.263, `wast` 263, `wat` 1.263 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Prüfung der Module, WAT-Fixtures in Tests |
| `string-interner` 0.19, `leb128fmt` 0.1, `unicode-width` 0.2, `hashbrown` (Versionen), `foldhash` 0.1/0.2 (Zlib) | MIT OR Apache-2.0, Zlib | Abhängigkeiten der Laufzeit |
| Plugins `structure`, `lockfile` (eigene Workspaces, nur im Plugin gebaut): `saphyr`, `saphyr-parser`, `quick-xml`, `csv`, `csv-core`, `toml` (+`toml_*`), `serde`, `serde_json`, `indexmap`, `encoding_rs` ((Apache-2.0 OR MIT) AND BSD-3-Clause), `unicode-ident` (… AND Unicode-3.0), `memchr`, `ryu` (Apache-2.0 OR BSL-1.0) u. a. | MIT, Apache-2.0, Unlicense OR MIT | Struktur-Parser; `cargo deny` in beiden Ordnern ok |

## Befunde des Quergates (27.11.2026)

- **`lfs_pull`: Undo gibt den Zustand davor nicht zurück.** Die Operation hat Schnappschuss und Eintrag, aber `undo::state` bietet sie nicht als Undo an (Git sieht keine Änderung, der Index behält dieselben Blobs), und `undo_operation` per Id lässt die Arbeitsdatei beim heruntergeladenen Inhalt statt beim Zeiger. Gering (ein Download bleibt ein Download), aber gegen „Undo ergibt den Stand davor“. Der Test führt `lfs_pull` in `NOT_OFFERED` und `UNDO_NOT_EXACT`; gehört zu Strang E.
- Undo von `submodules_update` lässt `.git/modules/<name>` stehen (wie `git submodule deinit`); der Test vergleicht diesen Cache nicht.

## Vorführungen von Hand

Auf macOS und Windows durch den Projektverantwortlichen; sie halten W3-9 und die ◐-Zeilen offen.

| Was tun | Punkt |
| --- | --- |
| W3-9 in einem Zug: eigenes Repository mit `kit/`: Zustand von `kit/` sehen, `kit/` als Tab öffnen, Branch anlegen, committen, zurück, Zeiger committen; Feature-Branch interaktiv aufräumen (Squash, Reword, Drop per Drag-and-drop), Probelauf, Start, Konflikt lösen, Continue, ⌘/Strg+Z; mit Lease pushen; Stapel aus zwei Branches nachziehen und pushen; Hook mit sichtbarer Ausgabe; LFS-Datei in einem Test-Repository ansehen; JSON-Diff als Struktur; PR auf einem der neuen Hosts | W3-9 |
| Interaktiver Rebase und Drag-and-drop im Graph (Editor, Fortschritt, Graph-Ablagen) | A-9 |
| Force-Push-Angebot nach abgelehntem Push und Seite „Protected branches“ | B-6 |
| Stapel-Ansicht, Nachziehen mit Probelauf, Stapel pushen, PR-Kette, Git-Flow im Branch-Menü | C-6 |
| Hook-Ausgabe live, Abbrechen eines hängenden Hooks | F-4 |
| Windows: Hook mit `sh` von Git for Windows; ohne `sh` nennt die App die Hooks | F-5 |
| Externes Diff- und Merge-Werkzeug, „In Terminal/Finder/Explorer/Editor öffnen“ | F-6 |
| Struktur-Diff: tree-sitter-Teil bleibt offen (nicht gebaut, `plugins/README.md`) | G-4 |
| Je ein PR auf bitbucket.org, dev.azure.com, codeberg.org anlegen und kommentieren | H-4, W3-3 |
| Netz-Mitschnitt bei entsperrtem Bildschirm, ohne `--allow-unpainted`, auf macOS und Windows | W3-7 |
| Messungen auf ruhiger Maschine: `node scripts/perf/run.mjs --check`, vor Release `check-perf-budgets.mjs --require-all --release` | W3-8, Wellen 0 bis 2 |
| Wellen 1 und 2: Vorführungen laut deren Gate-Dokumenten (z. B. A-9, D-5, G-10, G-11), soweit die Checkliste sie nennt | W3-3 |
