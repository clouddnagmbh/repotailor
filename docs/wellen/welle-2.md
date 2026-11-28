# Welle 2 – Sicherheitsnetz

**Ziel:** In RepoTailor kann man nichts kaputt machen. Jede Aktion steht im Operations-Protokoll, hat vorher einen Schnappschuss und ein Undo; jeder frühere Stand (auch nie committete Arbeit) ist wiederherstellbar; umschreibende Aktionen lassen sich erst trocken ausführen; Konflikte sieht man, bevor sie entstehen; ein Branch-Wechsel braucht keinen Stash; Secrets verlassen den Rechner nicht.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Jeder Abnahmepunkt nennt den Test oder die Vorführung, die ihn entscheidet. Status: ☐ offen · ◐ teilweise · ☑ grün.

## Ausgangslage (Stand 27.11.2026, Kit `v0.1.5`)

| Vorhanden | Folge für Welle 2 |
| --- | --- |
| Kit: `Repo::plan/apply/undo/last_action`, Aktionsjournal `.git/repotailor/actions.jsonl` (20 Einträge, mit Refs vorher/nachher, `HEAD`, Arbeitsdateien als Baum, `.git/config`, Stash-Log, Push mit Lease), Backup-Refs `refs/repotailor/backup/<unix>/<name>`, Veraltet-Prüfung (`staleness`) | Bleibt das Undo **einer einzelnen Kit-Aktion**. Welle 2 legt das Operations-Protokoll von RepoTailor darüber: eine Operation besteht aus einer oder mehreren Kit-Aktionen plus RepoTailors eigenen Ref-Schreibvorgängen. |
| Kit: `snapshot_tree`, `snapshot_commit`, `tree_with`, `move_worktree` (alle `pub(crate)`) | Grundlage der Schnappschüsse; Strang A macht sie im Kit öffentlich (`w2/state`). |
| Kit: `pick`, `write_tree`, `write_commit`, `merge_base`, `compute_merge`, `merge_preview` (`GitMergePreview`) | Grundlage von Probelauf (C) und Konflikt-Radar (D); beide brauchen sie **ohne** Schreiben in `.git` (Objektspeicher im Speicher). |
| Kit: `walk_history`, `rewrite_blobs`, `check_rewrite` (Secret-Rettung aus Welle 12 von RequestTailor) | Strang F baut den Rettungsassistenten darauf. |
| RepoTailor: `rpt_app::sync::Writer` (jeder Schreibbefehl ist eine Kit-Aktion), `SecretScanner` vor jedem Commit, `rpt_app::undo::WRITE_COMMANDS` | B legt jede Aktion des `Writer` ins Protokoll; F ergänzt den Scan vor dem Push. |
| **Nicht undo-fähig im Kit:** `Fetch` (`remotes_admin.rs`), `PushTag` (`tags.rs`), dazu bedingte Fälle (`undoable = false` in `abort`, `amend`, `cherry_pick`, `branch_actions`, `commit_action`, `restore`, `rewrite_branch`) | Strang B (`w2/undo-all`). |

## Das Datenmodell (Prinzip 1: nur `refs/repotailor/…` und `.git/repotailor/`)

Entschieden mit dem Schnittstellen-Commit; die Konstanten und Namensfunktionen stehen in `rpt_app::oplog` und sind dort getestet.

