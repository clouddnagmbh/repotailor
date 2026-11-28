# Welle 1 – Täglicher Client

**Ziel:** Ein Arbeitstag ohne Kommandozeile: klonen (SSH oder HTTPS), Branch anlegen, Zeilen stagen, signiert committen, pushen, pullen mit Konflikt, Konflikt lösen, Pull Request anlegen, dabei mit mehreren Repositories und Identitäten.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Jeder Abnahmepunkt nennt den Test oder die Vorführung, die ihn entscheidet. Status: ☐ offen · ◐ teilweise · ☑ grün.

## Ausgangslage (Stand 27.11.2026)

Das Kit (`kit/`, Tag `v0.1.2`) bringt für Welle 1 mehr mit, als die Implementierungsanleitung annimmt. Der Schnittstellen-Commit baut deshalb nur, was fehlt.

| Vorhanden im Kit | Folge für Welle 1 |
| --- | --- |
| `GitApi.plan/apply/undo/lastAction`, `GitAction` (`Push`, `Pull`, `Publish`, `Fetch`, `Amend`, `CreateBranch`, `Switch`, `Merge`, `Stash`, `Reset`, `Discard` …), Aktionsjournal `.git/repotailor/actions.jsonl`, Backup-Refs `refs/repotailor/backup/<unix>/…` | Das ist der Undo-Vertrag von Welle 1 (unten). Push- und Pull-Optionen brauchen **keine** neuen `GitAction`-Varianten: Pull heißt schon „Fast-forward oder Merge“, ein Force-Push ist bewusst nicht vorgesehen (Welle 3). |
| `stage`, `unstage`, `stagePatch`, `unstagePatch`, `discardPatch`, `indexDiff`, `commitStaged`, Erweiterungspunkt `staging` | Strang B baut die Oberfläche, nicht den Kern. |
| `CommitSigner`, `SignatureVerifier`, `Signing`, `Repo::with_signing`, `GitApi.verify`, `GitSignatureCheck` | Strang D liefert die beiden Umsetzungen; der Kern hängt sie schon in jeden Commit-Schreiber. |
| `identity.rs`, `CredentialSource`, `tk-secrets` (`SecretStore`, Schlüsselbund) | Strang E und A bauen darauf. |
| `GitRepoSummary`, `GitRepositoryApi`, `GitPanel` (Branches, Remotes, Tags, Stashes) | Strang C ergänzt Worktrees, Wechsler, Hintergrund-Fetch. |
| `ReviewApi.create` | Strang F legt den Pull Request damit an. |
| **fehlt:** SSH (`endpoint()` lehnt `ssh://` mit `Unsupported` ab), `GitAction::Commit` (ein normaler Commit hat kein Journal), `CommitScanner`-Umsetzung für RepoTailor, Auflistung von Worktrees | siehe Stränge A, F, C |

## Stränge

Jeder Strang ist ein eigener Branch (und, wo nötig, ein eigener Worktree). Stränge fassen nur die unter „Dateien“ genannten Pfade an; die gemeinsamen Dateien (Befehlslisten, Vertrag, Backend-Typen) setzt der Schnittstellen-Commit einmal vollständig, die Stränge füllen nur Rümpfe.

