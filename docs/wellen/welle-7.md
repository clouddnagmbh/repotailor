# Welle 7 – Free vollständig

**Ziel:** Free hält jede Zusage aus dem Konzept. Eine Lückenanalyse (28.11.2026) fand Zusagen, die gebaut sein müssen, bevor Free 1.0 erscheint: eingebautes Terminal, Repo-Gruppen, Vim-Tasten, „In GitTailor öffnen“ aus Finder und Explorer, `gittailor://`-Links zum Klonen, Notebooks im Struktur-Diff, Lockfile-Konflikte durch Neuerzeugen. Alles in diesem Repository, Apache 2.0, ohne Bezahlfunktion.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Status: ☐ offen · ◐ teilweise · ☑ grün.

## Zusagen (KONZEPT)

| Zusage | Stelle |
| --- | --- |
| „Lockfile-Konflikte lösen sich durch Neuerzeugen selbst“, Notebooks als Struktur | Funktionsumfang, Struktur-Diff |
| „Repo-Gruppen“ | Funktionsumfang, Repositories |
| „eingebautes Terminal im Repo-Kontext“, Statuszeile „eingebautes Terminal“ | Funktionsumfang, Bedienung; Oberfläche |
| „Profis schalten Staging, Terminal und Vim-Tasten ein“ | Leitsatz 5 |
| „Explorer- und Finder-Integration („In GitTailor öffnen“), `gittailor://`-Links zum Klonen“ | Leitsatz 7 |

## Entscheidungen dieses Schnittstellen-Commits