| Was | Wo | Aufbau | Mit `git` lesbar |
| --- | --- | --- | --- |
| **Operations-Protokoll** | `refs/repotailor/oplog` | Kette von Commits über den ersten Elternteil, neueste vorn, ein Commit je abgeschlossener Operation; der älteste (auch nach der Aufbewahrung) hat keinen ersten Elternteil, so zeigt `git log --first-parent` nur Operationen. Baum: `operation.json` (die `Operation`), `refs` (Ref-Stand **nach** der Operation, Zeilen `<oid> <name>`, sortiert; `HEAD` als `ref: <name>` oder Id; ohne `refs/repotailor/*` und `refs/requesttailor/*`) und der übrige Stand danach im Aufbau der Schnappschüsse (`files/`, `index/`, `conflicts/`, `merge/`, `parked`, `skipped`), damit „nach der Operation“ wiederherstellbar ist. Zweiter Elternteil: der Schnappschuss vor der Operation, falls vorhanden. | `git log --first-parent refs/repotailor/oplog`, `git show refs/repotailor/oplog:operation.json` |
| **Schnappschüsse** | `refs/repotailor/snapshots/<arbeitsbaum>/<unix>-<n>` | Ein Ref je Schnappschuss. Commit mit Elternteil `HEAD` (keiner bei leerem Branch). Weitere Eltern: die Commits der geparkten Änderungen dieses Arbeitsbaums (hält sie erreichbar, auch wenn sie verworfen wurden). Baum: `files/` (die Arbeitsdateien: `HEAD`-Baum plus jede geänderte, gelöschte und nicht ignorierte neue Datei wie auf der Platte; Dateien über der Größengrenze bleiben draußen und stehen in `skipped`), `index/` (Baum des Index, Stufe 0), `conflicts/1|2|3/<pfad>` (unaufgelöste Einträge je Stufe, nur bei Konflikten), `merge/<NAME>` (`MERGE_HEAD`, `CHERRY_PICK_HEAD`, `REVERT_HEAD`, `MERGE_MSG`, `MERGE_MODE`, falls vorhanden), `refs` (Ref-Stand wie oben), `parked` (die geparkten Änderungen dieses Arbeitsbaums, Zeilen `<oid> <name>`: eigene Refs, die `refs` auslässt), `snapshot.json` (der `Snapshot`). Nur geänderte Dateien kosten neue Blobs. Wiederherstellen setzt alles davon außer `refs/stash` (die Stash-Liste bleibt, die Vorschau sagt es). | `git show <ref>:snapshot.json`, `git ls-tree -r <ref>:files`, `git diff HEAD <ref>:files` |
| **Laufende Operation** (Write-ahead) | `.git/repotailor/pending.json` (verknüpfter Arbeitsbaum: `.git/worktrees/<Name>/repotailor/pending.json`) | `PendingOperation`: Id, Aktion, Zeit, Arbeitsbaum, Schnappschuss davor, erledigte Kit-Schritte. Atomar geschrieben (temporäre Datei, `rename`) **nach** dem Schnappschuss und **vor** der ersten Änderung, nach jedem Kit-Schritt erneuert, nach dem Protokoll-Commit gelöscht. Liegt sie beim Öffnen da, wurde eine Operation unterbrochen (`Recovery`); steht die Operation schon im Protokoll, fehlte nur das Aufräumen, und die Datei wird still gelöscht. Beim Auflösen („Zurück“: die Operation wird als unterbrochen protokolliert, dann ist das Wiederherstellen des Schnappschusses davor eine eigene Operation; „Behalten“: nur protokolliert) werden verwaiste Sperrdateien (`index.lock`, `HEAD.lock`, `packed-refs.lock`, `refs/**.lock`) aus der Zeit der Operation entfernt. Abbruchpunkte (`RPT_CRASH_AT`, nur Debug): `begin`, `kit:before`, `kit:after`, `step`, `restore:before`, `restore:after`, `finish:commit`, `finish:logged`. | `cat` |
| **Geparkte Änderungen** (E) | `refs/repotailor/parked/<arbeitsbaum>/<branch>` | Ein Ref je Branch und Arbeitsbaum, aufgebaut wie ein `git stash`-Commit (Baum = Arbeitsdateien, Eltern `HEAD` und ein Index-Commit), damit `git stash show -p <ref>` und `git stash apply <ref>` ihn lesen. Branch-Name mit `%2F` für `/` und `%25` für `%` (sonst kollidieren `a` und `a/b`). | `git stash show -p <ref>` |
| **Einstellungen je Repository** | `.git/repotailor/config` | Format der Git-Konfiguration: `[timeMachine] enabled, intervalMinutes, keepDays, maxFileBytes`, `[parking] enabled`. `.git/config` bleibt unberührt. | `git config -f .git/repotailor/config --list` |
| Kit-Journal (unverändert) | `.git/repotailor/actions.jsonl` | wie Welle 1 | `cat` |

`<arbeitsbaum>` ist `main` für den Hauptarbeitsbaum und `wt-<Name>` für einen verknüpften (Name aus `.git/worktrees/<Name>`); Refs teilen sich alle Arbeitsbäume, Schnappschüsse und Geparktes nicht.

**Erreichbarkeit:** Ein Schnappschuss hält seine Arbeitsdateien und den Index über seinen Baum lebendig, das Protokoll seine Schnappschüsse über den zweiten Elternteil. Commits, die nur noch in einer `refs`-Liste stehen, hält der Backup-Ref des Kits (alles, wovon eine RepoTailor-Aktion einen Ref wegbewegt) oder Gits Reflog (Änderungen von außen, 30 Tage, länger als die Aufbewahrung von 14 Tagen). Fehlt beim Wiederherstellen trotzdem ein Commit, nennt die Vorschau den Ref „nicht mehr vorhanden“ und lässt ihn aus, nie stillschweigend. Die Aufbewahrung löscht Protokolleinträge, Schnappschüsse und Backup-Refs gleichen Alters zusammen (das Protokoll wird an der Grenze neu verkettet, die Ids in `operation.json` bleiben); der jüngste Schnappschuss je Arbeitsbaum und jeder, auf den ein verbliebener Protokolleintrag zeigt, bleibt. Die Zeitmaschine der App läuft alle 30 Sekunden über die offenen Tabs (nicht während einer Aktion dort) und räumt je Repository stündlich auf.

**Nie im Netz:** `refs/repotailor/*` liegt außerhalb jeder Standard-Refspec; weder Fetch noch Push noch Clone tragen es weiter.

## Die Undo-Invarianten (Prinzip 3, verallgemeinert aus Welle 1)