| Strang | Repo, Branch | Inhalt | Dateien (nur diese) | Abhängig von |
| --- | --- | --- | --- | --- |
| A SSH | tailor-kit `w1/ssh-transport` (Transport über `SshConnector`) und repotailor `wave1/a-ssh` (Crate `rpt-ssh`: russh, Agent, `known_hosts`, Schlüsselbund, Schlüsselverwaltung) | Fetch, Clone, Push über SSH; Agent (OpenSSH-Agent, Pageant); Schlüssel aus `~/.ssh`; `known_hosts` mit Rückfrage; Passphrase im Schlüsselbund; liest `Host`, `HostName`, `User`, `Port`, `IdentityFile` aus `~/.ssh/config` | `crates/rpt-ssh/**`, `crates/rpt-app/src/ssh.rs`, `apps/desktop/src-tauri/src/ssh.rs`, `apps/desktop/src/wave1/ssh.ts`, `apps/ui/src/commands/mock/ssh.ts`, `apps/ui/src/settings/ssh.*`, `apps/ui/src/extensions/ssh.ts` | **Kit-Patch** `w1-kit.patch` (Trait `SshConnector`, `Endpoint::Ssh`); Teil 1 (Schlüssel, Agent, `known_hosts`) startet sofort |
| B Staging | repotailor `wave1/b-staging` | Staging-Ansicht mit Datei-, Hunk- und Zeilenauswahl über den Erweiterungspunkt `staging`; „ohne Staging“ bleibt Standard; Verwerfen von Hunks und Zeilen mit Sicherungspunkt | `apps/ui/src/staging/**`, `apps/ui/src/extensions/staging.ts`, `apps/desktop/src-tauri/src/staging.rs`, `apps/desktop/src/wave1/staging.ts`, `crates/rpt-app/src/staging.rs` (nur Verwerfen-Sicherung) | – |
| C Repos | repotailor `wave1/c-repos` | Tab-Zusammenfassungen (Branch, ahead/behind, Änderungen), Seitenleiste mit Worktrees, Schnellwechsel (⌘/Strg+P), Hintergrund-Fetch, Klonen und Anlegen; **Einstellungen-Rahmen** (Menüeintrag und Ansicht, die `apps/ui/src/settings/pages.ts` zeigt) | `crates/rpt-app/src/workspace.rs`, `apps/desktop/src-tauri/src/repos.rs`, `apps/desktop/src/wave1/repos.ts`, `apps/ui/src/commands/mock/workspace.ts`, `apps/ui/src/shell/**`, `apps/ui/src/settings/{SettingsView.svelte,pages.ts}`, `apps/ui/src/extensions/repos.ts` | – |
| D Signieren | repotailor `wave1/d-signing` | `CommitSigner` für SSH (rein Rust) und GPG (installiertes `gpg` als Programm), `SignatureVerifier`, Zulässige Unterzeichner, Abzeichen im Graph und in den Commit-Details | `crates/rpt-app/src/signing.rs`, `crates/rpt-sign/**`, `apps/desktop/src-tauri/src/signing.rs`, `apps/desktop/src/wave1/signing.ts`, `apps/ui/src/commands/mock/signing.ts`, `apps/ui/src/settings/signing.*`, `apps/ui/src/extensions/signing.ts` | Profile über `ProfileLookup` (Fake im Test) |
| E Profile | repotailor `wave1/e-profiles` | Identitäten mit Regeln je Ordner oder Remote, Wahl je Repository, Anzeige beim Commit; die globale Git-Konfiguration wird nie geschrieben | `crates/rpt-app/src/profiles.rs`, `apps/desktop/src-tauri/src/profiles.rs`, `apps/desktop/src/wave1/profiles.ts`, `apps/ui/src/commands/mock/profiles.ts`, `apps/ui/src/settings/profiles.*`, `apps/ui/src/extensions/profiles.ts` | – |
| F Commit und Sync | tailor-kit `w1/commit-action` (`GitAction::Commit`) und repotailor `wave1/f-commit-sync` | Commit-Formular mit Vorlagen und Conventional-Commit-Hilfe, Commit als Aktion mit Plan, Sicherungspunkt und Undo, Amend, Push, Pull, Konflikt, PR anlegen, `CommitScanner` (Secret-Scan vor jedem Commit) | `crates/rpt-app/src/sync.rs`, `apps/desktop/src-tauri/src/sync.rs`, `apps/desktop/src/wave1/sync.ts`, `apps/ui/src/sync/**`, `apps/ui/src/extensions/sync.ts` | Kit: `GitAction::Commit` zuerst (kleiner Kit-Merge, Tag, Zeiger anheben); Profile über `ProfileLookup` |

