# Welle 4 – Öffentlicher Start Free

**Ziel:** Free 1.0 ist veröffentlicht. Dazu kommen die letzten Free-Funktionen (Git-Befehl einfügen, Repo-Pflege, Übungsgelände, Team-Regeln als Datei, KI-Basis mit eigenem Schlüssel, `repotailor`-CLI und MCP-Server lesend, SAP-Plugins) und die Auslieferung: signierte und notarisierte Builds, Homebrew, winget, Website mit Benchmark, Dokumentation, Launch-Kit. Alles unter den Regeln von Welle 2: jede schreibende Aktion ist eine Operation mit Schnappschuss davor und Undo, jede umschreibende hat einen Probelauf.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Jeder Abnahmepunkt nennt den Test oder die Vorführung, die ihn entscheidet. Status: ☐ offen · ◐ teilweise · ☑ grün.

## Ausgangslage (Stand 27.11.2026, Kit `v0.3.10`, Welle 3 vollständig gemergt)

| Vorhanden | Folge für Welle 4 |
| --- | --- |
| Kit `tk-ai`: Anbieter (Anthropic, OpenAI, Azure OpenAI, Gemini, Mistral, OpenAI-kompatibel), Profile und Rollen, Maskierung (`mask_call`), Vorschau (`AiPreview`), Prompt-Lader mit Versionen (`tk_ai::prompts`), Laufzeit mit Abbruch; Kit-UI `@tailor-kit/ai-ui` (Einstellungsdialog, Vorschau-Dialog) | Strang E baut nur die zwei Aufgaben, ihre Prompts, den Kontext und die Aufzeichnungen. Kein neuer Anbieter-Code. |
| `GitAction` und `GitPlan` des Kits, `Writer::plan/apply`, `undo::record`, `DryRun` | Strang A übersetzt Kommandozeilen in genau diese Aktionen; nichts läuft an ihnen vorbei. |
| `rpt_app::git::read::*`, Zeitmaschine, Undo, Radar, Probelauf als Funktionen in `rpt-app` (Prinzip 6) | Strang F braucht keinen eigenen Kern: CLI und MCP rufen dieselben Funktionen. |
| Plugin-API v1 (`crates/rpt-plugins/API.md`), Plugins `structure` und `lockfile`, `scripts/build-plugins.mjs` | Strang G schreibt ein weiteres Plugin, ohne die API zu ändern. |
| Geschützte Branches in `.git/repotailor/config` (Welle 3, B), Hooks mit sichtbarer Ausgabe (Welle 3, F), Commit-Vorlage über `repotailor.commit.templatetext` | Strang D legt `.repotailor.yml` darüber. |
| RequestTailor (öffentlich): `rt mcp` (JSON-RPC 2.0 über stdio von Hand, ohne SDK), `rt` mit `lexopt`, `website/`, `launch/`, `RELEASING.md`, `release.yml` (Signieren und Notarisieren) | Vorlagen für F und H; übernommene Dateien behalten die Zeile „The RequestTailor Authors“. |
| Keine gehostete CI (entschieden 27.11.2026) | Strang H baut und signiert lokal über Skripte, nicht über einen Workflow. |

## Entscheidungen

### Vom Projektverantwortlichen (27.11.2026)

1. **Der Name ist RepoTailor** (28.11.2026, ersetzt GitTailor vom 27.11.). Damit ist die Voraussetzung „markenrechtliche Prüfung vor Welle 4“ erledigt. Das Risiko, das mit „GitTailor“ blieb (die Markenrichtlinie der Software Freedom Conservancy verlangt für Produktnamen mit „Git“ als Wortbestandteil nach bisheriger Kenntnis eine Erlaubnis), ist durch die Umbenennung erledigt: „Git“ ist kein Teil des Produktnamens mehr. `TRADEMARKS.md` nennt „Git“ als Marke der SFC und sagt, dass RepoTailor nicht mit dem Git-Projekt verbunden ist; Crate-Präfix `rpt-` und CLI-Name `repotailor` sind damit endgültig.
2. **Code-Signatur.** macOS: Identität „Developer ID Application: CloudDNA GmbH (D8U27Z2A6H)“ aus dem Schlüsselbund dieses Macs, Hardened Runtime, Zeitstempel; Notarisierung mit `xcrun notarytool submit --keychain-profile "$RPT_NOTARY_PROFILE" --wait`, danach `xcrun stapler staple`. Das Profil legt der Projektverantwortliche einmal mit `xcrun notarytool store-credentials` an; kein Passwort in einer Datei. Windows: Zertifikat im Zertifikatspeicher, `signtool sign /sha1 "$RPT_WINDOWS_CERT_THUMBPRINT" /fd sha256 /tr <Zeitstempeldienst> /td sha256`; die Vorführung auf Windows ist ein Handschritt des Projektverantwortlichen. Gebaut und signiert wird lokal (`scripts/release/{macos,windows}.mjs`), Vorlage ist `release.yml` von RequestTailor.
3. **Keine automatische Aktualisierung.** Kein `tauri-plugin-updater`, kein Update-Server, keine Abfrage nach neuen Versionen (Prinzip 2 bleibt streng). Aktualisiert wird über Homebrew-Cask, winget und den Download der Website. Der Punkt „automatische Aktualisierung“ aus IMPLEMENTIERUNG entfällt für Strang H.

### Dieses Schnittstellen-Commits