1. **Terminal (A).** Crate `gt-terminal` auf einer PTY-Bibliothek mit erlaubter Lizenz (Kandidat `portable-pty`, MIT; Prüfung mit `cargo deny`), Oberfläche mit einem Terminal-Emulator mit erlaubter Lizenz (Kandidat `@xterm/xterm`, MIT). Die Shell ist die des Nutzers (`$SHELL`, unter Windows PowerShell oder `ComSpec`), Arbeitsverzeichnis ist der Arbeitsbaum des aktiven Tabs, Umgebung unverändert plus `GITTAILOR=1`. Standardmäßig aus; eingeschaltet in den Einstellungen (Seite `terminal`), dann Bereich unten mit Kürzel Strg+` und Eintrag in der Statuszeile. Mehrere Sitzungen je Repository. Kein Netzverkehr von GitTailor (die Shell des Nutzers tut, was der Nutzer tippt). Nach jedem Befehl in der Shell lädt die App neu, wenn sich `.git` geändert hat (Prinzip 1: die Kommandozeile und die App stimmen überein).
2. **Repo-Gruppen (B).** `RepoSet` Version 2 mit `groups: [{ id, name, repos: [<Tab-Id>], collapsed }]` in `repositories.json`; Version 1 wird gelesen und beim nächsten Schreiben zu 2; eine Datei mit Version 3 oder höher ist ein Fehler und wird nie überschrieben. Ein Repository ist in höchstens einer Gruppe. Gruppen auch für geschlossene Repositories (aus `recent.json`). „Gruppe öffnen“ öffnet alle, „Gruppe schließen“ schließt alle. Tabs zeigen Gruppen als Abschnitte, Schnellwechsel (⌘/Strg+P) filtert nach Gruppe. Befehle `tabs_groups_*`.
3. **Vim-Tasten (C, Kit `w7/vim-keys`).** Einstellung „Vim keys“ (aus). Dann in den Listen des Kits (Graph, Änderungen, Dateibaum, Staging, Rebase-Editor): `j`/`k`, `gg`/`G`, `Strg+d`/`Strg+u`, `h`/`l` (zu-/aufklappen), `/` Suche, `n`/`N`, `Enter`, `Esc`; im Textfeld der Commit-Nachricht ein Normal-/Einfügemodus mit den gängigen Bewegungen und `:w` = Commit-Dialog bestätigen ist nicht Teil der Zusage und wird nicht gebaut. Die Tasten gelten nie in Textfeldern.
4. **„In GitTailor öffnen“ und Links (D).** Eine laufende App bekommt Aufrufe über eine Einzelinstanz (Tauri-Plugin mit erlaubter Lizenz). `gittailor://open?path=<pfad>` öffnet einen Ordner als Tab, `gittailor://clone?url=<url>` öffnet den Klon-Dialog vorbefüllt (nie ohne Bestätigung; nur `https://`, `ssh://`, `git@host:pfad`; Ziel wählt der Nutzer). macOS: Dienst „Open in GitTailor“ für Ordner im Finder (`NSServices` in `Info.plist`) und Dokumenttyp Ordner; Windows: Kontextmenü für Ordner und Ordnerhintergrund, eingetragen vom Installer, entfernt beim Deinstallieren. CLI `gittailor open <pfad>` startet oder benachrichtigt die App. Website und README zeigen einen „Clone in GitTailor“-Link.
5. **Struktur-Diff (E).** Notebooks (`.ipynb`) im Plugin `structure`: Zellen als Knoten (Art, Quelltext zeilenweise; Ausgaben und Ausführungszähler zusammengefasst und standardmäßig ausgeblendet). Lockfiles: Bei einem Konflikt in `package-lock.json`, `Cargo.lock`, `yarn.lock`, `pnpm-lock.yaml`, `poetry.lock`, `composer.lock`, `Gemfile.lock` bietet die App „Regenerate lockfile“ an: Sie zeigt den Befehl, führt ihn erst nach Bestätigung wie ein externes Werkzeug aus (Argumentliste, nie in einer Shell, im Ordner der Lockfile, mit Zeitlimit von 10 Minuten) und nimmt das Ergebnis als Operation `lockfile-regenerate` mit Undo; scheitert der Befehl, bleibt alles, wie es war. Der Merger je Eintrag bleibt der erste Versuch.
   - **Ablauf, genau (entschieden in Strang E):** Der Merge des Manifests (`package.json`, `Cargo.toml` …) entscheidet. Die Lockfile wird zuerst auf **unsere** Seite (Stufe 2; fehlt sie dort, die der Gegenseite) als gewöhnliche Datei ohne Konfliktmarken gesetzt, damit das Werkzeug von den schon gesperrten Versionen ausgeht; dann läuft der Befehl; das Ergebnis (muss Text ohne Konfliktmarken sein) wird als Auflösung geschrieben und gestaged. Vor der Operation steht die Arbeitsdatei wieder wie zuvor (mit Konfliktmarken), so dass Undo Datei und Indexstufen byte-gleich zurückbringt. Scheitert der Befehl (Start, Exit-Code, Zeitlimit, Datei fehlt oder noch Konfliktmarken), ist die Datei wie vorher und es gibt keine Operation; die Meldung enthält das Ende der Ausgabe. Die App führt nur den Befehl aus, den sie selbst planen würde (ein abweichender Plan wird abgelehnt).
   - **Befehle (Vorgaben):** npm `npm install --package-lock-only --ignore-scripts`; Cargo `cargo update --workspace` (gleicht `Cargo.lock` mit den Manifesten ab und behält jede gesperrte Version; `cargo generate-lockfile` würde alle Versionen neu auflösen und ist bewusst nicht die Vorgabe); pnpm `pnpm install --lockfile-only --ignore-scripts`; Yarn `yarn install --mode update-lockfile` (Yarn 2+, für Yarn 1 überschreiben); Poetry `poetry lock` (Poetry 2); Composer `composer update --minimal-changes --no-install --no-scripts --no-plugins` (Composer 2.7+); Bundler `bundle lock`.
   - **`.gittailor.yml`:** optionaler Schlüssel `lockfiles` (Schema 1 bleibt gültig): `lockfiles: { npm: "pnpm install --lockfile-only", cargo: [cargo, update, --workspace, --offline] }`; Schlüssel `npm`, `cargo`, `yarn`, `pnpm`, `poetry`, `composer`, `bundler`; Wert eine Wortliste oder ein Text, der wie von `sh` zerlegt, aber nie ausgeführt wird (Pipes, Umleitungen, Variablen sind Fehler). Anders als `hooks` braucht der Eintrag keine Freigabe: der Nutzer sieht und bestätigt den genauen Befehl bei jedem Lauf.
   - **Notebooks:** Knoten je Zelle (`cell <n> (<Art>)`), Quelltext zeilenweise als Kinder, Art-Wechsel als Knoten `type`; Ausgaben und Ausführungszähler als **ein** Knoten „outputs changed“ mit `hidden: true` (neues, optionales Feld von `StructureNode`; die Ansicht blendet ihn aus, bis „Show outputs“ gewählt ist); Metadaten bleiben außer `kernelspec.name` (Knoten `kernel`) und `language_info.name` (`language`) unbeachtet; Zellen werden per `id` (nbformat 4.5) zugeordnet, sonst per Inhalt.

## Stränge