Reihenfolge innerhalb von F: zuerst der Kit-Teil (`GitAction::Commit` nach dem Muster von `Amend`: Plan, Backup-Ref, Journal, Undo), dann alles Übrige.

Orte (Entscheidung 27.11.2026, Arbeitsstand bis zur ausdrücklichen Entscheidung des Projektverantwortlichen): Die **Protokoll-Teile**, die auch RequestTailor nützen würden (SSH-Transport über einen Trait, `GitAction::Commit`), gehören ins Kit und gehen dorthin zuerst. Alles Produktseitige liegt in diesem Repo: die russh-Umsetzung des Connectors samt Agent, `known_hosts` und Schlüsselbund (`rpt-ssh`), Signierer (`rpt-sign`), Profile, Staging-Oberfläche, Zusammenfassungen. Damit bekommt RequestTailor Free nicht nebenbei, was RequestTailor Pro verkauft (Signierer, Staging-Oberfläche), und der Kit-Trait bleibt klein.

## Der Schnittstellen-Commit

Branch `wave1/interfaces`. Inhalt (Einzelheiten in `CLAUDE.md`, Abschnitt „Täglicher Client“):

- `rpt-app`: Module `ssh`, `profiles`, `signing`, `workspace`, `undo` mit Wire-Typen, Diensten (Traits) und der Übergabe `ProfileLookup`; `AppError::unsupported`.
- Vertrag: Fixtures für alle neuen Typen in `contract.generated.ts`.
- TypeScript: Typen in `types.ts`; `Backend` bekommt `ssh`, `profiles`, `signing`, `workspace`; `RepositoryTabsApi` bleibt unverändert. Mock-Rümpfe je Strang in `apps/ui/src/commands/mock/`.
- Desktop: alle neuen Befehle sind schon dreifach registriert (`build.rs`, `generate_handler!`, Capability) und in `COMMANDS`; jeder antwortet `unsupported` mit „wave 1, strand X“. Strang füllt nur den Rumpf in seiner Datei. Die TypeScript-Seite je Strang in `apps/desktop/src/wave1/<strang>.ts` (ein Aufruf im `TauriBackend`).
- UI: Einhängepunkte `apps/ui/src/extensions/index.ts` (je Strang eine `GitExtension` für das Kit) und `apps/ui/src/settings/pages.ts` (je Strang eine Einstellungsseite), beide mit leeren Rümpfen.
- Undo-Vertrag und Prüfung (`rpt_app::undo::WRITE_COMMANDS`, siehe unten).
- Kit-Patch `w1-kit.patch` (liegt nicht im Repo, wird im Kit angewendet): `SshTarget`, `SshStream`, `SshConnector`, `Endpoint::Ssh`, `Repo::with_ssh`.
- Abnahme-Gerüste: `crates/rpt-app/tests/wave1_gate.rs` und `apps/ui/src/wave1-gate.test.ts` mit übersprungenen Tests, benannt nach den Punkten unten.

## Der Undo-Vertrag von Welle 1 (Prinzip 3)

Welle 2 verallgemeinert das Operations-Protokoll; Welle 1 liefert nichts ohne Undo. Das Minimum:

1. **Alles, was Refs oder Arbeitsdateien ändert, läuft über `GitApi.plan` und `apply`.** Das Kit schreibt vorher einen Backup-Ref `refs/repotailor/backup/<unix>/<name>` und einen Journaleintrag (`.git/repotailor/actions.jsonl`, 20 Einträge); `GitApi.undo(id)` stellt Refs und Arbeitsbaum zurück und lehnt ab, wenn sich die Refs seitdem bewegt haben (`stale`). Das gilt auch für den **Commit** (neue Aktion `Commit`, Strang F) und für Amend, Pull, Merge, Branch-Aktionen, Verwerfen.
2. **Index-Änderungen** (`stage`, `unstage`, `stagePatch`, `unstagePatch`) berühren weder Refs noch Arbeitsdateien; ihr Undo ist die jeweilige Gegenoperation (Klasse `Inverse`).
3. **Verwerfen von Hunks und Zeilen** (`discardPatch`) vernichtet Arbeit: Strang B schreibt vorher einen Sicherungspunkt (Baum der Arbeitsdateien unter `refs/repotailor/backup/<unix>/discard`) und bietet „Wiederherstellen“ an (Klasse `Trash`).
4. **App-eigene Dateien** (Profile, bekannte Hosts, Schlüsseldateien, Passphrasen): jede Änderung hält den vorigen Stand (`profiles.json.bak`, Papierkorb `<config>/trash/`, bei `known_hosts` die Gegenoperation). Schlüssel werden nie ohne Papierkorb gelöscht.
5. **Push ist die dokumentierte Ausnahme** (Klasse `Remote`): nur Fast-forward, nie Force (`GitPlan.undoable = false`). Auf dem Remote geht nichts verloren, es kommen nur Commits dazu; lokal protokolliert das Journal die Tracking-Refs. Die Ausnahme braucht die Bestätigung des Projektverantwortlichen (siehe Offene Entscheidungen).
6. **Prüfung:** `rpt_app::undo::WRITE_COMMANDS` führt jeden schreibenden Befehl mit seiner Klasse; `npm test -w apps/desktop` scheitert, wenn ein Befehl weder dort noch in `READ_ONLY` steht.

## Abnahme

### Strang A – SSH

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| A-1 | Clone, Fetch und Push über `ssh://` und `user@host:pfad` gegen einen lokalen SSH-Testserver (russh-Server im Test, Ed25519-Schlüssel) | `cargo test -p rpt-ssh --test transport` | ☑ (`rpt-ssh/tests/transport.rs`, Kit `v0.1.4`) |
| A-2 | Dasselbe Verhalten wie echtes `git`: gleiche Refs nach Fetch, gleiche Objekte nach Push, gleiche Ablehnung bei Nicht-Fast-forward; echtes `git` nur als Vergleich im Test | `cargo test -p rpt-ssh --test compare_git` | ☑ (Vergleich mit `git` über `GIT_SSH_COMMAND`) |
| A-3 | Schlüssel aus dem Agenten (Unix: `SSH_AUTH_SOCK`; Windows: OpenSSH-Pipe und Pageant) werden benutzt, ohne dass die App den privaten Schlüssel liest | Test mit Agent-Attrappe auf Unix; Windows-Lauf in CI und von Hand | ◐ (Unix-Agent getestet; Windows-Pipe und Pageant nur gebaut, Vorführung offen) |
| A-4 | `known_hosts`: unbekannter Host fragt nach (Fingerabdruck anzeigen), „immer vertrauen“ schreibt eine Zeile, die `ssh-keygen -F` findet; geänderter Schlüssel wird abgelehnt und erlaubt nur „einmal“ oder nach Entfernen des alten Eintrags nicht „immer“; ohne Antwort (CLI ohne Terminal, MCP) wird abgelehnt | `cargo test -p rpt-ssh --test known_hosts` | ☑ |
| A-5 | Passphrase eines verschlüsselten Schlüssels wird einmal abgefragt und im Schlüsselbund gehalten (`SecretSlot` `repotailor/ssh/<fingerprint>`); sie steht in keiner Datei und keinem Protokoll (Test sucht Protokoll und Konfigurationsordner ab) | `cargo test -p rpt-ssh --test passphrase` | ☑ |
| A-6 | `~/.ssh/config`: `Host`-Alias, `HostName`, `User`, `Port`, `IdentityFile` werden beachtet | `cargo test -p rpt-ssh --test config` | ☑ |
| A-7 | Fehler: falscher Schlüssel oder abgelehnter Zugriff ergibt `git-auth` mit dem Host; Netzfehler ergibt `git` in einfachen Worten | `cargo test -p rpt-ssh --test errors` | ☑ |
| A-8 | Schlüsselverwaltung: erzeugen, importieren, Fingerabdruck zeigen, löschen nur über den Papierkorb | `cargo test -p rpt-ssh --test keys`, Playwright `ssh.spec.ts` auf dem Mock | ☑ (Rust und `ssh.spec.ts`) |
| A-9 | Von Hand: `requesttailor` per SSH von GitHub klonen, auf macOS und Windows | Vorführung | ☐ |