4. **KI-Anbieter in Free: alle, die `tk-ai` kann.** Anthropic, OpenAI, Azure OpenAI, Gemini, Mistral und OpenAI-kompatibel (Ollama, LM Studio, vLLM, auch lokal); AWS Bedrock, sobald das Kit es kann. Keiner ist vorgewählt oder bevorzugt; aus, bis der Nutzer einen einrichtet. Schlüssel im Schlüsselbund (`tk_ai::key_slot("repotailor/ai", …)`), Einstellungen ohne Schlüssel in `<config>/ai.json` (`tk_ai::AiSettings`). Zwei Aufgaben, nicht mehr: Commit-Nachricht vorschlagen und Commit, Diff oder Arbeitskopie erklären (Fairness-Garantie: diese Zusage ist endgültig).
5. **Eingefügte Befehle laufen nie in einer Shell.** `gitcmd` zerlegt den Text wie eine POSIX-Shell (Anführungszeichen, Backslash), erkennt nur `git <unterbefehl> …` und übersetzt die Formen der Tabelle in `rpt_app::gitcmd::SUPPORTED` in einen `CommandStep` (eine `GitAction`, Stagen, Unstagen, Klonen oder eine Ansicht). Alles andere wird erklärt und abgelehnt („Run this in a terminal“). Es gibt keinen `git`-Prozess, keine Umleitung, keine Pipes, kein `$(…)`. Mehrere Befehle (Zeilen, `&&`, `;`) werden einzeln gezeigt und einzeln ausgeführt, jeder eine eigene Operation. Weicht RepoTailors Ergebnis von dem von `git` ab, sagt `difference` wie (`exact: false`).
6. **Jede Aktion zeigt ihren Befehl.** Kit-Feld `GitPlan.command` (Zeilen der gleichwertigen Kommandozeile, Kit `w4/interfaces`); `Writer::plan` füllt es über die Naht `gitcmd::annotate`. Eigene Operationen ohne Git-Gegenstück (Zeitmaschine, Parken) sagen das.
7. **CLI liest und schreibt, MCP nur lesend.** `repotailor` führt die Schreibaktionen von Free als Operationen mit `OperationSource::Cli` aus: Plan ausgeben, im Terminal bestätigen oder `--yes`. Der MCP-Server (`repotailor mcp`) hat in Free nur lesende Werkzeuge, jedes mit `readOnlyHint: true`; schreibende Werkzeuge mit Freigaben sind Pro (Welle 6, B). Beide Oberflächen rufen ausschließlich `rpt-app` (Prinzip 6) und antworten mit `--json` bzw. `structuredContent` in denselben serde-Typen wie die Tauri-Befehle.
8. **MCP von Hand, Argumente mit `lexopt`.** JSON-RPC 2.0 über stdio, eine Nachricht je Zeile, Protokollversionen `2025-06-18`, `2025-03-26`, `2024-11-05` (wie `rt mcp`). Kein `rmcp` (eigener `tokio`- und `schemars`-Stapel, mehr Startzeit, für ein lesendes stdio-Protokoll unnötig); kein `clap` (Startzeit, `lexopt` reicht wie in `rt`). Jede Ausgabe passiert die Maskierung (`tk_scan`-Funde und gespeicherte Geheimnisse werden `***`). Der Server sieht nur das beim Start genannte Repository und seine Worktrees.
9. **`.repotailor.yml` ist eine Untergrenze.** Datei im Wurzelordner des Arbeitsbaums (gelesen aus dem Arbeitsbaum, wie `.editorconfig`), Schema Version 1 (unten). Geschützte Branches der Datei kommen zu denen aus `.git/repotailor/config` hinzu; `[protected] none = true` hebt sie nicht auf. Regeln haben die Stufen `off`, `warn`, `block`. Eine neuere `version` wird ganz ignoriert (mit Hinweis), unbekannte Schlüssel ergeben eine Warnung mit Zeile. Hooks aus der Datei laufen erst, nachdem der Nutzer genau diesen Abschnitt freigegeben hat (SHA-256 des Abschnitts in `.git/repotailor/config`, `[team] trustedHooks = <hash>`); ein geänderter Abschnitt braucht eine neue Freigabe; beim Klonen oder Öffnen läuft nie etwas. `team_init` legt die Datei nur an, wenn es keine gibt (danach bearbeitet der Nutzer sie im Editor; ein Umschreiben würde Kommentare verlieren). Parser `saphyr` (wie im Plugin `structure`).
10. **Repo-Pflege bleibt lokal.** Aufräumen löscht nur lokale Branches (eine Operation, Undo stellt alle zurück); geschützte, ausgecheckte (in irgendeinem Worktree) und der aktuelle Branch werden nie angeboten. Große Dateien und Zustandsprüfung lesen nur; ihre Abhilfen sind vorhandene Aktionen (LFS-Download, Submodule initialisieren, Upstream setzen, Aufbewahrung der Zeitmaschine). Kein `git gc`, kein Repack, kein Umschreiben der Historie.
11. **Übungsgelände auf dem Gerät.** Ein Übungs-Repository entsteht unter `<config>/practice/<lektion>-<unix>/` mit einem lokalen Bare-Remote daneben (`remote.git`), gebaut mit den Schreibfunktionen des Kits (kein `git`, kein Netz). Die Lektionen sind Daten im Binary (`crates/rpt-app/src/practice/lessons/*.json`). Fortschritt steht im Repository selbst (`.git/repotailor/practice.json`, Prinzip 1); ob eine Aufgabe gelöst ist, entscheidet der Zustand des Repositorys, nicht der Weg (auch mit `git` auf der Kommandozeile gelöst zählt). Sechs Lektionen: `first-commit`, `branch-and-merge`, `merge-conflict`, `interactive-rebase`, `undo-anything`, `rescue-a-secret`.
12. **Ein SAP-Plugin.** `plugins/sap` (Id `sap`, API v1, nur `differ`): `cds`, `ui5-view`, `i18n`, `abapgit`. Parser von Hand in Rust (für CDS und ABAP gibt es keine Grammatik auf crates.io; kein C-Code im Plugin). Mitgeliefert und eingeschaltet; die Muster sind SAP-spezifisch und wirken sonst nirgends. Passen mehrere Differ auf eine Datei, ist das spezifischere Muster die Vorgabe (`*.view.xml` vor `*.xml`), der Umschalter bietet die anderen.
13. **Auslieferung.** Artefakte auf den GitHub-Releases des öffentlichen Repositorys `clouddnagmbh/repotailor` (github.com ist der Git-Host, kein CloudDNA-Server): macOS `RepoTailor_<v>_macos_universal.dmg` (App, darin `Contents/MacOS/repotailor`), Windows `RepoTailor_<v>_windows_{x64,arm64}-setup.exe` (NSIS, legt `repotailor.exe` in den PATH des Nutzers), `SHA256SUMS`. Homebrew über einen eigenen Tap `clouddnagmbh/homebrew-tap` (Cask `repotailor`, verlinkt die CLI), winget-Paket `CloudDNA.RepoTailor`. Website statisch aus `website/` (Vorlage: RequestTailor), ohne Dritt-Inhalte, ohne Tracker; Hosting über GitHub Pages (Branch `gh-pages`), Domain `repotailor.com` (passt zum Bundle-Identifier `com.repotailor.desktop`). Das Binary enthält keine Website-Adresse und fragt nichts ab. Version 1.0.0 setzt der Release-Commit von H.

## Stränge

Jeder Strang ist ein eigener Branch (und Worktree). Er fasst nur die Pfade unter „Dateien“ an; die gemeinsamen Dateien (Befehlslisten in `build.rs`, `lib.rs`, Capability, `backend.ts` beider Seiten, `WRITE_COMMANDS`, Vertrag, `types.ts`, `mock.ts`, `extensions/index.ts`, `settings/pages.ts`, die Nähte in `sync.rs`, `scripts/check-all.sh`, `package.json`) setzt der Schnittstellen-Commit einmal vollständig.