| Strang | Branch | Dateien |
| --- | --- | --- |
| A Terminal | `wave7/a-terminal` | `crates/gt-terminal/**`, `apps/desktop/src-tauri/src/terminal.rs`, `apps/ui/src/terminal/**`, `apps/ui/src/settings/terminal.ts` |
| B Repo-Gruppen | `wave7/b-groups` | `crates/gt-app/src/groups.rs` (+ `RepoSet`-Erweiterung), `apps/desktop/src-tauri/src/groups.rs`, `apps/ui/src/groups/**` |
| C Vim-Tasten | `wave7/c-vim`, Kit `w7/vim-keys` | Kit `packages/git-ui/src/keys/**`, `apps/ui/src/settings/keys.ts` |
| D Öffnen und Links | `wave7/d-open` | `apps/desktop/src-tauri/src/open.rs`, `apps/desktop/src-tauri/{Info.plist,windows/**}`, `crates/gt-cli` Unterbefehl `open`, `apps/ui/src/open/**` |
| E Struktur-Diff | `wave7/e-structure` | `plugins/structure/**`, `crates/gt-app/src/lockfile.rs`, `apps/ui/src/lockfile/**` |

## Abnahme

| Punkt | Test | Status |
| --- | --- | --- |
| A-1 PTY | `crates/gt-terminal/tests`: Shell startet im Arbeitsbaum, Ein- und Ausgabe, Größe ändern, Ende; mehrere Sitzungen | ☑ `gt-terminal` `tests/pty.rs` `a1_shell_starts_in_the_worktree_io_resize_exit_several_sessions`; `gt-desktop` `tests/terminal.rs` |
| A-2 Übereinstimmung | ein `git commit` im Terminal erscheint ohne Zutun in Graph und Änderungen | ☑ `pty.rs` `a2_a_git_commit_in_the_terminal_is_reported_as_changed`; `terminal-state.test.ts` (Neuladen); `gt-desktop` `tests/terminal.rs` |
| A-3 Oberfläche | Playwright auf dem Mock: aus = nichts sichtbar; an = Bereich, Kürzel, Statuszeile | ☑ `apps/dev/e2e/terminal.spec.ts` |
| B-1 Datei | Version 1 → 2, Version 3 = Fehler ohne Überschreiben, atomar | ☑ `crates/gt-app/tests/groups.rs` (`b1_*`), `repos.rs` (Einheitstests), `apps/desktop/src-tauri/tests/groups.rs` |
| B-2 Verhalten | Gruppe anlegen, umbenennen, Repos verschieben, öffnen, schließen; Schnellwechsel filtert | ☑ `gt-app` `groups` (Einheitstests, `b2_*`), `gt-desktop` `tests/groups.rs` (IPC), `apps/ui/src/groups/rules.test.ts`, `apps/dev/e2e/groups.spec.ts` |
| C-1 Tasten | Kit-Tests je Liste; in Textfeldern wirkungslos; aus = wirkungslos (Kit `keys/vim.test.ts`, `apps/dev/e2e/vim.spec.ts`; Staging-Liste und Rebase-Editor fehlen noch) | ◐ |
| D-1 Links | `gittailor://open`, `gittailor://clone` (Prüfung der URL, Bestätigung), Einzelinstanz, CLI `open`: `gt-app` `tests/open.rs` (Tabellen, Warteschlange, Argumente, Befehl), `gt-desktop` `tests/open.rs` (Warteschlange und Ereignis durch IPC), `gt-cli` (`open_*` in `lib.rs`), `apps/dev/e2e/open.spec.ts` | ☑ |
| D-2 System | `Info.plist` (URL-Schema, Dokumenttyp Ordner) und Windows-Einträge (`packaging/windows/hooks.nsh`) in der Paketierung: `scripts/release/open-entries.test.mjs`; Vorführung von Hand auf signierten Builds steht aus (kein macOS-Dienst `NSServices`, siehe CLAUDE.md) | ◐ |
| E-1 Notebooks | Struktur-Diff eines Notebooks gegen erwartete Knoten: `plugins/structure/tests/notebook.rs`, mit dem gebauten wasm `crates/gt-plugins/tests/plugins.rs` (`the_bundled_structure_plugin_diffs_notebooks`), Ansicht `apps/ui/src/structure/tree.test.ts` | ☑ |
| E-2 Lockfile | Konflikt in `package-lock.json` und `Cargo.lock` gelöst durch Neuerzeugen (echtes `npm`/`cargo`, ohne sie übersprungen mit Hinweis), Undo exakt, Fehlschlag ändert nichts: `crates/gt-app/tests/lockfile.rs`; Oberfläche `apps/dev/e2e/lockfile.spec.ts` | ☑ |
| W7 Gate | `scripts/check-all.sh` grün; Lückenliste aus KONZEPT leer bis auf tree-sitter | ☐ |

## Bewusst ausgelassen

- **tree-sitter-Diff** (verschobener Code, Umformatierung ignorieren): braucht C-Code und clang für wasm32 im Plugin-Build. Offene Entscheidung des Projektverantwortlichen (IMPLEMENTIERUNG, Abschnitt 11).
- Vim-Modus in Textfeldern.