### Strang B – Staging

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| B-1 | Datei, Hunk und einzelne Zeilen stagen und entstagen; der Index stimmt danach byte-genau mit dem von echtem `git apply --cached` überein (CRLF, fehlender Zeilenumbruch am Ende, Umbenennung) | `cargo test -p rpt-app --test staging_compare` | ☑ |
| B-2 | Die Ansicht zeigt gestagte und ungestagte Seite einer teilweise gestagten Datei; Auswahl per Maus und Tastatur (Leertaste, Pfeile) | Playwright `staging.spec.ts` auf dem Mock | ☑ |
| B-3 | „Ohne Staging“ ist Standard: der Commit-Knopf committet die gewählten Dateien, ohne den Index zu berühren (`git diff --cached` vor und nach dem Commit gleich) | Playwright, `cargo test -p rpt-app --test staging_compare` | ☑ |
| B-4 | Verwerfen eines Hunks oder einer Auswahl legt einen Sicherungspunkt an; „Wiederherstellen“ bringt die Bytes zurück | `cargo test -p rpt-app --test discard_undo` | ☑ |
| B-5 | Binärdateien und Dateien, die sich seit der Anzeige geändert haben, werden in einfachen Worten abgelehnt, nichts wird verändert | `cargo test -p rpt-app --test staging_compare` | ☑ |

### Strang C – Repos

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| C-1 | Jeder Tab zeigt Branch, ahead/behind und Zahl der Änderungen; sie stimmen mit `git status` überein | `cargo test -p rpt-app --test workspace` (Vergleich mit echtem `git`) | ☑ |
| C-2 | Seitenleiste zeigt Branches, Remotes, Tags, Stashes und Worktrees; die Worktrees stimmen mit `git worktree list --porcelain` überein | `cargo test -p rpt-app --test workspace`, Playwright `sidebar.spec.ts` | ☑ |
| C-3 | Schnellwechsel (⌘/Strg+P): offene und zuletzt geöffnete Repositories, Eingabe filtert, Enter wechselt | Playwright `switcher.spec.ts` | ☑ |
| C-4 | Hintergrund-Fetch: aktualisiert „behind“ ohne Zutun, ruht, solange in diesem Repository eine Aktion läuft, meldet Fehler leise (Zeichen am Tab), ist abschaltbar; kein Netzverkehr zu anderen Hosts als dem Remote | `cargo test -p rpt-app --test background_fetch` (lokales Remote), Kanarien-Prüfung | ☑ |
| C-5 | Klonen (SSH oder HTTPS) und Anlegen aus dem Dialog; das Ergebnis ist ein Tab | Playwright auf dem Mock, Vorführung | ◐ |
| C-6 | Einstellungen-Rahmen: Menüeintrag und Ansicht zeigen die Seiten aus `pages.ts`; ohne Seiten ist er leer, nicht defekt | Playwright `settings.spec.ts` | ☑ |
| C-7 | Budget `repo_switch` unter 150 ms | `node scripts/perf/run.mjs --only switch`, `check-perf-budgets.mjs --require-all` | ☑ |