| Strang | Repo, Branch | Inhalt | Dateien (nur diese) | Abhängig von |
| --- | --- | --- | --- | --- |
| A Git-Befehl einfügen | tailor-kit `w4/plan-command`; repotailor `wave4/a-gitcmd` | Zerlegen wie `sh`, Tabelle der unterstützten Formen (`SUPPORTED`: `switch`, `checkout`, `branch`, `merge`, `pull`, `push`, `fetch`, `remote`, `stash`, `revert`, `cherry-pick`, `reset`, `restore`, `tag`, `commit`, `rebase`, `add`, `rm --cached`, `clone`, `log`, `status`, `diff`, `show`, `blame` mit ihren gängigen Optionen), Erklärung je Option, Plan oder Probelauf, Ausführen als Operation, Rückrichtung `command_for` für jede `GitAction`, Naht `annotate`; Palette „Paste Git command…“ und das Einfügen einer Zeile `git …` in die Befehlspalette; Kit: der Plan-Dialog zeigt `GitPlan.command` | Kit: `packages/git-ui/src/wizards/**` (nur die Anzeige von `command`). RepoTailor: `crates/rpt-app/src/gitcmd.rs` (dazu `src/gitcmd/**`), `crates/rpt-app/tests/{gitcmd,gitcmd_compare}.rs`, `apps/desktop/src-tauri/src/gitcmd.rs`, `apps/desktop/src/wave4/gitcmd.ts`, `apps/ui/src/commands/mock/gitcmd.ts`, `apps/ui/src/gitcmd/**`, `apps/ui/src/extensions/gitcmd.ts`, `apps/dev/e2e/gitcmd.spec.ts` | Kit `w4/interfaces` getaggt (für `command`); Formen `rebase` und `push --force-with-lease` erst nach Welle 3 A und B |
| B Repo-Pflege | repotailor `wave4/b-maintenance` | Branch-Kandidaten (gemergt in den Standard-Branch, Upstream gelöscht, älter als N Tage), Aufräumen als eine Operation mit Probelauf, große Dateien in der Historie, Zustandsprüfung (`HEALTH_CHECKS`) mit Abhilfen; Ansicht „Repository maintenance“ | `crates/rpt-app/src/maintenance.rs` (dazu `src/maintenance/**`), `crates/rpt-app/tests/maintenance.rs`, `apps/desktop/src-tauri/src/maintenance.rs`, `apps/desktop/src/wave4/maintenance.ts`, `apps/ui/src/commands/mock/maintenance.ts`, `apps/ui/src/maintenance/**`, `apps/ui/src/extensions/maintenance.ts`, `apps/dev/e2e/maintenance.spec.ts` | – (geschützte Branches über `lease::protected`, Welle 3 B ist gemergt) |
| C Übungsgelände | repotailor `wave4/c-practice` | Sechs Lektionen als Daten, Aufbau der Übungs-Repositories, Prüfung jeder Aufgabe am Zustand, Fortschritt, Zurücksetzen, Entfernen; Ansicht „Practice“ mit Aufgabe, Hinweis, Lösung („So geht es auf der Kommandozeile“) | `crates/rpt-app/src/practice.rs` (dazu `src/practice/**`), `crates/rpt-app/tests/practice.rs`, `apps/desktop/src-tauri/src/practice.rs`, `apps/desktop/src/wave4/practice.ts`, `apps/ui/src/commands/mock/practice.ts`, `apps/ui/src/practice/**`, `apps/ui/src/extensions/practice.ts`, `apps/dev/e2e/practice.spec.ts` | Lektion `interactive-rebase`: Welle 3 A; `rescue-a-secret`: vorhanden (Welle 2 F) |
| D Team-Regeln | repotailor `wave4/d-team` | Parser und Prüfungen von `.repotailor.yml` (Schema unten), Nähte `adjust_plan`, `before_action`, `commit_template`, `protected_patterns`, `hooks`, `ai_allowed`; Freigabe der Hooks; `team_init`; Einstellungsseite „Team rules“, Verstöße im Commit-Formular | `crates/rpt-app/src/team.rs` (dazu `src/team/**`), `crates/rpt-app/tests/team.rs`, in `crates/rpt-app/Cargo.toml` nur die Zeile `saphyr`, in `crates/rpt-app/src/hooks.rs` nur der Aufruf von `team::hooks`, in `crates/rpt-app/src/lease.rs` nur der Aufruf von `team::protected_patterns`, in `crates/rpt-app/src/sync.rs` nur der Aufruf von `team::pull_request_template` in `create_pull_request`, `apps/desktop/src-tauri/src/team.rs`, `apps/desktop/src/wave4/team.ts`, `apps/ui/src/commands/mock/team.ts`, `apps/ui/src/team/**`, `apps/ui/src/extensions/team.ts`, `apps/ui/src/settings/team.ts`, `apps/dev/e2e/team.spec.ts` | – (Welle 3 B ist gemergt; der Aufruf gehört in `lease::patterns`, das `git::open` an `Repo::with_protected` gibt) |
| E KI-Basis | repotailor `wave4/e-ai` | Aufgaben `commit-message` und `explain` (Prompts `crates/rpt-app/prompts/*.md` im Format von `tk_ai::prompts`), Kontext aus Diff und Commit (maskiert, gekürzt), Einstellungen und Schlüssel, Vorschau, Lauf mit Ereignis `ai://event`, Abbruch, Richtlinie (Gerät je Repository, `.repotailor.yml`); Tests mit Aufzeichnungen; Oberfläche: „Suggest message“ im Commit-Formular, „Explain“ an Commit, Diff und Arbeitskopie, Seite „AI“ (Dialog des Kits) | `crates/rpt-app/src/ai.rs` (dazu `src/ai/**`), `crates/rpt-app/prompts/**`, `crates/rpt-app/tests/ai.rs`, `crates/rpt-app/tests/ai_recordings/**`, `apps/desktop/src-tauri/src/ai.rs`, `apps/desktop/src/wave4/ai.ts`, `apps/ui/src/commands/mock/ai.ts`, `apps/ui/src/ai/**`, `apps/ui/src/extensions/ai.ts`, `apps/ui/src/settings/ai.ts`, `apps/dev/e2e/ai.spec.ts`, `scripts/check-network.mjs` (Option `--with-ai`) | – (`ai_allowed` aus D: bis dahin immer `true`) |
| F CLI und MCP | repotailor `wave4/f-cli` | `repotailor` (Unterbefehle unten), `--json`, Exit-Codes, Bestätigung oder `--yes` für Schreibendes, Hilfe; `repotailor mcp [<pfad>]` mit den lesenden Werkzeugen unten, Maskierung, Bereich; Konfigurationsbeispiel für MCP-Clients | `crates/rpt-cli/**` | Unterbefehle von A, B, C, D, E rufen deren `rpt-app`-Funktionen (bis zum Strang `unsupported`); `--json`-Paritätstest je Unterbefehl, sobald der Strang da ist |
| G SAP-Plugins | repotailor `wave4/g-sap` | Plugin `sap` mit den Differn `cds`, `ui5-view`, `i18n`, `abapgit`; Bündeln; Fixtures (eigene, keine kopierten SAP-Beispiele) | `plugins/sap/**`, `plugins/dist/sap.wasm`, in `scripts/build-plugins.mjs` nur der Eintrag in `PLUGINS`, in `crates/rpt-plugins/src/bundled.rs` nur der Eintrag `sap`, `apps/ui/src/commands/mock/plugins.ts` (nur SAP-Beispiele), `apps/dev/e2e/sap.spec.ts` | – |
| H Auslieferung | repotailor `wave4/h-release` | Release-Skripte (macOS universal, signiert, notarisiert, gestapelt; Windows x64 und arm64, signiert), `SHA256SUMS`, Cask und winget-Manifeste aus Vorlagen, Website (Start, Download, Benchmark aus `perf/results.json` beider Plattformen, Dokumentation, Datenschutz), Dokumentation für Nutzer, Launch-Kit, öffentliches `README.md`, `RELEASING.md`, Release-Commit 1.0.0 | `scripts/release/**`, `packaging/**`, `website/**`, `launch/**`, `apps/desktop/src-tauri/tauri.release.conf.json`, `README.md`, `RELEASING.md`; im Release-Commit `version` in `Cargo.toml`, `tauri.conf.json` und den `package.json` | Benchmark-Seite und Gate: alle anderen Stränge und Welle 3 |

**Nähte (gesetzt im Schnittstellen-Commit):** `crates/rpt-app/src/sync.rs`: `Writer::plan` ruft nach `parking::adjust_plan` erst `team::adjust_plan` (D: geschützte Branches der Datei, Commits direkt auf geschützte, Branch-Namen) und dann `gitcmd::annotate` (A: `GitPlan.command`); `Writer::before_kit` ruft vor den Hooks `team::before_action` (D: Commit-Konvention, Signatur, Sign-off; ein `block` verhindert die Operation, bevor etwas geändert ist); `sync::config` fragt für `repotailor.commit.templatetext` zuerst `team::commit_template`. Alle Rümpfe behalten das heutige Verhalten. Desktop: `ai::setup` (Zustand der laufenden KI-Aufrufe, E) steht schon in `builder()` und tut bis zum Strang nichts.

**Reihenfolge der Kit-Merges:** zuerst `w4/interfaces` (dieser Commit, Tag `v0.4.0`; Zeiger anheben vom Koordinator oder in Strang A), dann `w4/plan-command` (A). Weitere Kit-Teile hat Welle 4 nicht.

## Der Schnittstellen-Commit

Branch `wave4/interfaces`, dazu Kit-Branch `w4/interfaces`. Inhalt (Einzelheiten in `CLAUDE.md`, Abschnitt „Öffentlicher Start“):

- **Kit `w4/interfaces`:** `GitPlan.command: Vec<String>` (serde `default`, leer nicht geschrieben) in `tk-git-types` und `command?: string[]` in `packages/git-ui/src/types.ts`. Das Kit füllt es nie selbst.
- **`rpt-app`:** Module `gitcmd` (A), `maintenance` (B), `practice` (C), `team` (D), `ai` (E): Typen, je ein Service-Trait, Rümpfe der Funktionen, die Desktop und CLI rufen (`AppError::coming(4, "X", …)`), Konstanten der Dateien, Schlüssel und Tags (getestet). Nähte in `sync.rs` (oben). `rpt-app` hängt von `tk-ai` ab.
- **`rpt-cli`:** neues Crate mit dem Binary `repotailor`: Unterbefehle als Liste (`COMMANDS`), Argumente mit `lexopt`, jeder Unterbefehl antwortet bis zu seinem Strang mit Exit-Code 2 und „not available yet (wave 4, strand X)“; `repotailor mcp` mit Protokollversionen, Werkzeugliste (`TOOLS`) und der Nachrichtenschleife als Rumpf.
- **Plugin `plugins/sap`:** Manifest mit den vier Differn, `Cargo.toml`, Rumpf, der jede Anfrage mit `error` beantwortet (fällt auf den Zeilen-Diff zurück); in `scripts/check-all.sh` (native Tests, `cargo deny`), noch nicht gebündelt.
- **Vertrag:** Fixtures aller neuen Typen in `contract.generated.ts`; die Typen des Kits für KI (`AiSettings`, `AiPreview`, `AiPolicy`, `AiEvent`, `AiUsage`) reicht `types.ts` aus `@tailor-kit/ai-ui/types` weiter.
- **Desktop:** je Strang `apps/desktop/src-tauri/src/<strang>.rs`, alle Befehle dreifach registriert und in `WAVE4_COMMANDS`; jeder antwortet `unsupported` mit „wave 4, strand X“. TypeScript-Seite `apps/desktop/src/wave4/<strang>.ts`.
- **UI:** `Backend` bekommt `gitCommand`, `maintenance`, `practice`, `team`, `ai`; Mock-Rümpfe `apps/ui/src/commands/mock/<strang>.ts`; `wave4Extensions` (je Strang eine Datei, Rumpf `null`); Einstellungsseiten `team`, `ai` (Rumpf `null`).
- **Auslieferung:** `scripts/release/config.mjs` (Artefaktnamen, Ziele, Namen der Umgebungsvariablen, Signatur-Identität; keine Geheimnisse) mit Test.
- **Abnahme-Gerüste:** `crates/rpt-app/tests/wave4_gate.rs` und `apps/dev/e2e/wave4-gate.spec.ts`, übersprungen, benannt nach den Punkten unten.