1. **Jede Operation, die Refs, Index oder Arbeitsdateien ändert, läuft durch `OperationLog::begin … finish`.** `begin` schreibt den Schnappschuss davor (Grund `before-action`, auch wenn die Zeitmaschine abgeschaltet ist) und `pending.json`; jeder Kit-Schritt trägt seine Journal-Id nach; `finish` schreibt den Protokoll-Commit und löscht `pending.json`. Scheitert eine Operation mittendrin mit einem Fehler, wird sie trotzdem protokolliert (`failed` steht in der Zusammenfassung) und ist rückgängig zu machen.
2. **Ausführen plus Undo ist die Identität** auf: allen Refs außer `refs/repotailor/*` und `refs/requesttailor/*`, `HEAD` (symbolisch und Ziel), dem Index (Einträge mit Modus, Id, Stufe), den Arbeitsdateien (Bytes und Ausführbar-Bit, auch nicht ignorierte neue Dateien), der Stash-Liste und `.git/config`. Ignorierte Dateien werden nie angefasst. Zeitstempel zählen nicht.
3. **Veraltet heißt abgelehnt, ohne etwas zu ändern:** hat sich ein Ref, den die Operation bewegt hat, seitdem bewegt, steht `HEAD` woanders oder wurde eine Datei, die sie geschrieben hat, seitdem geändert, lehnt Undo mit `stale` in einfachen Worten ab. Neuere Arbeit geht nie verloren.
4. **Undo ist selbst eine Operation** (mit Schnappschuss davor und Protokolleintrag, `undoes` = Id der zurückgenommenen). Ihr Undo ist das Redo und stellt den Stand nach der ursprünglichen Operation identisch wieder her.
5. **Weg des Undo:** Besteht die Operation nur aus Kit-Schritten, deren Journal-Einträge noch da sind, nimmt das Kit sie in umgekehrter Reihenfolge zurück (dort leben Push mit Lease, `.git/config`, Stash-Log). Sonst stellt RepoTailor den Stand aus dem Schnappschuss davor wieder her (Refs, `HEAD`, Index, Dateien).
6. **Ausnahmen aus Welle 1 bleiben**: Push nur Fast-forward, Undo per Lease, auf geschützten Branches nur mit `git config repotailor.undoProtectedPush true`; `review_create` lebt auf dem Git-Host (Klasse `Remote`).
7. **Undo-Klassen `Log` und `Own`** (neu): `Log` für Befehle der Welle 2, deren Undo über das Protokoll läuft (`UndoApi.undo`); `Own` für `tm_snapshot`, das nur einen eigenen Zeitpunkt unter `refs/repotailor/` schreibt und am Zustand des Repositorys nichts ändert (die Aufbewahrung räumt ihn weg). `WRITE_COMMANDS` führt jeden neuen schreibenden Befehl mit Klasse; `npm test -w apps/desktop` scheitert sonst. Probeläufe, Radar und Verwerfen eines Probelaufs ändern nur Speicher und stehen in `READ_ONLY`.

## Stränge

Jeder Strang ist ein eigener Branch (und ein eigener Worktree). Er fasst nur die Pfade unter „Dateien“ an; die gemeinsamen Dateien (Befehlslisten in `build.rs`, `lib.rs`, Capability, `backend.ts`, `WRITE_COMMANDS`, Vertrag, `types.ts`, `backend.ts` der UI, `mock.ts`, `extensions/index.ts`, `settings/pages.ts`, `scripts/perf/run.mjs`) setzt der Schnittstellen-Commit einmal vollständig. Kit-Teile liegen je Strang in einer **neuen** Kit-Datei; die einzige gemeinsame Kit-Zeile ist `mod …;`/`pub use …;` in `tk-git/src/lib.rs`.