### Strang D – Signieren

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| D-1 | SSH-Signatur (`ssh-ed25519`, SSHSIG) eines in der App geschriebenen Commits besteht `git verify-commit` mit `gpg.ssh.allowedSignersFile` | `cargo test -p rpt-sign --test ssh_compare` | ☑ (byte-gleich mit `ssh-keygen -Y sign`, `git verify-commit`) |
| D-2 | GPG-Signatur über das installierte `gpg` (Programm aus `gpg.program` oder Suche im Pfad; die Passphrase fragt `gpg-agent`/Pinentry, nie die App) besteht `git verify-commit`; ohne `gpg` meldet die App das in einfachen Worten und schaltet GPG ab, SSH bleibt | `cargo test -p rpt-sign --test gpg_compare` (übersprungen ohne `gpg`, in CI vorhanden) | ☑ (Tests laufen mit installiertem `gpg`) |
| D-3 | `verify` liefert für von echtem `git` signierte Commits (SSH, GPG) die Zustände good, untrusted, bad, unknown-key wie `git log --show-signature` | `cargo test -p rpt-sign --test verify_compare` | ☑ |
| D-4 | Jeder Schreiber des Kerns signiert (Commit, Amend, Merge, Cherry-pick, Revert, Stash-Commit), wenn das Profil es verlangt | `cargo test -p rpt-sign --test every_writer` | ☑ |
| D-5 | Abzeichen im Graph und in den Commit-Details (gültig, nicht vertraut, ungültig, unbekannter Schlüssel, nicht signiert) | Playwright `signing.spec.ts` auf dem Mock, Vorführung | ◐ (auf dem Mock grün, `signing.spec.ts`; Abzeichen je Zeile braucht eine Kit-Naht; Vorführung offen) |
| D-6 | Zulässige Unterzeichner werden verwaltet (Datei `allowed_signers` im Format von OpenSSH, wie `gpg.ssh.allowedSignersFile` sie liest) | `cargo test -p rpt-sign --test allowed_signers` | ☑ |
| D-7 | Kein Schlüsselmaterial und keine Passphrase in Protokollen oder Fehlertexten | `cargo test -p rpt-sign --test no_secrets` | ☑ |

### Strang E – Profile

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| E-1 | Auflösung in dieser Rangfolge: Festlegung für das Repository, Remote-Regel, Ordner-Regel, Standardprofil; bei Gleichstand die genauere (längerer Pfad, Host mit Eigentümer vor Host) | `cargo test -p rpt-app --test profiles` (Tabelle mit mindestens zwölf Fällen) | ☑ |
| E-2 | Ein Commit trägt Name und E-Mail des gewählten Profils als Autor und Committer; die globale und die lokale Git-Konfiguration bleiben byte-gleich | `cargo test -p rpt-app --test profiles_commit` (temporäres `HOME`) | ☑ |
| E-3 | Das Profil bestimmt SSH-Schlüssel (A) und Signatur (D) über `ProfileLookup` | Integrationstest mit den Attrappen beider Stränge | ☑ |
| E-4 | `profiles.json` (Version 1) wird atomar geschrieben, enthält keine Geheimnisse, eine beschädigte oder neuere Datei wird nie überschrieben, die vorige Fassung bleibt als `.bak` | `cargo test -p rpt-app --test profiles` | ☑ |
| E-5 | Passt kein Profil und fehlt eine Git-Identität, fragt das Commit-Formular nach, statt mit einer geratenen zu committen | Playwright `profiles.spec.ts` | ☑ |
| E-6 | Das Commit-Formular zeigt, als wer committet wird, und erlaubt den Wechsel für diesen Commit | Playwright `profiles.spec.ts` | ☑ |