### Undo-Klassen der neuen Befehle

Regel wie in Welle 3: was Refs, Index, Arbeitsdateien oder `.git/config` ändert, läuft über `rpt_app::undo::record` und hat Klasse `Log`; App-eigene Einstellungen `Inverse`; Löschen mit Kopie `Trash`. Lesen, Probeläufe, Vorschauen und KI-Aufrufe (sie ändern nichts) stehen in `READ_ONLY`.

| Strang | Lesen und Probelauf (`READ_ONLY`) | Schreiben (Klasse) |
| --- | --- | --- |
| A | `gitcmd_parse`, `gitcmd_plan` (Plan oder `DryRun`), `gitcmd_command_for` | `gitcmd_run` (`Log`; die Operation trägt den Tag der Aktion, nicht des Einfügens) |
| B | `maintenance_branches`, `maintenance_large_files`, `maintenance_health`, `maintenance_cleanup_plan` (`DryRun`) | `maintenance_cleanup` (`Log`) |
| C | `practice_lessons`, `practice_progress` | `practice_start` (`Inverse`: legt ein neues Repository an und öffnet es, wie `repos_init`), `practice_reset` (`Log`), `practice_remove` (`Trash`: der Ordner wandert in den Papierkorb) |
| D | `team_rules`, `team_check_commit` | `team_trust_hooks` (`Inverse`), `team_init` (`Log`: neue Arbeitsdatei) |
| E | `ai_settings`, `ai_has_key`, `ai_has_profile_key`, `ai_policy`, `ai_preview`, `ai_run`, `ai_cancel` | `ai_set_settings`, `ai_delete_key`, `ai_set_profile_key`, `ai_delete_profile_key`, `ai_set_device_opt_out`, `ai_confirm_preview` (alle `Inverse`) |

### `.repotailor.yml`, Schema Version 1

```yaml
version: 1
protected:
  branches: [main, "release/*"]     # kommen zu .git/repotailor/config hinzu
  direct_commits: warn              # off | warn | block: Commits direkt auf geschützte Branches
commits:
  convention: conventional          # none | conventional (Conventional Commits 1.0.0)
  level: block                      # off | warn | block, für alle Commit-Regeln
  types: [feat, fix, docs, refactor, test, chore]
  scopes: []                        # leer: jeder Scope
  subject_max: 72
  issue: "[A-Z]+-[0-9]+"            # Muster, das in der Nachricht vorkommen muss
  signoff: true                     # Signed-off-by: wie git commit -s
  signed: false                     # Commit muss signiert sein
branches:
  pattern: "(feature|fix|release)/[a-z0-9._-]+"
  level: warn
templates:
  commit: .github/commit_template.txt
  pull_request: .github/pull_request_template.md
hooks:                              # laufen erst nach Freigabe
  pre-commit: ["npm run lint"]
  commit-msg: []
ai:
  enabled: true                     # false: KI für dieses Repository aus
```

Muster sind reguläre Ausdrücke ohne Rückbezüge (Crate `regex`, schon im Baum über `tk-scan`), verankert am Anfang und Ende. Pfade sind relativ zur Wurzel des Arbeitsbaums.

### `repotailor` (CLI) und `repotailor mcp`

| Unterbefehl | Strang | Schreibt |
| --- | --- | --- |
| `status`, `log [--limit n]`, `show <rev>`, `branches` | F (Lesepfad `git::read`) | – |
| `timeline`, `snapshot`, `restore <punkt>`, `undo`, `redo` | F (Welle 2) | `snapshot`, `restore`, `undo`, `redo` |
| `radar` | F (Welle 2, D) | – |
| `explain-command "<git …>"`, `run "<git …>"` | A | `run` |
| `maintenance [branches\|large-files\|health]`, `maintenance cleanup <branch…>` | B | `cleanup` |
| `practice [list\|start <lektion>\|progress]` | C | `start` |
| `rules [show\|check --message <text>\|--message-file <f>]` | D | – (als `commit-msg`-Hook und in einer CI nutzbar) |
| `ai commit-message`, `ai explain <rev>` | E | – (zeigt erst, was gesendet wird; `--yes` sendet ohne Rückfrage) |
| `mcp [<pfad>]`, `version`, `help` | F | – |

MCP-Werkzeuge (alle lesend): `repo_status`, `log`, `show_commit`, `diff`, `blame`, `branches`, `search_history`, `timeline`, `conflict_forecast`, `explain_command`, `team_rules`, `maintenance_report`.

## Abnahme