| Strang | Repo, Branch | Inhalt | Dateien (nur diese) | Abhängig von |
| --- | --- | --- | --- | --- |
| A Zeitmaschine | tailor-kit `w2/state`; repotailor `wave2/a-timemachine` | Kit: öffentliche Zustands-API (`tk-git/src/state.rs`: Arbeitsdateien und Index als Bäume schreiben ohne `.git/index` zu ändern, Ref-Stand lesen, Ref-Stand und Arbeitsbaum transaktional setzen mit erwartetem Vorwert). RepoTailor: `GitOperationLog` (Protokoll-Commit, `pending.json`, Aufbewahrung), Schnappschüsse (Zeitgeber, vor jeder Aktion, von Hand; ohne Änderung kein neuer), Zeitleiste mit Regler, Wiederherstellen mit Vorschau, Wiederaufnahme nach Abbruch, Einstellungen | `crates/rpt-app/src/{oplog,timemachine}.rs`, `crates/rpt-app/tests/{timemachine,crash}.rs`, `crates/rpt-app/examples/perf_snapshot.rs`, `apps/desktop/src-tauri/src/timemachine.rs`, `apps/desktop/src/wave2/timemachine.ts`, `apps/ui/src/commands/mock/timemachine.ts`, `apps/ui/src/timemachine/**`, `apps/ui/src/extensions/timemachine.ts`, `apps/ui/src/settings/timemachine.ts`, `scripts/perf/snapshot.mjs`, `apps/dev/e2e/timemachine.spec.ts` | **Kit `w2/state` zuerst** (klein, Tag, Zeiger anheben); B und E brauchen ihn |
| B Undo für alles | tailor-kit `w2/undo-all`; repotailor `wave2/b-undo` | Kit: `Fetch` und `PushTag` undo-fähig (Tracking-Refs zurück; Remote-Tag mit Lease löschen), die bedingten `undoable = false` prüfen und schließen. RepoTailor: jede Schreibmethode des `Writer` und die Index-Befehle laufen durch `OperationLog`; `UndoApi` (letzte, Undo, Redo), Veraltet-Erkennung, ⌘/Strg+Z und ⇧⌘/Strg+Shift+Z (nicht in Textfeldern), Hinweis „Rückgängig“ für einige Sekunden; der Eigenschaftstest des Gates | `crates/rpt-app/src/undo.rs` (ohne die Tabelle), `crates/rpt-app/src/sync.rs`, `crates/rpt-app/src/staging.rs`, `crates/rpt-app/tests/{undo_all,sync,undo_sync}.rs`, `crates/rpt-app/tests/sync_fixture/**`, `crates/rpt-app/tests/undo_support/**`, `apps/desktop/src-tauri/src/{undo,sync,staging}.rs`, `apps/desktop/src/wave2/undo.ts`, `apps/ui/src/commands/mock/undo.ts`, `apps/ui/src/undo/**`, `apps/ui/src/extensions/undo.ts`, `apps/dev/e2e/undo.spec.ts` | `OperationLog` aus A (bis dahin die Attrappe `MemoryLog` des Strangs im Test); Kit `w2/state` für Undo über Schnappschuss |
| C Probelauf | tailor-kit `w2/dry-run`; repotailor `wave2/c-dryrun` | Kit: `Repo::dry_run(action)` im Objektspeicher im Speicher (gix `with_object_memory`), nichts in `.git` ändert sich; `Repo::accept(…)` schreibt genau diese Objekte und bewegt die Refs auf die Ids der Vorschau (mit Backup und Journal). RepoTailor: `DryRunService` (höchstens 8 Probeläufe je Repository im Speicher, verworfen nach 10 min oder bei Tabwechsel), Vorschau mit Ergebnisgraph (die Graphansicht des Kits auf `DryRun.graph`) und Diff, Übernehmen, Verwerfen; „Erst ausprobieren…“ an jeder umschreibenden Aktion | `crates/rpt-app/src/dryrun.rs`, `crates/rpt-app/tests/dryrun.rs`, `apps/desktop/src-tauri/src/dryrun.rs`, `apps/desktop/src/wave2/dryrun.ts`, `apps/ui/src/commands/mock/dryrun.ts`, `apps/ui/src/dryrun/**`, `apps/ui/src/extensions/dryrun.ts`, `apps/dev/e2e/dryrun.spec.ts` | Protokolleintrag beim Übernehmen über `OperationLog` (Attrappe bis A) |
| D Konflikt-Radar | tailor-kit `w2/forecast`; repotailor `wave2/d-radar` | Kit: `Repo::merge_forecast(ours, theirs)` im Speicher (Ergebnis `GitMergePreview` je Datei), nichts in `.git` ändert sich. RepoTailor: Ziele Upstream, Standard-Branch (`origin/HEAD`, sonst `main`/`master`), offene PRs mit lokal vorhandenem Kopf (`refs/repotailor/review/…` oder Tracking-Branch); kein eigener Netzverkehr (der Hintergrund-Fetch aus Welle 1 liefert); läuft im Hintergrund nach Änderung von `HEAD`, Ziel-Refs oder Arbeitskopie (entprellt), ruht während einer Aktion; Ergebnis nur im Speicher; Hinweis im Panel, Liste der Dateien | `crates/rpt-app/src/radar.rs`, `crates/rpt-app/tests/radar.rs`, `crates/rpt-app/examples/perf_forecast.rs`, `apps/desktop/src-tauri/src/radar.rs`, `apps/desktop/src/wave2/radar.ts`, `apps/ui/src/commands/mock/radar.ts`, `apps/ui/src/radar/**`, `apps/ui/src/extensions/radar.ts`, `scripts/perf/forecast.mjs`, `apps/dev/e2e/radar.spec.ts` | – |
| E Wechsel ohne Stash | repotailor `wave2/e-parking` | Beim Wechsel mit offenen Änderungen: parken unter `refs/repotailor/parked/…`, Arbeitskopie auf das Ziel, beim Zurückkommen zurückholen (gleiche Basis: byte-genau; Branch hat sich bewegt: 3-Wege wie `git stash apply`; Konflikt: Geparktes bleibt unverändert, die Arbeitskopie sauber, der Nutzer erfährt es). Die ganze Folge ist **eine** Operation mit einem Undo. Plan des Kits ohne Block `local-changes`, mit Schritt „parkt …“. Liste der geparkten Stände, von Hand zurückholen, verwerfen (über Schnappschuss) | `crates/rpt-app/src/parking.rs`, `crates/rpt-app/tests/parking.rs`, `apps/desktop/src-tauri/src/parking.rs`, `apps/desktop/src/wave2/parking.ts`, `apps/ui/src/commands/mock/parking.ts`, `apps/ui/src/parking/**`, `apps/ui/src/extensions/parking.ts`, `apps/ui/src/settings/parking.ts`, `apps/dev/e2e/parking.spec.ts` | Kit `w2/state` (Stash-förmige Commits schreiben und anwenden); `OperationLog` (Attrappe bis A) |
| F Secret-Schutz | repotailor `wave2/f-secrets` | Scan vor dem Push: jede ausgehende Datei der Commits, die auf keinem Tracking-Ref liegen; ein Fund hält den Push an (Commit, Pfad, Zeile, maskiert), die Marker aus Welle 1 gelten. Rettungsassistent: Vorschau als `DryRun`, ersetzt das Secret in der ganzen unveröffentlichten lokalen Historie (`rewrite_blobs`), Backup-Refs, Undo; veröffentlichte Commits: abgelehnt mit Rat (Secret widerrufen; Force-with-lease kommt mit Welle 3) | `crates/rpt-app/src/rescue.rs`, `crates/rpt-app/tests/rescue.rs`, `apps/desktop/src-tauri/src/rescue.rs`, `apps/desktop/src/wave2/rescue.ts`, `apps/ui/src/commands/mock/rescue.ts`, `apps/ui/src/rescue/**`, `apps/ui/src/extensions/rescue.ts`, `apps/dev/e2e/rescue.spec.ts` | `OperationLog` (Attrappe bis A) |