### Strang F – Commit und Sync

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| F-1 | Kit: `GitAction::Commit { message, paths, staged }` mit Plan, Backup-Ref, Journal und Undo (Commit rückgängig: Branch zurück, Dateien bleiben); Tag, Zeiger angehoben | `cargo test -p tk-git commit_action` im Kit | ☑ |
| F-2 | Commit-Formular: Nachricht, Vorlage aus `commit.template`, Conventional-Commit-Hilfe (Art, Bereich, Breaking Change); Amend | Playwright `commit.spec.ts` auf dem Mock | ☑ |
| F-3 | Secret-Scan vor jedem Commit: `CommitScanner` auf Grundlage von `tk-scan`; ein Fund hält den Commit an und zeigt die Stelle | `cargo test -p rpt-app --test commit_scan` | ☑ |
| F-4 | Push (HTTPS und SSH): Plan zeigt die Commits, Fast-forward only; abgelehnter Push nennt in einfachen Worten, dass erst gepullt werden muss; kein Force | `cargo test -p rpt-app --test sync` (lokales Remote, bei SSH nach A-1) | ☑ (lokal und über SSH, Connector mit `git` als Server-Seite) |
| F-5 | Pull: Fast-forward, Merge-Commit, Konflikt; der Konflikt führt in die Konfliktansicht des Kits, der Commit beendet den Merge | `cargo test -p rpt-app --test sync`, Playwright `conflict.spec.ts` | ☑ |
| F-6 | Pull Request anlegen (GitHub) aus der Oberfläche nach dem Push, mit Token aus dem Schlüsselbund; automatisch gegen einen lokalen HTTP-Stub | `cargo test -p rpt-app --test pull_request`; von Hand gegen GitHub | ◐ (Stub-Test grün; Vorführung gegen GitHub offen) |
| F-7 | Undo jeder Aktion dieses Strangs im Test bewiesen (Commit, Amend, Pull-Merge, Branch anlegen und wechseln); Push mit Undo per Lease (Entscheidung 27.11.2026), abgelehnt sobald jemand darauf gepusht hat und auf geschützten Branches | `cargo test -p rpt-app --test undo_sync` | ☑ |
| F-8 | Budget `commit_keystrokes` höchstens 3 | Playwright `keystrokes.spec.ts` (Wiederöffnen des letzten Repositories, Änderungen sichtbar, Nachricht tippen zählt nicht) | ☑ |

### Querschnitt (Schnittstelle und Gate)

| Nr. | Abnahmepunkt | Entschieden durch | Status |
| --- | --- | --- | --- |
| W1-1 | Vertrag Rust ↔ TypeScript für alle neuen Typen | `cargo test -p rpt-app --test contract`, `npm run check -w apps/ui` | ☑ |
| W1-2 | Jeder neue Befehl ist dreifach registriert und in `COMMANDS`; jeder schreibende steht mit Klasse in `WRITE_COMMANDS` | `npm test -w apps/desktop` (`backend.test.ts`) | ☑ |
| W1-3 | Kein Pro-Code, keine Lizenzprüfung, keine neue Lizenz außerhalb der Allowlist | `cargo deny --all-features check`, `npm run check:licenses`, `node scripts/check-license-headers.mjs` | ☑ |
| W1-4 | Keine Telemetrie: Kanarien-Prüfung zeigt Verbindungen nur zum Remote und zum KI-Anbieter des Nutzers (SSH eingeschlossen) | `ci/canary/run.sh` | ☑ |
| W1-5 | **Gate vorgeführt** am RequestTailor-Repo selbst, auf macOS und Windows: per SSH klonen, Branch anlegen, Zeilen stagen, signiert committen, pushen, pullen mit Konflikt, Konflikt lösen, PR auf GitHub anlegen; danach jede dieser Aktionen mit ihrem Undo zurückgenommen (außer Push) | Vorführung von Hand | ☐ |
| W1-6 | Budgets `commit_keystrokes` (F-8) und `repo_switch` (C-7) gehalten, `pending` aus `perf/budgets.toml` entfernt | `node scripts/check-perf-budgets.mjs --require-all` | ☐ |
| W1-7 | SSH-Verhalten gegen echtes `git` verglichen (A-2, D-1, D-2, D-3) | die genannten Tests | ☑ |
| W1-8 | CI grün auf macOS und Windows (`ci-ok`) | `.github/workflows/ci.yml` | ☐ |