### Strang A – Git-Befehl einfügen

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| A-1 | Zerlegen wie `sh` (einfache und doppelte Anführungszeichen, Backslash, Kommentare); Zeilen, `&&` und `;` ergeben mehrere Befehle; `\|`, `>`, `<`, `$(…)`, Backticks, `git -C`, `-c key=val` und Aliase werden mit Grund abgelehnt; nichts wird je ausgeführt | `cargo test -p rpt-app --test gitcmd` | ☑ |
| A-2 | Jede Form der Tabelle `SUPPORTED` ergibt den erwarteten `CommandStep`, jede ihrer Optionen eine Erklärung in einfachen Worten; eine unbekannte Option nennt genau diese Option | `cargo test -p rpt-app --test gitcmd` | ☑ |
| A-3 | **Vergleich:** für jede Form mit `exact: true` ergibt Ausführen in RepoTailor auf einer Kopie dieselben Refs, denselben Index und dieselben Arbeitsdateien wie dieselbe Zeile in echtem `git` auf der anderen Kopie (Fixture mit Branches, Tags, Remote, Stash, Konflikt); jede Form mit `exact: false` nennt den Unterschied in `difference` | `cargo test -p rpt-app --test gitcmd_compare` | ☑ |
| A-4 | Jeder Lauf ist eine Operation mit Schnappschuss davor und Undo; umschreibende Formen (`reset --hard`, `rebase`, `commit --amend`, `branch -D`, `push --force-with-lease`) zeigen vorher den Probelauf; `push --force` ohne Lease wird abgelehnt mit dem Hinweis auf `--force-with-lease` | `cargo test -p rpt-app --test gitcmd` | ☑ |
| A-5 | Rückrichtung: `command_for` kennt jede `GitAction` (erschöpfendes `match`); `parse(command_for(a))` ergibt wieder `a` für alle Aktionen der Fixtures; `Writer::plan` füllt `GitPlan.command` | `cargo test -p rpt-app --test gitcmd` | ☑ |
| A-6 | Kit: der Plan-Dialog zeigt `command` als „Git command“ (kopierbar), ohne `command` nichts | `npm test -w packages/git-ui` im Kit | ☑ |
| A-7 | Oberfläche: „Paste Git command…“ und eine Zeile `git …` in der Befehlspalette zeigen Erklärung, Plan oder Probelauf, Ausführen, dann ⌘/Strg+Z; Nicht-Unterstütztes erklärt sich und bietet „Copy“ | Playwright `gitcmd.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |

### Strang B – Repo-Pflege

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| B-1 | Kandidaten: gemergt gleich `git branch --merged <standard>`, Upstream gelöscht gleich `: gone]` in `git branch -vv`, alt nach Commit-Zeit der Spitze; geschützte (Welle 3 B und `.repotailor.yml`), ausgecheckte (jeder Worktree) und der aktuelle Branch stehen unter `kept` mit Grund | `cargo test -p rpt-app --test maintenance` (Vergleich mit echtem `git`) | ☑ |
| B-2 | Aufräumen ist eine Operation: Probelauf nennt jeden Branch und seine Commits, die auf keinem anderen liegen; Ausführen löscht genau die gewählten; Undo stellt alle mit derselben Spitze wieder her | `cargo test -p rpt-app --test maintenance` | ☑ |
| B-3 | Große Dateien: jede Blob über der Schwelle, erreichbar von einem Ref außerhalb `refs/repotailor/`, mit Pfad, Größe, erstem Commit, „in HEAD“ und „über LFS“; gleich der Liste aus `git rev-list --objects --all` und `git cat-file --batch-check` | `cargo test -p rpt-app --test maintenance` | ☑ |
| B-4 | Zustandsprüfung: jede Prüfung aus `HEALTH_CHECKS` hat eine Fixture, die sie auslöst, und eine, die es nicht tut; Prüfen ändert kein Byte in `.git` | `cargo test -p rpt-app --test maintenance` | ☑ |
| B-5 | Oberfläche: Ansicht „Repository maintenance“ (Branches, große Dateien, Zustand) mit Probelauf, Aufräumen, ⌘/Strg+Z und den Abhilfen | Playwright `maintenance.spec.ts` auf dem Mock, Vorführung | ◐ (Playwright grün, Vorführung offen) |

### Strang C – Übungsgelände

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| C-1 | Jede der sechs Lektionen baut ihr Repository ohne `git` und ohne Netz; `git fsck` sauber; `git status` und `git log --graph --all` zeigen den beschriebenen Anfangszustand | `cargo test -p rpt-app --test practice` | ☑ |
| C-2 | Jede Aufgabe gilt als gelöst, wenn sie mit echtem `git` auf der Kommandozeile gelöst ist, und ebenso, wenn sie mit RepoTailors Aktionen gelöst ist; ungelöst bleibt sie offen | `cargo test -p rpt-app --test practice` | ☑ |
| C-3 | Fortschritt in `.git/repotailor/practice.json`; Zurücksetzen ist eine Operation mit Undo; Entfernen legt den Ordner in den Papierkorb und schließt den Tab | `cargo test -p rpt-app --test practice` | ☑ |
| C-4 | Oberfläche: Lektion wählen, Aufgabe mit Hinweis und „So geht es auf der Kommandozeile“, erledigt-Haken ohne Neuladen; die Lektionen `first-commit` und `merge-conflict` ganz durchgespielt | Playwright `practice.spec.ts` auf dem Mock | ☑ |
| C-5 | Jede Lektion ist in höchstens 10 Minuten von jemandem ohne Git-Erfahrung lösbar | Vorführung | ☐ |

### Strang D – Team-Regeln

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| D-1 | Parser: Schema 1 vollständig; unbekannte Schlüssel als Warnung mit Zeile; fehlerhaftes YAML als Problem mit Zeile, die Regeln gelten dann nicht; neuere `version` wird ignoriert mit Hinweis; Lesen ändert nichts | `cargo test -p rpt-app --test team` | ☑ |
| D-2 | Geschützte Branches der Datei kommen hinzu und lassen sich lokal nicht aufheben; Force-Push und Rebase veröffentlichter Commits dort blockiert; `direct_commits: block` blockiert den Commit mit Grund „.repotailor.yml“ | `cargo test -p rpt-app --test team` | ☑ |
| D-3 | Commit-Regeln (Conventional Commits mit Typen und Scopes, Länge, Issue-Muster, Sign-off, Signatur) mit `warn` und `block`; die App, `team_check_commit` und `repotailor rules check` kommen zum selben Ergebnis (Exit-Code 1 bei `block`) | `cargo test -p rpt-app --test team`, `cargo test -p rpt-app --test team_probe`, `cargo test -p rpt-cli` | ☑ (Signatur-Sonde verdrahtet, App und CLI) |
| D-4 | Vorlagen: die Commit-Vorlage der Datei hat Vorrang vor `commit.template`; die PR-Vorlage füllt „Create pull request…“ | `cargo test -p rpt-app --test team` | ☑ |
| D-5 | Hooks aus der Datei laufen wie Git-Hooks (Reihenfolge, Ausgabe aus Welle 3 F) erst nach Freigabe; ein geänderter Abschnitt braucht eine neue; ohne Freigabe nennt ein Hinweis die Befehle; Klonen und Öffnen führen nie etwas aus | `cargo test -p rpt-app --test team` | ☑ |
| D-6 | Branch-Namen gegen `branches.pattern` (`warn`/`block`) beim Anlegen | `cargo test -p rpt-app --test team` | ☑ |
| D-7 | Oberfläche: Seite „Team rules“ (Regeln, Probleme mit Zeile, Freigabe der Hooks, „Create .repotailor.yml…“), Verstöße im Commit-Formular vor dem Commit | Playwright `team.spec.ts` auf dem Mock | ☑ |

### Strang E – KI-Basis

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| E-1 | Prompts `commit-message` und `explain` als Dateien im Format von `tk_ai::prompts`; eine Änderung des Texts ohne neue `version` lässt einen Test scheitern (Prüfsumme je Version in den Aufzeichnungen) | `cargo test -p rpt-app --test ai` | ☑ |
| E-2 | Aufzeichnungen: je Prompt-Version mindestens fünf Fälle (`tests/ai_recordings/<prompt>-v<n>/`): Repository-Zustand → erwarteter maskierter Aufruf (byte-gleich) → aufgezeichnete Antwort → erwartetes Ergebnis; die Test-Transport-Attrappe lehnt jeden nicht aufgezeichneten Aufruf ab, kein echter KI-Aufruf | `cargo test -p rpt-app --test ai` | ☑ |
| E-3 | Maskierung: Funde von `tk-scan` im Diff und alle Geheimnisse im Bereich (gespeicherte Zugangsdaten, Tokens) verlassen das Gerät nie; die Vorschau zeigt genau den Aufruf; beim ersten Aufruf eines Profils muss sie bestätigt werden | `cargo test -p rpt-app --test ai` (gepflanzte Geheimnisse) | ☑ |
| E-4 | Nichts wird ohne den Nutzer angewandt: die Nachricht landet im Formular, die Erklärung ist Text; kein `ai_*`-Befehl ändert das Repository | `cargo test -p rpt-app --test ai`, `npm test -w apps/desktop` | ☑ |
| E-5 | Alle Anbieter des Kits einstellbar; Schlüssel nur im Schlüsselbund, nie in Dateien, Protokollen oder Fehlern; aus je Gerät und Repository, aus über `ai.enabled: false` | `cargo test -p rpt-app --test ai` | ☑ (`ai.enabled: false` Ende zu Ende geprüft) |
| E-6 | Netz: mit eingerichtetem Anbieter nur dessen Host, ohne keiner (`check-network.mjs --with-ai` gegen einen Anbieter-Stub auf Loopback) | `node scripts/check-network.mjs --with-ai <url>` (Release-Build) | ☐ |
| E-7 | Oberfläche: „Suggest message“ im Commit-Formular (Streaming, Abbrechen), „Explain“ an Commit, Diff und Arbeitskopie, Vorschau-Dialog, Seite „AI“ | Playwright `ai.spec.ts` auf dem Mock (aufgezeichnete Antworten), Vorführung mit eigenem Schlüssel | ◐ (Playwright grün, Vorführung mit eigenem Schlüssel offen) |

### Strang F – CLI und MCP

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| F-1 | `repotailor --help`, `--version`, jeder Unterbefehl mit `--help`; Exit-Codes 0 (gut), 1 (abgelehnt oder Regelverstoß), 2 (falscher Aufruf oder nicht verfügbar) | `cargo test -p rpt-cli` | ☑ |
| F-2 | **Parität:** `--json` jedes Unterbefehls ist byte-gleich mit dem serde-JSON derselben `rpt-app`-Funktion, die der Tauri-Befehl ruft (Tabelle `PARITY` im Crate) | `cargo test -p rpt-cli --test parity` | ☑ |
| F-3 | Schreiben: Plan im Terminal, Bestätigung oder `--yes`, sonst nichts; jede Schreibaktion ist eine Operation mit Quelle `cli`, sichtbar in der Zeitleiste der App und dort rückgängig zu machen; Identität und Signatur des Profils wie in der App | `cargo test -p rpt-cli` | ☑ (Profil und Signatur geschlossen) |
| F-4 | MCP: `initialize` mit den drei Protokollversionen, `tools/list` (jedes Werkzeug `readOnlyHint: true`, Eingabe-Schema), `tools/call` mit `structuredContent`; Pfade außerhalb des Repositorys abgelehnt; Geheimnisse maskiert; nach jedem Werkzeug ist `.git` byte-gleich | `cargo test -p rpt-cli --test mcp` | ☑ |
| F-5 | MCP mit einem echten Client (Claude Code oder Claude Desktop, Konfiguration aus der Dokumentation) liest Status, Log und Konflikt-Prognose | Vorführung | ☐ |
| F-6 | Kein Netz aus CLI und MCP außer dem Git-Host (nur `run` mit `fetch`, `pull`, `push`) und dem KI-Anbieter (`ai`) | `ci/canary/run.sh`, `cargo test -p rpt-cli` (Transport-Attrappe) | ☑ |

### Strang G – SAP-Plugins

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| G-1 | `cds`: `namespace`, `using`, `entity`, `type`, `aspect`, `service`, `extend`, Elemente, Annotationen (`@…`), Assoziationen und Kompositionen als Knoten; reine Umformatierung `reformatted`, verschobene Elemente `moved` | `cargo test` in `plugins/sap` (Fixtures) | ☑ |
| G-2 | `ui5-view` (`*.view.xml`, `*.fragment.xml`): Baum der Controls mit Adresse über `id` (sonst Pfad), Attribute und Bindungen geändert, Namensräume aufgelöst, Formatierung ignoriert | `cargo test` in `plugins/sap` | ☑ |
| G-3 | `i18n` (`i18n*.properties`): je Schlüssel hinzugefügt, entfernt, geändert, verschoben; `\uXXXX`, Fortsetzungszeilen und Kommentare richtig | `cargo test` in `plugins/sap` | ☑ |
| G-4 | `abapgit`: Objekt-Metadaten `*.<typ>.xml` (`asx:abap`/`asx:values`) als Struktur mit sprechenden Namen; ABAP-Quellen `*.abap` als Blöcke (`CLASS`, `METHOD`, `FORM`, `FUNCTION`, `MODULE`), Groß-/Kleinschreibung der Schlüsselwörter und Pretty-Printer-Änderungen `reformatted` | `cargo test` in `plugins/sap` | ☑ |
| G-5 | API v1 eingehalten (keine Imports, Fuel, Rückfall auf Zeilen-Diff); gebündelt und reproduzierbar; Lizenzen innerhalb der Allowlist | `node scripts/build-plugins.mjs --check`, `cargo deny` in `plugins/sap`, `cargo test -p rpt-plugins` | ☑ |
| G-6 | Oberfläche: SAP-Dateien zeigen „Structure“ als Vorgabe, „Lines“ bleibt wählbar | Playwright `sap.spec.ts` auf dem Mock, Vorführung an einem CAP-, einem UI5- und einem abapGit-Repository | ◐ (Playwright grün, Vorführung offen) |

### Strang H – Auslieferung

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| H-1 | macOS: `node scripts/release/macos.mjs` baut die universelle App, signiert App, `repotailor` und DMG (Hardened Runtime, Zeitstempel), notarisiert, staplet; `codesign --verify --deep --strict`, `spctl --assess --type execute`, `xcrun stapler validate` bestehen | Lauf des Skripts auf diesem Mac | ☐ |
| H-2 | Windows: `node scripts/release/windows.mjs` baut NSIS für x64 und arm64, signiert Installer, App und `repotailor.exe`; `signtool verify /pa` besteht | Handschritt des Projektverantwortlichen auf Windows | ☐ |
| H-3 | Keine automatische Aktualisierung: kein Updater-Plugin, keine Update-Adresse, keine Versionsabfrage in Binary, Bundle und Capability; keine CloudDNA-Adresse | `node scripts/check-no-vendor-hosts.mjs`, `node --test scripts/release/*.test.mjs` | ☐ |
| H-4 | Homebrew: Cask aus dem Release erzeugt (Version, SHA-256), `brew audit --cask --strict` sauber, `brew install --cask clouddnagmbh/tap/repotailor` installiert App und `repotailor` | Lauf auf einem frischen macOS-Benutzer | ☐ |
| H-5 | winget: Manifeste erzeugt, `winget validate` sauber, `winget install --manifest` installiert; die Einreichung bei `microsoft/winget-pkgs` ist Handschritt | Lauf auf Windows | ☐ |
| H-6 | Website: Start, Download, Benchmark, Dokumentation, Datenschutz; keine Anfrage an Dritte (Test lehnt externe `src`/`href` außer Links auf github.com ab); die Benchmark-Seite zeigt jede Metrik aus `perf/budgets.toml` mit Budget und Messwert für macOS und Windows (der schlechtere zählt); fehlt eine, scheitert der Bau | `node scripts/release/website.mjs --check` | ☐ |
| H-7 | Dokumentation für Nutzer: Installation, erster Commit, Undo und Zeitmaschine, Probelauf und Radar, CLI, MCP (mit Konfigurationsbeispiel), Team-Regeln, KI und Datenschutz, Plugins und SAP, Umstieg (aus der Umsteiger-Checkliste) | Durchsicht | ☐ |
| H-8 | Launch-Kit: Release Notes, Checkliste, Beiträge für SAP Community, Hacker News, LinkedIn (`launch/`) | Durchsicht | ☐ |
| H-9 | Öffentlich bereit: `gitleaks` über die ganze Historie sauber; `docs/KONZEPT.md`, `docs/IMPLEMENTIERUNG.md`, Preise und Pro-Pläne nie in der Historie; alle Lizenzköpfe; `README.md`, `LICENSE`, `NOTICE`, `TRADEMARKS.md`, `CONTRIBUTING.md` für ein öffentliches Repository | `gitleaks git --log-opts=--all`, `git log --all -- docs/KONZEPT.md docs/IMPLEMENTIERUNG.md` leer, `node scripts/check-license-headers.mjs` | ☐ |

### Querschnitt (Schnittstelle und Gate)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| W4-1 | Vertrag Rust ↔ TypeScript für alle neuen Typen | `cargo test -p rpt-app --test contract`, `npm run check -w apps/ui` | ☑ (Schnittstellen-Commit) |
| W4-2 | Jeder neue Befehl dreifach registriert und in `COMMANDS`; jeder schreibende mit Klasse in `WRITE_COMMANDS` | `npm test -w apps/desktop` | ☑ (Schnittstellen-Commit) |
| W4-3 | Jeder schreibende Befehl der Klasse `Log` (auch aus der CLI) hinterlässt genau einen Protokolleintrag mit Schnappschuss davor; sein Undo ergibt den Stand davor | `cargo test -p rpt-app --test wave4_gate`, `cargo test -p rpt-cli --test wave4_gate` | ☑ (4 `Log`-Befehle, 15 einfügbare Schreibformen, CLI `run` und `maintenance cleanup`; keine Abweichung, siehe „Ergebnisse“) |
| W4-4 | Lizenzgrenze: keine Bezahlfunktion, keine Lizenzprüfung, keine Pro-Platzhalter, kein Login; keine Lizenz außerhalb der Allowlist (neue Crates: Liste unten) | `cargo deny --all-features check` (auch `plugins/*`), `npm run check:licenses`, Durchsicht | ☑ (Durchsicht auch von `website/`, `launch/`, `packaging/`: kein Skript, kein Tracker, keine Fremdressource außer Links auf GitHub, keine Preise, kein Login; `public-ready.mjs` bereit) |
| W4-5 | **Netz:** außer zum Git-Host und zum eingerichteten KI-Anbieter keine Verbindung, auch nicht beim ersten Start, im Übungsgelände und aus CLI und MCP | `node scripts/check-network.mjs` (leeres Profil, `--with-repo`, `--with-ai`) auf dem Release-Build, `ci/canary/run.sh` | ◐ (leeres Profil, `--with-repo`, `--with-ai`, Kanarien grün, CLI und MCP ohne Netz bewiesen; nur mit `--allow-unpainted` (Bildschirm gesperrt), Windows offen, siehe „Vorführungen von Hand“) |
| W4-6 | **Budgets:** alle Metriken aus `perf/budgets.toml` gemessen und gehalten auf macOS und Windows, ohne `pending`, Release-Gates auf ruhiger Maschine; auf der Website sichtbar (H-6) | `node scripts/check-perf-budgets.mjs --require-all --release` je Plattform | ☐ (nicht hier: ruhige Maschine, beide Plattformen; `pending` und H fehlen) |
| W4-7 | **Gate vorgeführt** auf frischem macOS und frischem Windows (neuer Benutzer oder VM, kein `git`, keine Entwicklerwerkzeuge): Download von der Website, Installation (DMG bzw. Installer; zusätzlich `brew` und `winget`), Start ohne Warnung von Gatekeeper (macOS) bzw. mit signiertem Herausgeber (Windows), Repository über HTTPS klonen, Datei ändern, erster Commit, ⌘/Strg+Z, `repotailor status` im Terminal; während des ganzen Laufs der Netz-Mitschnitt aus W4-5 | Vorführung von Hand | ☐ (Vorführung von Hand) |
| W4-8 | Umsteiger-Checkliste bleibt vollständig grün; `scripts/check-all.sh` grün | Durchsicht, lokales Gate | ◐ (`scripts/check-all.sh` grün auf macOS inkl. Playwright, Checkliste ergänzt; Windows-Prüfungen von Hand) |

## Neue Crates in Welle 4 (W4-4)

Vergleich von `Cargo.lock` gegen `f77dd75` (Vorgänger des Schnittstellen-Commits `c18bca7`); alle innerhalb der Allowlist, **keine Ausnahme nötig**, `deny.toml` und `scripts/npm-license-exceptions.json` unverändert.

| Crate | Lizenz | Wozu |
| --- | --- | --- |
| `rpt-cli` | Apache-2.0 | CLI `repotailor` und MCP-Server (F) |
| `tk-ai` (Kit) | Apache-2.0 | KI-Anbieter, Maskierung, Prompts (E) |
| `lexopt` 0.3.2 | MIT | Argumente der CLI (F) |
| `saphyr` 0.4.1, `saphyr-parser` 0.4.1 | MIT OR Apache-2.0 | `.repotailor.yml` (D) |
| `hashlink` 0.12.2, `arraydeque` 0.5.1, `ordered-float` 5.5.1 | MIT OR Apache-2.0 / MIT/Apache-2.0 / MIT | von `saphyr` |

Der eigene Workspace `plugins/sap` (G): `repotailor-plugin-sap` und `rpt-plugin-sdk` (Apache-2.0), `quick-xml` 0.42.0 (MIT), dazu die schon bekannten `serde`, `serde_json`, `itoa`, `memchr` (Unlicense OR MIT), `zmij` (MIT) und die Hilfen des Derive-Makros (`syn`, `quote`, `proc-macro2`, `unicode-ident`: MIT OR Apache-2.0, Unicode-3.0). npm: nur `@tailor-kit/ai-ui` (Workspace-Paket des Kits) neu in `apps/ui`. Läufe: `cargo deny --all-features check` im Workspace und in `plugins/{lockfile,sap,structure}` ok (nur die Warnung „unmatched license exception“ in den Plugins), `npm run check:licenses` ok (120 Pakete), `node scripts/check-license-headers.mjs` ok (529 Dateien). Durchsicht nach Bezahlfunktion, Lizenzprüfung, Pro-Platzhaltern und Login in `apps/`, `crates/`, `scripts/`, `README.md`: keine; die einzigen Treffer sind Kommentare, die auf die Pro-Distribution verweisen (`apps/desktop/src-tauri/{src/lib.rs,Cargo.toml}`, `crates/rpt-cli/src/{lib,mcp}.rs`: „schreibende Werkzeuge sind Pro“), und „login“ als Branch-Name in Testdaten.

## Budgets

Welle 4 bringt keine neue Metrik. Das Gate verlangt alle vorhandenen gemessen (W4-6), also auch `rebase_100` ohne `pending` (Welle 3, A) und die Release-Gates `cold_start` und `idle_memory` auf beiden Plattformen. Die neuen Funktionen dürfen keine bestehende Messung verschlechtern; insbesondere lädt die App beim Start weder KI-Einstellungen noch Lektionen noch Plugins, die sie nicht braucht.

## Lizenzen der Kandidaten (geprüft 27.11.2026 mit `cargo info` gegen `deny.toml`)

Alle gewählten innerhalb der Allowlist; **keine Ausnahme nötig**. Taucht beim Bau eine Abhängigkeit außerhalb auf, entscheidet der Projektverantwortliche (der Strang meldet, trägt nichts ein).

| Zweck | Crate (Version) | Lizenz | Entscheidung |
| --- | --- | --- | --- |
| Argumente der CLI | `lexopt` 0.3.2 | MIT | gewählt (wie `rt`, keine Abhängigkeiten) |
| Argumente, Alternative | `clap` 4.6 | MIT OR Apache-2.0 | nicht gewählt (Startzeit) |
| MCP-SDK | `rmcp` 3.12 | Apache-2.0 | nicht gewählt (Entscheidung 8); MCP über `serde_json` |
| YAML für `.repotailor.yml` | `saphyr` 0.4.1 | MIT OR Apache-2.0 | gewählt (wie Plugin `structure`) |
| YAML, Alternativen | `yaml-rust2` 0.13 (MIT OR Apache-2.0); `serde_yaml` 0.9.34 (veraltet, „+deprecated“); `serde_yml` 0.0.13 (veraltet, nur noch Weiterleitung) | – | nicht gewählt |
| Muster in Team-Regeln | `regex` (schon im Baum) | MIT OR Apache-2.0 | gewählt |
| KI | `tk-ai` (Kit) | Apache-2.0 | gewählt; Abhängigkeiten `bytes`, `futures-core`, `url`, `web-time` innerhalb |
| Updater | `tauri-plugin-updater` 3.0.0-alpha (Apache-2.0 OR MIT) | – | **entfällt** (Entscheidung 3) |
| SAP-Plugin | `quick-xml` 0.42 (MIT), `rpt-plugin-sdk`, `serde_json` | innerhalb | gewählt; CDS, ABAP und `.properties` von Hand |

## Bewusst ausgelassen (Arbeitsregel 5)

- Automatische Aktualisierung und jede Versionsabfrage (nie, Entscheidung 3); GPG-signierte Prüfsummen; Mac App Store und Microsoft Store; offizielles `homebrew/cask` (später, wenn das Projekt die Bekanntheitsregeln erfüllt); Linux.
- Branches auf dem Git-Host löschen, `git fetch --prune` als eigene Aufräumaktion, `git gc`/Repack, große Dateien aus der Historie entfernen oder nach LFS migrieren.
- Eingefügte Befehle mit Pipes, Umleitungen oder Variablen; `git bisect`, `git worktree`, `git submodule`, `git config` als einfügbare Formen (die Ansichten dafür gibt es).
- Weitere KI-Aufgaben (Pro, Welle 5), MCP schreibend (Pro, Welle 6), KI-Erklärung eines eingefügten Befehls (die Erklärung von A ist deterministisch).
- Bearbeiten von `.repotailor.yml` in der App (nur Anlegen); Regeln für PR-Titel, Reviewer, CI.
- Merger in den SAP-Plugins (i18n, CDS), Struktur-Diff von `manifest.json` über das JSON hinaus, BSP/Web-Dynpro-Objekte.
- Lektionen über die sechs hinaus, Übersetzungen der Oberfläche (Englisch bleibt die einzige Sprache), Shell-Vervollständigung für `repotailor`.

## Handschritte des Projektverantwortlichen

Keine offene Entscheidung blockiert den Start der Stränge. Für das Gate braucht es diese Handschritte:

1. Notarisierungsprofil anlegen: `xcrun notarytool store-credentials <profil>`; Name als `RPT_NOTARY_PROFILE` (H-1).
2. Windows: Zertifikat im Speicher des Build-Rechners, Fingerabdruck als `RPT_WINDOWS_CERT_THUMBPRINT`; Lauf von `scripts/release/windows.mjs` und Vorführung (H-2, W4-7). Bei einem OV-Zertifikat zeigt SmartScreen anfangs eine Warnung, bis Reputation besteht.
3. Repository `clouddnagmbh/homebrew-tap` anlegen; die Einreichung bei `microsoft/winget-pkgs` unter dem Konto der Firma (H-4, H-5).
4. Domain `repotailor.com` registrieren, DNS auf GitHub Pages, Branch `gh-pages` freigeben (H-6).
5. Nach H-9: `clouddnagmbh/repotailor` öffentlich schalten, Release `v1.0.0` aus dem Entwurf veröffentlichen, Launch-Beiträge absenden (H-8). Erst ab hier gilt „veröffentlicht“.

## Ergebnisse (W4-3 bis W4-8, Querschnitt)

Stand 27.11.2026 auf `wave4/close` (auf `wave4/follow-ups`).

- **W4-3 ☑.** `crates/rpt-app/tests/wave4_gate.rs` läuft über alle vier `Log`-Befehle von Welle 4 (`gitcmd_run`, `maintenance_cleanup`, `practice_reset`, `team_init`; der Test scheitert, wenn die Tabelle wächst oder schrumpft): genau ein Eintrag im Protokoll, Schnappschuss davor, als Undo angeboten, Undo gibt den Stand davor (Zeuge: `witness`, echtes `git`). `gitcmd_run` läuft über 15 einfügbare Schreibformen (`switch -c`, `checkout`, `branch`, `branch -D`, `tag`, `merge`, `revert`, `cherry-pick`, `reset --hard`, `stash`, `rebase`, `commit --amend`, `add`, `restore --staged`, `push`); jeder Plan (mit Probelauf) ändert kein Byte in `.git`, auch nicht im Objektspeicher. Die übrigen Wave-4-Schreibbefehle sind `Inverse` (KI-Einstellungen, Hooks-Freigabe, `practice_start`) oder `Trash` (`practice_remove`), nicht `Log`; auch das prüft ein Test. `crates/rpt-cli/tests/wave4_gate.rs`: `repotailor run "git switch -c …"`, `run "git tag …"` und `maintenance cleanup` je mit Quelle `cli`, genau ein Eintrag mit Schnappschuss, Ablehnen ändert nichts, `repotailor undo` gibt den Stand davor.
- **W4-4 ☑** (Crates und Läufe: Abschnitt oben).
- **W4-5 ◐.** Release-Build von `main` (2b8b013 mit „opening a repository no longer loops between SSH and profiles“; der erste Build davor stürzte beim Öffnen eines Repositorys ab, seine Läufe zählen nicht): `check-network.mjs` mit leerem Profil bestanden (0 Verbindungen mit Gegenstelle); `--with-repo` (https-Remote github.com) bestanden, die eine Verbindung ging an github.com:443 (der Hintergrund-Fetch); `--with-repo … --with-ai` (Anbieter-Stub auf Loopback) bestanden: der Anbieter bekam 1 Anfrage, sonst nichts. Alle drei wegen gesperrten Bildschirms nur mit `--allow-unpainted` (die Oberfläche zeichnete nicht; geprüft sind die gestarteten Prozesse, der Aufruf kam trotzdem an). `ci/canary/run.sh` bestanden. CLI und MCP: `repotailor status|log|branches|timeline|radar|rules show|maintenance health|explain-command` und `repotailor mcp` (`initialize`, `tools/list`, `tools/call repo_status|log`) laufen unter `sandbox-exec (deny network*)` (die Sperre ist mit `curl` gegen einen lokalen Server als wirksam geprüft) mit Exit 0 und Antwort; `rpt-cli` hat keine eigene Netzabhängigkeit (nur `run` und `ai` sind als `network` markiert, getestet in `cli.rs`). Offen: dieselben Läufe ohne `--allow-unpainted` (Bildschirm entsperrt) und auf Windows.
- **W4-6 und W4-7 ☐:** Handschritte, siehe unten. Strang H ist gemergt (`website/`, `launch/`, `packaging/`, `scripts/release/`); seine Punkte mit echter Signatur, Notarisierung und Veröffentlichung bleiben Vorführung von Hand.
- **W4-8 ◐.** Umsteiger-Checkliste um die Zeilen von Welle 4 ergänzt (`docs/UMSTEIGER-CHECKLISTE.md`); `scripts/check-all.sh` (vollständig, mit Playwright) grün, Exit 0, auf `wave4/close` über `main` 2b8b013. Zwei Läufe scheiterten an `wave2_gate` (`w2_3_…`), siehe Befund unten (behoben).

## Befunde

- Keine Abweichung des Undo in den `Log`-Befehlen: `UNDO_NOT_EXACT` in `wave4_gate.rs` ist leer.
- `git push` auf `main` ist als eingefügte Form nicht rückgängig zu machen (Entscheidung vom 27.11.2026: Push-Undo auf `main`/`master`/`release/*` nur mit `repotailor.undoProtectedPush`). Der Test läuft die Form deshalb auf `feature`; die Ablehnung auf `main` prüft `undo_sync`.
- Leere `.git`-Prüfung der Pläne: `maintenance_cleanup_plan`, `gitcmd_plan` (auch als Probelauf) und das Lesen der Team-Regeln ändern kein Byte.

- Behoben (2d18b60): `wave2_gate::w2_3_…` scheiterte, wenn die Id eines dangling commit „bad“ enthielt (`680449f4bad6…`); dangling Objekte sind normal, die Prüfung liest jetzt wie `wave3_gate` nur die übrigen Zeilen. Kein Fehler im Produkt.

## Vorführungen von Hand

| Punkt | Was | Wo |
| --- | --- | --- |
| A-7 | „Paste Git command…“ und `git …` in der Palette: Erklärung, Plan, Ausführen, ⌘/Strg+Z; Nicht-Unterstütztes mit „Copy“ | entsperrter Bildschirm, Release-Build |
| B-5 | Ansicht „Repository maintenance“ mit Probelauf, Aufräumen, ⌘/Strg+Z | Release-Build |
| C-5 | Jede der sechs Lektionen in höchstens 10 Minuten ohne Git-Erfahrung | eine Person ohne Git-Erfahrung |
| E-6 | `check-network.mjs --with-ai` auf dem Release-Build (hier grün mit `--allow-unpainted`) | entsperrter Bildschirm, Windows |
| E-7 | „Suggest message“ und „Explain“ mit eigenem Schlüssel | eigener Anbieter-Schlüssel |
| F-5 | MCP mit einem echten Client (Claude Code, Claude Desktop) liest Status, Log, Konflikt-Prognose | Konfiguration aus der Dokumentation (H-7) |
| G-6 | SAP-Dateien in einem CAP-, einem UI5- und einem abapGit-Repository: „Structure“ ist Vorgabe | je ein Beispiel-Repository |
| W4-5 | `check-network.mjs` (leeres Profil, `--with-repo`, `--with-ai`) ohne `--allow-unpainted` | entsperrter Bildschirm; Windows zusätzlich |
| W4-6 | `node scripts/check-perf-budgets.mjs --require-all --release` auf macOS und Windows, ohne `pending` (auch `rebase_100`) | ruhige Maschine |
| W4-7 | Download, Installation (DMG, Installer, `brew`, `winget`), Start ohne Warnung, HTTPS-Klon, erster Commit, ⌘/Strg+Z, `repotailor status`, mit Netz-Mitschnitt | frisches macOS und Windows |
| H-1 | `node scripts/release/macos.mjs`: Signatur, Notarisierung, `spctl`, `stapler validate` | dieser Mac, `$RPT_NOTARY_PROFILE` |
| H-2, H-5 | `node scripts/release/windows.mjs`, `signtool verify /pa`, `winget validate` und Installation | Windows, `$RPT_WINDOWS_CERT_THUMBPRINT` |
| H-4 | `brew audit --cask --strict`, `brew install --cask clouddnagmbh/tap/repotailor` | frischer macOS-Benutzer |
| H-6 bis H-9 | Website, Doku, Launch-Kit durchsehen; `gitleaks` über die Historie | von Hand |
| Handschritte | Notarisierungsprofil, Windows-Zertifikat, Homebrew-Tap und winget-Einreichung, Domain `repotailor.com`, Repository öffentlich schalten, Release `v1.0.0`, Launch-Beiträge (Abschnitt „Handschritte des Projektverantwortlichen“) | Projektverantwortlicher |