**Nähte im `Writer` (gesetzt im Schnittstellen-Commit, `crates/rpt-app/src/sync.rs`):** `Writer::plan` ruft `parking::adjust_plan` (E), `Writer::apply` ruft zuerst `parking::intercept` (E; der Rumpf antwortet `None`, E ruft danach `Writer::apply_unhooked`, nie `apply`), `Writer::push` ruft `rescue::check_push` vor dem Push (F; Rumpf `Ok(())`). Den Rest von `sync.rs` besitzt B. Zeitgeber und Hintergrund: `timemachine::setup` (A) und `radar::setup` (D) werden schon in `builder()` aufgerufen und tun bis zum Strang nichts.

**Reihenfolge der Kit-Merges:** `w2/state` (A) zuerst, Tag `v0.2.0`; danach in beliebiger Folge `w2/forecast` (D), `w2/dry-run` (C), `w2/undo-all` (B), jeweils Tag und Zeiger anheben. B ändert bestehende Kit-Dateien (`remotes_admin.rs`, `tags.rs`, `undo.rs` und die Pläne mit bedingtem `undoable = false`); C und D fassen nur ihre neuen Dateien an und `merge.rs` höchstens lesend über `pub(crate)`.

Ort (nach der Regel von Welle 1, Arbeitsstand): Was ein Git-Protokollteil ist und RequestTailor Free ohne Bezahlfunktion nützt (Zustands-API, Probelauf, Prognose, Undo der Kit-Aktionen), geht ins Kit. Das Operations-Protokoll, die Zeitmaschine, das Parken, die Radar-Ziele, der Push-Scan und alle Oberflächen sind RepoTailor.

## Der Schnittstellen-Commit

Branch `wave2/interfaces`. Inhalt (Einzelheiten in `CLAUDE.md`, Abschnitt „Sicherheitsnetz“):

- `rpt-app`: Module `oplog` (Datenmodell oben als Konstanten und Namensfunktionen, getestet; `Operation`, `OperationSource`, `OperationStart`, `PendingOperation`, `OperationResult`, `Recovery`, `RecoveryChoice`, Trait `OperationLog`, `crash_point`), `timemachine` (`Snapshot`, `SnapshotReason`, `TimelineEntry`, `TimelineQuery`, `TimelinePage`, `RestorePoint`, `TimeMachineSettings`, Trait `TimeMachineService`), `undo` (Klassen `Log` und `Own`, alle neuen Befehle in `WRITE_COMMANDS`, `UndoState`, Trait `UndoService`), `dryrun` (`DryRun`, Trait `DryRunService`), `radar` (`ForecastTarget`, `ConflictForecast`, `ConflictRadar`, Trait `ConflictRadarService`), `parking` (`ParkedChanges`, `ParkingSettings`, `SwitchOutcome`, Trait `ParkingService`, Nähte `adjust_plan`, `intercept`), `rescue` (`CommitFinding`, `OutgoingScan`, `RescueRequest`, Trait `SecretProtectionService` mit `scan_outgoing`, `scan_history`, `rescue_plan`, `rescue`, Naht `check_push`); `AppError::coming(welle, strang, was)`.
- Vertrag: Fixtures aller neuen Typen in `contract.generated.ts`.
- TypeScript: Typen in `types.ts`; `Backend` bekommt `timeMachine`, `undo`, `dryRun`, `radar`, `parking`, `secrets`. Mock-Rümpfe `apps/ui/src/commands/mock/{timemachine,undo,dryrun,radar,parking,rescue}.ts` (Lesen leer, Schreiben `unsupported`).
- Desktop: alle neuen Befehle dreifach registriert und in `WAVE2_COMMANDS`; jeder antwortet `unsupported` mit „wave 2, strand X“. TypeScript-Seite je Strang in `apps/desktop/src/wave2/<strang>.ts`.
- UI: `extensions/index.ts` sammelt zusätzlich `wave2Extensions` (je Strang eine Datei, Rumpf `null`), `settings/pages.ts` die Seiten `timemachine` und `parking` (Rumpf `null`).
- Messung: `scripts/perf/run.mjs` kennt die Teile `snapshot` und `forecast`; ihre Skripte melden „pending“, bis A und D sie bauen. Die Startwerte der Budgets bleiben (vor A und D gibt es nichts zu messen; die erste Messung im Strang bestätigt oder korrigiert sie).
- Abnahme-Gerüste: `crates/rpt-app/tests/wave2_gate.rs` und `apps/dev/e2e/wave2-gate.spec.ts` mit übersprungenen Tests, benannt nach den Punkten unten.

## Abnahme