## Lizenzen der Kandidaten (geprüft 27.11.2026 mit `cargo deny` und der `deny.toml` dieses Repos auf einem Probe-Crate)

| Zweck | Crate | Lizenz | Ausnahme nötig? |
| --- | --- | --- | --- |
| SSH-Client | `russh` 0.54 (Krypto `ring`, nicht aws-lc) mit `internal-russh-forked-ssh-key` | Apache-2.0 | nein |
| Schlüssel lesen, erzeugen, SSHSIG | `ssh-key` 0.6 (RustCrypto) | Apache-2.0 oder MIT | nein |
| GPG (später, rein Rust, nicht in Welle 1) | `pgp` 0.16 (rPGP) | MIT oder Apache-2.0 | nein |
| Schlüsselbund | `tk-secrets` des Kits | wie Kit | nein |

Die Prüfung des Probe-Crates meldete keinen Abweichler außer dem Probe-Crate selbst. **Nicht verwendet:** `sequoia-openpgp` (LGPL-2.0-or-later) und `libgpgme`/`gpgme` (LGPL): Copyleft. GPG-Signieren geschieht deshalb über das installierte `gpg` als Programm (kein Linken, keine Abhängigkeit); es ist optional, SSH-Signieren funktioniert ohne. Welle 1 braucht **keine neue Lizenzausnahme**. Die endgültige Prüfung der tatsächlich aufgelösten Abhängigkeitsbäume macht `cargo deny` im Strang, bevor er mergt; ergibt sie dort etwas anderes, entscheidet der Projektverantwortliche.

## Offene Entscheidungen für den Projektverantwortlichen

1. **Push ohne Undo** (Klasse `Remote`): nur Fast-forward, nie Force; lokal protokolliert, remote nicht zurücknehmbar. Prinzip 3 sagt „eine Aktion ohne Undo wird nicht ausgeliefert“. Vorschlag: als einzige dokumentierte Ausnahme freigeben, weil auf dem Remote nichts verloren geht.
2. **Ort von SSH-Transport und `GitAction::Commit`:** Kit (Vorschlag, beides nützt RequestTailor Free ohne Bezahlfunktion zu verschenken) oder dieses Repo. Der Kit-Patch hängt daran.
3. **GPG über das Programm `gpg`** statt rein in Rust (Lizenz und Aufwand; rPGP bleibt ein Kandidat für später).

## Bewusst ausgelassen (Arbeitsregel 5)

- Rebase, Force-Push mit `--force-with-lease`, geschützte Branches (Welle 3); Pull mit `--rebase` und die Wahl „nur Fast-forward“ (Welle 3).
- Zeitmaschine, Probelauf, verallgemeinertes Operations-Protokoll, Branch-Wechsel ohne Stash, Konflikt-Radar (Welle 2). Welle 1 nutzt nur das Kit-Journal.
- Submodule, LFS, Anlegen und Löschen von Worktrees (Welle 3); Welle 1 listet Worktrees nur.
- `ProxyJump`, `ProxyCommand`, SSH-Zertifikate, FIDO-Schlüssel (`sk-*`), X.509-Signaturen, GPG rein in Rust.
- Schreiben der Profil-Identität in die lokale `.git/config` („für dieses Repository übernehmen“): würde die Konfiguration verändern, die `git` auf der Kommandozeile liest; kommt als Aktion mit Undo in eine spätere Welle.
- Weitere Hosts als GitHub (und was `tk-review` schon kann) für den Pull Request; Code-Review-Oberflächen.
- Kundenprofile, KI-Anbieter je Profil, Synchronisierung der Profile (Pro, Welle 5 und 6).
- Konfigurierbare Tastenkürzel, Themen.