### Strang A – Zeitmaschine

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| A-1 | Jede Operation erscheint als ein Commit auf `refs/repotailor/oplog`; `git log --first-parent` zeigt sie in Reihenfolge, `operation.json` liest als `Operation`, `refs` stimmt mit `git for-each-ref` nach der Operation überein | `cargo test -p rpt-app --test timemachine` (Vergleich mit echtem `git`) | ☑ |
| A-2 | Schnappschuss: `files/` enthält jede geänderte, gelöschte und nicht ignorierte neue Datei byte-genau (Ausführbar-Bit, Symlink, CRLF), `index/` den Index; ignorierte Dateien nie; Dateien über `maxFileBytes` stehen in `skipped`; ohne Änderung seit dem letzten Schnappschuss entsteht keiner | `cargo test -p rpt-app --test timemachine` | ☑ |
| A-3 | Ein Schnappschuss ändert weder `.git/index` noch die Arbeitsdateien noch irgendetwas außerhalb von `refs/repotailor/` und `.git/repotailor/`; `git status --porcelain` ist davor und danach gleich | `cargo test -p rpt-app --test timemachine` | ☑ |
| A-4 | Wiederherstellen auf einen Schnappschuss oder eine Operation (vorher oder nachher): Refs, `HEAD`, Index und Dateien sind danach gleich dem Punkt (Vergleich mit echtem `git`); die Vorschau (`DryRun`) nennt jede Ref-Bewegung und jede Datei; das Wiederherstellen ist selbst eine Operation mit Undo | `cargo test -p rpt-app --test timemachine` | ☑ |
| A-5 | **Abbruchtest (Gate):** ein mitten in einer Aktion beendeter Prozess hinterlässt einen wiederherstellbaren Stand. (a) An jedem `crash_point` (nur Debug-Builds, `RPT_CRASH_AT=<schritt>`) und (b) per `SIGKILL`/`TerminateProcess` nach zufälliger Wartezeit während eines Wechsels über 5 000 Dateien: beim nächsten Öffnen meldet `recovery()` die Operation; „Zurück“ ergibt den Stand davor identisch, „Behalten“ protokolliert sie als unterbrochen; nie fehlen Objekte (`git fsck --no-dangling` sauber) | `cargo test -p rpt-app --test crash` (Kindprozess `examples/crash_action.rs`) | ☑ |
| A-6 | Aufbewahrung: älter als `keepDays` wird gelöscht (Schnappschüsse, Protokolleinträge, Backup-Refs gleichen Alters), der jüngste Schnappschuss bleibt immer; danach `git gc --prune=now` und jeder verbliebene Punkt ist wiederherstellbar | `cargo test -p rpt-app --test timemachine` | ☑ |
| A-7 | Einstellungen in `.git/repotailor/config` (lesbar mit `git config -f`); `enabled = false` stoppt nur den Zeitgeber, Schnappschüsse vor Aktionen bleiben; Abstand mindestens 1 Minute, Standard 5 | `cargo test -p rpt-app --test timemachine`, Playwright `timemachine.spec.ts` | ☑ |
| A-8 | Zeitleiste mit Regler: Operationen und Schnappschüsse in einer Folge, Vorschau eines Punktes (Graph und Diff), Wiederherstellen, Hinweis nach Abbruch | Playwright `timemachine.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |
| A-9 | Verknüpfte Arbeitsbäume haben eigene Schnappschüsse (`wt-<Name>`), die sich nie mischen | `cargo test -p rpt-app --test timemachine` | ☑ |
| A-10 | Budget `snapshot_write` (100 geänderte Dateien) unter 200 ms, `pending` aus `perf/budgets.toml` entfernt | `node scripts/perf/run.mjs --only snapshot`, `check-perf-budgets.mjs --require-all` | ☑ (40 ms, macOS, unter Last) |

### Strang B – Undo für alles

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| B-1 | **Eigenschaftstest (Gate):** für jede Aktion aus Welle 1 (Commit, Commit aus dem Index, Amend, Branch anlegen, Wechseln, Pull als Fast-forward, Merge und mit Konflikt, Push und Publish gegen ein lokales Remote, Konflikt lösen, Stage, Unstage, Stage/Unstage/Discard eines Patches, Verwerfen wiederherstellen) ergibt Ausführen plus Undo identische Refs und Arbeitsdateien nach Invariante 2, geprüft mit echtem `git` (`for-each-ref`, `symbolic-ref`, `ls-files -s`, `status --porcelain=v2 --untracked-files=all`, `stash list`, Bytes jeder Datei); zufällige Repositories aus einem Generator mit festem Startwert, mindestens 64 Fälle je Aktion | `cargo test -p rpt-app --test undo_all` | ☑ |
| B-2 | Kit: jede `GitAction`-Variante plant `undoable = true`, sobald sie nicht blockiert ist (auch `Fetch`, `PushTag`); Ausnahme nur die dokumentierten Regeln für Push auf geschützte Branches | `cargo test -p tk-git undo_all` im Kit | ☑ |
| B-3 | Veraltet: Ref von außen bewegt (`git commit`, `git reset` auf der Kommandozeile), Datei seitdem bearbeitet, `HEAD` gewechselt: Undo lehnt in einfachen Worten ab, nichts ändert sich | `cargo test -p rpt-app --test undo_all` | ☑ |
| B-4 | Redo: Undo des Undo ergibt den Stand nach der Operation identisch; beide stehen im Protokoll | `cargo test -p rpt-app --test undo_all` | ☑ |
| B-5 | Jeder schreibende Befehl der Klassen `Journal` und `Log` hinterlässt genau einen Protokolleintrag mit Schnappschuss davor | `cargo test -p rpt-app --test undo_all` (läuft über `WRITE_COMMANDS`) | ☑ |
| B-6 | ⌘/Strg+Z nimmt die letzte Operation des aktiven Repositorys zurück, ⇧⌘Z/Strg+Shift+Z wiederholt sie; in Textfeldern gehören die Tasten dem Feld; nach jeder Aktion steht „Rückgängig“ einige Sekunden in der Statuszeile; ein veralteter Stand zeigt den Grund | Playwright `undo.spec.ts` auf dem Mock | ☑ |

### Strang C – Probelauf

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| C-1 | Probelauf für Merge, Pull, Cherry-pick, Revert, Reset, Amend, Rewrite, Branch löschen, Commit: Ref-Bewegungen mit echten Ids, Ergebnisgraph, Dateien mit Diff, Konflikte; `.git` und Arbeitsbaum sind danach byte-gleich (wie `reading_never_changes_the_repository`), auch nach Verwerfen | `cargo test -p rpt-app --test dryrun` | ☑ |
| C-2 | Übernehmen ergibt genau die Vorschau (gleiche Commit-Ids, Refs, Dateien), mit Backup, Journal und Protokolleintrag; hat sich der Stand seit dem Probelauf geändert, wird abgelehnt und ein neuer Probelauf angeboten | `cargo test -p rpt-app --test dryrun` | ☑ |
| C-3 | Für konfliktfreie Fälle ist der Baum des Ergebnisses gleich dem von echtem `git merge`/`cherry-pick`/`revert` | `cargo test -p rpt-app --test dryrun` (Vergleich mit echtem `git`) | ☑ |
| C-4 | Höchstens 8 Probeläufe je Repository im Speicher, nach 10 Minuten oder beim Tabwechsel verworfen; nichts davon auf der Platte | `cargo test -p rpt-app --test dryrun` | ☑ |
| C-5 | „Erst ausprobieren…“ an jeder umschreibenden Aktion; Vorschau mit Graph und Diff, Übernehmen und Verwerfen | Playwright `dryrun.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |

### Strang D – Konflikt-Radar

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| D-1 | Die Prognose nennt dieselben Konfliktdateien wie `git merge-tree --write-tree --name-only` (Inhalt, Umbenennung, Löschen gegen Ändern, Binärdatei, beidseitig neu) | `cargo test -p rpt-app --test radar` (Vergleich mit echtem `git`, ab Git 2.38) | ☑ |
| D-2 | Ziele: Upstream, Standard-Branch, offene PRs mit lokalem Kopf; ohne Upstream oder Standard-Branch fehlt das Ziel, kein Fehler; die Prognose baut keine Netzverbindung auf | `cargo test -p rpt-app --test radar`, Kanarien-Prüfung | ☑ |
| D-3 | `.git` und Arbeitsbaum sind nach einer Prognose byte-gleich | `cargo test -p rpt-app --test radar` | ☑ |
| D-4 | Hintergrund: neu nach Änderung von `HEAD`, Ziel-Refs oder Arbeitskopie (entprellt), ruht während einer Aktion (`Activity`), hält die Oberfläche nie an; `uncommitted` nennt lokale Änderungen an Dateien, die die andere Seite ändert | `cargo test -p rpt-app --test radar` | ☑ |
| D-5 | Hinweis im Panel („2 Dateien kollidieren mit main“), Liste der Dateien, Sprung in den Probelauf des Merge | Playwright `radar.spec.ts` auf dem Mock | ☑ |
| D-6 | Budget `conflict_forecast` (Branch mit 1 000 geänderten Dateien) unter 500 ms, `pending` entfernt | `node scripts/perf/run.mjs --only forecast`, `check-perf-budgets.mjs --require-all` | ☑ |

### Strang E – Wechsel ohne Stash

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| E-1 | Wechsel mit offenen Änderungen (geändert, neu, gelöscht, teilweise gestagt) parkt sie unter `refs/repotailor/parked/<arbeitsbaum>/<branch>`, das Ziel ist sauber ausgecheckt; zurück auf den Branch holt sie byte-genau zurück, Index eingeschlossen; `git stash show -p <ref>` zeigt die geparkten Änderungen | `cargo test -p rpt-app --test parking` (Vergleich mit echtem `git`) | ☑ |
| E-2 | Hat sich der Branch inzwischen bewegt, wird 3-Wege zurückgeholt; bei Konflikt bleibt der geparkte Stand unverändert, die Arbeitskopie sauber, der Nutzer erfährt welche Dateien | `cargo test -p rpt-app --test parking` | ☑ |
| E-3 | Der ganze Wechsel ist eine Operation; ihr Undo ergibt den Stand davor nach Invariante 2 | `cargo test -p rpt-app --test parking` | ☑ |
| E-4 | `[parking] enabled = false`: Verhalten wie Welle 1 (Wechsel mit Änderungen im Weg wird blockiert) | `cargo test -p rpt-app --test parking` | ☑ |
| E-5 | Geparkte Stände werden gelistet (auch die eines gelöschten Branches), lassen sich von Hand zurückholen und verwerfen (Verwerfen schreibt vorher einen Schnappschuss) | `cargo test -p rpt-app --test parking`, Playwright `parking.spec.ts` | ☑ |

### Strang F – Secret-Schutz

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| F-1 | Scan vor dem Push: ein Secret in einem ausgehenden Commit (auch in einem älteren als dem letzten, auch wieder gelöscht) hält den Push an, nennt Commit, Pfad, Zeile und zeigt den Wert maskiert; die Marker `repotailor-scan:allow*` gelten; ohne Fund unverändert | `cargo test -p rpt-app --test rescue` (lokales Remote) | ☑ |
| F-2 | Rettung: Vorschau (`DryRun`) nennt umgeschriebene Commits und Branches; danach enthält `git log -p` über alle lokalen Branches das Secret nicht mehr, unveränderte Commits behalten ihre Ids, Backup-Refs halten die alten; Undo stellt alles zurück | `cargo test -p rpt-app --test rescue` (Vergleich mit echtem `git`) | ☑ |
| F-3 | Liegt ein betroffener Commit auf einem Remote, ist die Rettung für diesen Branch abgelehnt mit dem Rat, das Secret zu widerrufen (Push umgeschriebener Historie kommt mit Welle 3) | `cargo test -p rpt-app --test rescue` | ☑ |
| F-4 | Das Secret steht in keiner Fehlermeldung, keinem `operation.json`, `pending.json`, Journal und keiner Ausgabe der App (Test sucht `.git/repotailor` und die Protokoll-Blobs ab) | `cargo test -p rpt-app --test rescue` | ☑ |
| F-5 | Rettungsassistent und Push-Hinweis in der Oberfläche | Playwright `rescue.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |

### Querschnitt (Schnittstelle und Gate)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| W2-1 | Vertrag Rust ↔ TypeScript für alle neuen Typen | `cargo test -p rpt-app --test contract`, `npm run check -w apps/ui` | ☑ (Schnittstellen-Commit) |
| W2-2 | Jeder neue Befehl dreifach registriert und in `COMMANDS`; jeder schreibende mit Klasse in `WRITE_COMMANDS` | `npm test -w apps/desktop` | ☑ (Schnittstellen-Commit) |
| W2-3 | Prinzip 1: alles Eigene liegt unter `refs/repotailor/` und `.git/repotailor/`; `git fsck` sauber; ein Klon des Repositorys trägt nichts davon | `cargo test -p rpt-app --test wave2_gate` | ☑ |
| W2-4 | Kein Pro-Code, keine neue Lizenz außerhalb der Allowlist | `cargo deny --all-features check`, `npm run check:licenses`, `node scripts/check-license-headers.mjs` | ☑ |
| W2-5 | Kein Netzverkehr außer zum Remote (Radar und Zeitmaschine bauen keinen auf) | `ci/canary/run.sh` | ☑ |
| W2-6 | Budgets `snapshot_write` (A-10) und `conflict_forecast` (D-6) gehalten | `node scripts/check-perf-budgets.mjs --require-all` | ☐ |
| W2-7 | **Gate vorgeführt** auf macOS und Windows am Repo `requesttailor`: Änderungen anfangen, Zeitgeber-Schnappschuss abwarten, Datei löschen und aus der Zeitleiste zurückholen; Merge erst als Probelauf, dann übernehmen, dann ⌘/Strg+Z; Radar zeigt einen Konflikt mit `main` vor dem Merge; Branch mit offenen Änderungen wechseln und zurück; Secret committen, Push wird angehalten, Rettung, Undo der Rettung; App während eines Wechsels hart beenden und beim Neustart zurückholen | Vorführung von Hand | ☐ |
| W2-8 | `scripts/check-all.sh` grün | lokales Gate | ☐ |

## Bewusst ausgelassen (Arbeitsregel 5)

- Rebase und dessen Probelauf, Force-with-lease (auch für gerettete, schon veröffentlichte Historie), geschützte Branches als Regelwerk (Welle 3).
- Netzverkehr des Radars: PR-Köpfe werden nicht eigens geholt; nur was lokal liegt, zählt. Radar für Rebase (Welle 3).
- Undo von App-eigenen Einstellungen per ⌘/Strg+Z (Profile, Schlüssel, Tabs behalten ihre Klassen aus Welle 1); Undo von Aktionen, die `git` auf der Kommandozeile gemacht hat (sie erscheinen nur als Unterschied im nächsten Schnappschuss).
- Gesamtgrößen-Grenze der Zeitmaschine, Schnappschüsse von Submodul-Inhalten und LFS-Objekten (Welle 3), Synchronisierung des Protokolls zwischen Geräten (nie).
- „Lost work“-Ansicht aus dem Reflog, Rettungsassistent für verfahrene Zustände (Pro, Welle 5), Lösungsvorschläge zu Konflikten (Pro), Checkpoints für Agenten (Pro).
- Befehle für CLI und MCP (Welle 4; sie rufen dieselben `rpt_app`-Funktionen).
- Löschen von Sicherungen, die ein gerettetes Secret noch enthalten (siehe Offene Entscheidungen).

## Offene Entscheidungen für den Projektverantwortlichen

1. **Sicherungen nach einer Secret-Rettung.** Backup-Refs, Schnappschüsse und Geparktes enthalten das Secret weiter (nur lokal, nie gepusht), damit die Rettung ein Undo hat. Vorschlag: so lassen und in der Rettung anzeigen; ein ausdrückliches „Rettung abschließen“ (löscht diese Refs, danach kein Undo) als zweite dokumentierte Ausnahme von Prinzip 3 erst nach Freigabe bauen. Bis dahin baut F es nicht.
2. **Ort der Kit-Teile** (Zustands-API, Probelauf, Prognose, Undo aller Kit-Aktionen): Kit nach der Regel aus Welle 1 (Vorschlag, Arbeitsstand) oder dieses Repo. Die Kit-Branches hängen daran.
