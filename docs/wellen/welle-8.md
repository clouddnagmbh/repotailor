# Welle 8 – Oberfläche neu gedacht

**Ziel:** RepoTailor fühlt sich an wie ein Werkzeug, das man nicht lernen muss: nichts steckt hinter einem Klick zu viel, alles liegt dort, wo man es sucht, und die KI sitzt an dem Ort, an dem die Aufgabe entsteht. Der Projektverantwortliche will „richtig, richtig geil“, „kein Klick zu viel“, „alles an der richtigen Stelle“, einen Schnellwechsel zwischen Branches, einen sichtbaren Abgleich von Remote und Lokal und viele grafische Funktionen. Diese Welle ändert die Bedienung und die Darstellung, nicht den Git-Kern: jede Aktion behält Plan, Sicherungspunkt und Undo (Prinzip 3), nichts wird ohne Zustimmung gesendet (Prinzip 4).

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Status: ☐ offen · ◐ teilweise · ☑ grün. Alle Zahlen im Befund sind gemessen (Playwright, Chrome, Mock-Backend, 1600×1000, hell und dunkel); die Bilder liegen in `docs/wellen/welle-8/` (nur die aktuelle Oberfläche aus dem Mock-Harness). Die Umbenennung zu RepoTailor läuft getrennt; neue Texte sagen schon „RepoTailor“, Pfade und Bezeichner im Code heißen bis dahin noch `repotailor`/`rpt-`.

Wichtigste Randbedingungen (CLAUDE.md): Der Kern bleibt Apache 2.0 ohne Bezahlfunktion und ohne Platzhalter für Pro. Die meisten Ansichten sind Komponenten des geteilten Kits (`kit/packages/{ui,shell,git-ui,ai-ui}`), das auch RequestTailor nutzt; Kit-Arbeit läuft deshalb nur **additiv** über Kit-Zweige (neue Komponenten, neue optionale Eigenschaften, kein bestehender Export ändert sein Verhalten), RequestTailor bleibt lauffähig und stellt selbst um, wann es will.

---

## 1. Befund

### 1.1 Methode

Worktree `rpt-ux` (Commit `7bcefc6`), Dev-Harness auf Port 5401, Pro-Harness (`repotailor-pro/dev`, Stand Welle 6/7) auf Port 5411. Playwright-Skripte (nicht eingecheckt) fuhren die Hauptbildschirme ab, zählten Klicks und Tasten und listeten alle sichtbaren Bedienelemente. Gelesen: `CLAUDE.md`, `docs/wellen/welle-1..7.md`, `docs/UMSTEIGER-CHECKLISTE.md`, Quellen von `AppShell`, `Sidebar`, `StatusBar`, `extensions/ai.ts`, im Kit `GitPanel`, `CommandPalette`, `shortcuts`, `views`; aus dem Pro-Repository `editions.ts`, `KONZEPT.md` (Abschnitt „UX und Design“) und die Assistenten-Module.

### 1.2 Die zehn größten Probleme

| # | Problem | Beleg (gemessen) |
| --- | --- | --- |
| 1 | **Der Hauptbereich ist beim Öffnen leer, die 320-px-Seitenleiste trägt alles.** Sie enthält Repo-Karte, Änderungsliste, Commit-Formular, Werkzeug-Kacheln, ein Mini-Graph und erst unterhalb des Falzes (Scroll ab ≈ 460 px) Branches, Remotes, Tags, Stashes, Worktrees. Der Hauptbereich zeigt „Choose Graph, all changes or Browse files in the sidebar.“ | `01-home-light.png`, `25-sidebar-bottom.png` |
| 2 | **Keine Befehlspalette.** Das Kit liefert `CommandPalette`, die App bindet sie nicht ein; ⌘P wechselt nur Repositories (6 Einträge). ⌘K, ⌘B, ⌘F, ⌘[ ⌘] tun nichts (getestet). Die Zusage der Konzeption („Befehlspalette und Tastaturlogik wie RequestTailor“) ist offen. | `08-switcher-dark.png` |
| 3 | **Das „…“-Menü des Repositorys ist eine Schublade mit 23 Einträgen (mit Pro 42)** und wird vom Fensterrand abgeschnitten. Zeit­maschine, Undo, Parken, Rebase, Force-Push, Terminal, Hooks, LFS stehen ungeordnet nebeneinander; Pro hängt 19 weitere Einträge in dasselbe Menü. | `06-repo-menu.png`, `18-pro-repomenu.png` |
| 4 | **Branch-Wechsel ist schwach:** das Menü an der Branch-Schaltfläche listet nur lokale Branches, ohne Suche, ohne Remote-Branches, ohne Ahead/Behind, ohne „zuletzt benutzt“, ohne Hinweis auf geparkte Änderungen. Remote-Branch auschecken: Seitenleiste scrollen (≥ 3 Klicks). Es gibt kein „zurück zum vorigen Branch“. | `04-branch-menu.png` |
| 5 | **Der Abgleich Remote ↔ Lokal ist unsichtbar:** nur „Push 2“ (gelb, auch wenn man hinterherhinkt) und „↑2 origin/main“. Pull steckt im „…“ (2 Klicks), Fetch heißt „Check for changes“ (2 Klicks), eingehende Commits, geteilte Historie und „diverged“ gibt es nicht als Bild. Vergleich Lokal ↔ Remote: 3 Klicks, nur als Dateiliste. | `05-sync-menu.png` |
| 6 | **Keine Navigationshistorie.** Ansichten ersetzen einander; Schließen führt in den leeren Zustand; ⌘[ ⌘], Maustasten 4/5 und eine Zurück-Schaltfläche fehlen. | `02-graph-light.png` |
| 7 | **Dieselben Änderungen an zwei Orten, mit zwei Verhalten:** Die Seitenleiste zeigt eine Liste, ein Klick auf eine Datei öffnet ein **modales Diff-Fenster** (blockiert alles), die Ansicht „Changes“ zeigt dasselbe noch einmal mit Diff daneben. Pro Datei gibt es kein Kontextmenü und keine Hover-Aktion (Verwerfen nur für alle über „…“). Der Mini-Graph der Seitenleiste wiederholt den Graph. | `23-file-diff.png`, `03-allchanges.png`, `22-row-context.png` |
| 8 | **KI ist versteckt und umständlich:** „Suggest message“ liegt hinter „More commit message actions“ (2 Klicks, beim ersten Mal 4: Menü, Eintrag, Vorschau „Send“, „Use message“); die Vorschau ist ein modaler Roh-Prompt-Dump. „Explain“ nur in Menüs; im Konflikt keine KI. Pro-KI-Aktionen landen als 19 Einträge in der Schublade (Problem 3); das Panel (`AppAddons.panels`) ist eine zweite, schmale Leiste rechts, die Pro heute gar nicht belegt. | `09-ai-suggest.png`, `18-pro-repomenu.png` |
| 9 | **Fast nichts ist ein Bild.** Der Graph ist die einzige Visualisierung. Konflikt-Radar, Zeitmaschine, Rebase-Editor, Stapel, Wartung und Vergleich sind Textlisten. Es gibt kein Ahead/Behind-Diagramm, keine Branch-Topologie, keine Aktivität, kein Diff-Minimap. | `11-timemachine.png`, `12-rebase.png`, `13-radar.png` |
| 10 | **Lärm und Uneinheitlichkeit:** Banner (Signatur-Hinweis, „Commits as Ada Lovelace“) schieben jede Ansicht nach unten; Kacheln sind abgeschnitten („Browse ...“); „Stage before committing“ und „Commit as …“ sehen aus wie Aktionen, sind aber Einstellungen; Begriffe wechseln („Copy this commit to main“ = Cherry-pick, „Undo this commit…“ = Revert); die Hover-„…“ der Commit-Zeilen ist unsichtbar bis zum Überfahren; das Undo-Zeichen sagt „Changed the repository.“; der erste Start ist ein weißer Bildschirm mit zwei ungestalteten Standard-Schaltflächen und ohne zuletzt benutzte Repositories. Die Statuszeile zeigt nur den Pfad. | `10-firstrun-light.png`, `01-home-dark.png` |

Was gut ist und bleibt: ⌘Enter springt ins Nachrichtenfeld und committet (Budget `commit_keystrokes` = 2 Tasten, gemessen), ⌘Z macht die letzte Aktion rückgängig und die Statuszeile zeigt „Undo“, das Rechtsklick-Menü der Graph-Zeile ist gut (cherry-pick, revert, tag, branch, rebase ab hier, explain), Drag-and-drop im Graph (`graphDrops`), Plan-vor-Ausführung, Parken statt Stash, die Tab-Leiste mit Zusammenfassung je Repository, das Glossar.

### 1.3 Was die besten Clients vormachen (nur Muster, kein Look)

| Client | Muster, das hier zählt |
| --- | --- |
| Sublime Merge, Fork | Graph ist die Mitte; Änderungen und Commit-Box als eigene zweispaltige Ansicht mit Diff daneben; Seitenleiste ist reine Referenzliste mit Filterfeld; Befehlspalette mit allem. |
| GitHub Desktop | Genau **eine** Hauptaktion in der Kopfleiste, die ihren Text wechselt (Fetch → Pull → Push); Branch-Menü mit Suche und „zuletzt benutzt“; Commit-Box unter der Dateiliste. |
| Tower | Verzweigungs-Übersicht, Drag-and-drop von Branches, Schnell-Aktionen am Hover einer Zeile, Pull/Push-Vorschau. |
| GitKraken | Grafische Übersichten (Verzweigungskarte, Launchpad); zeigt, was ein Pull tun würde. |
| Lazygit | Alles per Taste, Hilfeleiste unten zeigt die Tasten des aktuellen Fensters; Auswahl mehrerer Commits für Squash. |
| JetBrains, VS Code | Branches-Popup (⌃`/Statusleiste) mit Suche über lokal und remote, jede Zeile mit Aktionsmenü; „Navigate back/forward“; Befehlspalette mit Modi; Diff-Minimap. |

---

## 2. Entscheidungen dieses Konzepts

1. **Eine Befehlspalette ist der universelle Eingang (⌘K).** Jede Aktion jeder Erweiterung (Kit-`gitActions`, `commitFormActions`, `rangeActions`, Zusatz-Aktionen) ist darüber erreichbar, mit Kürzel-Anzeige, Verlauf (zuletzt benutzt zuerst) und Modi per Präfix (`>` Befehle, `#` Commits, `@` Branches/Tags, `/` Dateien, `?` Hilfe). ⌘P bleibt der Schnellwechsel der Repositories (unverändert, Welle 1/7), ⌘B ist der Branch-Schnellwechsel (Abschnitt 5). Das „…“-Schubladenmenü verschwindet; was dort stand, ist in der Palette und an dem Ort, an dem es hingehört (Tabelle 4.3).
2. **Das Fenster hat fünf feste Zonen:** Tab-Leiste, **Kontextleiste** (neu: Navigation, Branch, Abgleich, KI, Suche), Seitenleiste (nur Referenzen), Hauptbereich (eine Ansicht), **Inspektor** rechts (neu), Statuszeile. Der Hauptbereich ist nie leer: schmutziger Arbeitsbaum → Änderungen, sauberer → Verlauf.
3. **Eine Hauptaktion je Bildschirm,** und sie ist die gelbe: Änderungen = „Commit“, Verlauf = keine (die Auswahl bestimmt, was angeboten wird), Konflikt = „Mark as resolved / Continue“, Abgleich = die Schaltfläche, die der Zustand verlangt (Fetch → Pull → Push → „Resolve divergence“). Alles andere ist sekundär (Umriss) oder im Menü.
4. **Fortschreitende Offenlegung in drei Stufen:** *Täglich* (sichtbar, mit Taste), *Gelegentlich* (Palette und Kontextmenü, mit Plan), *Profi* (Palette, Einstellung schaltet Zusatzflächen ein: Staging-Modus, Terminal, Vim-Tasten, Rebase-Editor-Details). Keine Stufe ist hinter einer anderen versteckt, die Palette findet alle.
5. **Navigationshistorie (zurück/vor)** ist ein Speicher von Ansicht + Auswahl, ⌘[ / ⌘], Maustasten 4/5, Pfeile in der Kontextleiste. Das Gegenstück „zurück zum vorigen Branch“ liegt im Strang `wave8/back` (Operation `switch -` im Kern plus Navigationsspeicher); **dieser Welle gehört nur die Oberfläche darum** (Abschnitt 6). Es wird nichts doppelt gebaut.
6. **Abgleich Remote ↔ Lokal ist immer sichtbar** (Kontextleiste, Abschnitt 7): Ahead/Behind, eingehende und ausgehende Commits, Fetch/Pull/Push als ein Klick mit Plan in einer Vorschau, „diverged“ als Bild.
7. **Grafik vor Text** (Abschnitt 8): Der Graph ist die Mitte; dazu eine Branch-Karte, ein Ahead/Behind-Diagramm, eine Vorher/Nachher-Ansicht für Rebase, ein Radar als Bild, eine Zeitleiste, ein Diff-Minimap und lokale Statistiken (nur aus dem lokalen Repository, kein Netz, kein Konto).
8. **KI sitzt am Ort der Aufgabe** (Abschnitt 9): ✨ im Nachrichtenfeld, „Explain“ an Commit, Diff und Konflikt; die Vorschau ist ein kleines Popover am Ort statt eines Dialogs, mit einer Bestätigung je Ziel (nie ohne). Die Kontextleiste hat ein ✨, das nur die KI-Aktionen der aktuellen Auswahl zeigt (Kern und Zusätze gleich). Der Inspektor hat den Reiter „Explain“; Zusätze (Pro) hängen dort ihre Panels ein. **Der Kern erwähnt Pro nirgends.**
9. **Gestaltung bleibt in den Kit-Tokens (`--rt-*`).** Neue Tokens nur als Ergänzung (Abschnitt 10). Dichte, Typografie, Symbole, Bewegung und Leerzustände werden einheitlich nachgezogen.
10. **Jedes Ziel ist testbar:** Die Klick-/Tastenzahlen der Tabelle 11 sind Playwright-Tests mit einem Zähler für echte Eingaben (`apps/dev/e2e/support/input-count.ts`, Schnittstellen-Commit). Neue Budgets in `perf/budgets.toml`: `palette_open`, `branch_switcher`, `sync_popover`, `stats_activity` (Abschnitt 14).

### 2.1 Entscheidungen des Projektverantwortlichen (28.11.2026)

Sie lösen die offenen Entscheidungen 1 bis 9 des früheren Abschnitts 16 ab; wo ein Abschnitt unten noch eine Alternative nennt, gilt diese Liste.

1. **Kürzel:** ⌘/Strg+B ist der Branch-Schnellwechsel, ⌘/Strg+\ blendet die Seitenleiste aus und ein.
2. **Commit-Box in der Änderungsansicht**, der Mini-Graph der Seitenleiste entfällt. Die Kit-Komponente `GitPanel` bleibt unverändert für RequestTailor; RepoTailor setzt seine Seitenleiste aus Kit-Teilen selbst zusammen (Strang A, C).
3. **Rohzahlen in Free:** Datei-Aktivität (V9), Commits je Autor und Änderungsumfang (V10) zeigt Free als lokale Rohzahlen ohne Rangfolge und ohne Bewertung (Listen nach Name oder Pfad sortiert, nie nach Zahl); Bewertung bleibt Pro.
4. **KI-Zustimmung:** die Vorschau bleibt bei **jedem** Aufruf (Prinzip 4: vor dem Senden anzeigen), aber als kompaktes Popover am Ort mit **einem** Klick „Send“, ohne Dialog und ohne zusätzlichen Schritt „Use message“. Überschreibungen und verwaltete Ziele (Welle 5/6) unverändert. Die Einstellung „Ask before each call“ aus 9.1 entfällt.
5. **Terminal:** der erste Strg+` fragt einmal einzeilig, ob das Terminal eingeschaltet werden soll (bleibt standardmäßig aus).
6. **Kein axe-core** (MPL-2.0, keine Lizenz-Ausnahme): die Barrierefreiheitsprüfung ist eigener Code im Playwright-Lauf (Rollen, Namen, Fokusreihenfolge, Kontrast aus den Tokens).
7. **Pull Requests in der Seitenleiste in Free:** ja, über `review.list` (im Desktop angeschlossen).
8. **`wave8/back`** (vorheriger Branch als Operation plus Navigationsspeicher, `rpt-back`) wird vor S0 gemergt, wenn er zuerst fertig ist. S0 legt `NavHistory` nach Abschnitt 6 fest (`apps/ui/src/nav/types.ts`); hat der Speicher von `back` eine andere Form, gelten die Typen von S0 und `back` passt sich an (Liste der Anpassungen im Bericht des Schnittstellen-Commits).
9. **RequestTailor bleibt bei `GitPanel`**; alle Kit-Arbeit der Welle ist additiv.

---

## 3. Informationsarchitektur

![Aufbau des neuen Fensters](welle-8/wireframe-layout.svg)

### 3.1 Zonen und ihr Inhalt

| Zone | Inhalt | Regel |
| --- | --- | --- |
| **Tab-Leiste** (bleibt) | Repo-Tabs mit Gruppen, Zusammenfassung je Tab (Branch, ↑↓, ●), „+“, rechts: Suchfeld „Search or run… ⌘K“ (öffnet die Palette), Einstellungen | Ein Tab = ein Repository oder Arbeitsbaum. Zahlen-Kürzel bleiben. |
| **Kontextleiste** (neu, 40 px) | `‹ ›` Navigation · **Branch-Schaltfläche** (⌘B) · **Abgleich-Cluster** (`↓3 ↑2`, Fetch, eine Hauptaktion) · rechts: ✨ (KI der Auswahl), Terminal (wenn eingeschaltet), Inspektor-Schalter | Der Herzschlag des Repositories, immer sichtbar, in jeder Ansicht gleich. |
| **Seitenleiste** (240 px, ⌘\\ blendet aus) | Filterfeld; Zeilen „Working copy (3)“, „History“, „Files“; darunter Referenzen als Baum: Lokale Branches (nach `/` gefaltet, mit ↑↓ und „parked“-Punkt), Remotes, Tags, Geparkt/Stashes, Worktrees, Submodule, Pull Requests | Nur Navigation und Referenzen. Kein Commit-Formular, keine Kacheln, kein Mini-Graph. Rechtsklick und Hover-Aktion an jeder Referenz. |
| **Hauptbereich** | Eine Ansicht: *Changes* (links Dateiliste + Commit-Box, rechts Diff, Minimap), *History* (Graph, Mitte), *Files*, *Compare*, *Branch map*, *Stats*, *Conflict*, *Rebase*, *Time machine* … | Jede Ansicht hat Titelzeile mit **einer** Hauptaktion und höchstens drei sekundären. |
| **Inspektor** (360 px, ⌘I) | Reiter *Details* (Commit, Datei, Branch: Metadaten, geänderte Dateien, Blame/History-Knöpfe), *Explain* (KI-Antwort zur Auswahl), Reiter aus `AppAddons.panels` | Folgt der Auswahl. Geschlossen, solange nichts ausgewählt ist und keine Antwort läuft. |
| **Statuszeile** | links Rückmeldung der letzten Aktion mit **Rückgängig ⌘Z** („Committed ‚Fix login‘ · Undo“), Hook-/LFS-/Terminal-Zustand; Mitte: Uhr-Symbol „Time machine, letzter Punkt vor 2 min“ (1 Klick); rechts Zusatz-Elemente (`statusItems`) | Der Pfad des Repositories wandert in den Tooltip des Tabs. „mock backend“ nur im Harness. |

### 3.2 Wohin geht, was heute im „…“-Menü und in den Kacheln steht

| Heute | Neu |
| --- | --- |
| Show signatures | Inspektor *Details* eines Commits (Signatur-Pille); Palette |
| Create pull request… | Aktion nach dem Push (Hinweis in der Statuszeile), Seitenleiste „Pull requests“ → „New“, Palette `>pull request` |
| Access token… | Einstellungen › Hosts; erscheint als Hinweis, wenn ein PR ein Token braucht |
| Time machine… | Statuszeile (Uhr), Palette; Ansicht bleibt |
| Try pull first… / Try the merge… | Im Abgleich-Popover als „Preview“ je Option (Probelauf) |
| Parked changes… | Seitenleiste „Parked“; Branch-Schnellwechsel zeigt den Punkt |
| Find secrets in history… | Palette (Wartung); Hinweis erscheint von selbst, wenn der Scan etwas findet |
| Interactive rebase… / Pull with rebase / Force push with lease… | Rechtsklick im Graph („Rebase from here…“, bleibt), Abgleich-Popover (Option „Pull with rebase“, Force-Push nur bei geschütztem Zustand erklärt), Palette |
| Stacked branches…, Git-Flow…, Submodules and worktrees…, Git LFS, Hooks…, Skip hooks once, Maintenance…, Practice… | Palette; Seitenleiste zeigt Abschnitte nur, wenn das Repository sie hat (Submodule, Worktrees, LFS, Stapel) |
| Open in Terminal / Finder / editor | Kontextleiste (Terminal-Symbol, wenn eingeschaltet), Rechtsklick auf den Tab, Palette |
| Paste Git command… | Palette (`>`), und wie heute Einfügen einer Zeile `git …` |
| Explain open changes | ✨ in der Kontextleiste und „Explain“ in der Änderungsansicht |
| Kacheln „Graph“, „Browse files“ | Seitenleisten-Zeilen „History“, „Files“ |
| „2 files collide with main“ (Chip) | Seitenleisten-Zeile „Radar“ (nur bei Treffern, mit Zahl) und Punkt am Branch in der Kontextleiste |

### 3.3 Weitere Wege zu jeder Aktion

Rechtsklick (Zeile im Graph, Datei, Branch, Tab), **Hover-Aktionen** an Zeilen (Dateien: Verwerfen ↶, Stagen ±, Öffnen; Branches: Wechseln, Mergen; Commits: Cherry-pick, Tag), Ziehen (Commit → Branch = Cherry-pick, Branch → Branch = Merge oder Rebase, Datei → Commit-Box = aufnehmen), Palette, Kürzel. Jede Aktion in einem Menü zeigt ihr Kürzel. Verwerfen und alles, was Arbeit vernichtet, hält vorher eine wiederherstellbare Kopie (Welle 1) und meldet es in der Statuszeile mit Undo.

---

## 4. Die Ansichten im Einzelnen

### 4.1 Änderungen (Hauptansicht bei schmutzigem Arbeitsbaum)

![Wireframe der Änderungsansicht im Fenster](welle-8/wireframe-layout.svg)

Zweispaltig: links Dateiliste mit Gruppen *Conflicts / Staged / Changes* (ohne „Stage“-Modus als eine Liste mit Häkchen wie heute), darunter die **Commit-Box** (Nachricht mit ✨, „Amend“-Häkchen, Identität als kleine graue Zeile „as Ada Lovelace“, Hauptknopf „Commit 3 files“ mit Auswahl „& Push“); rechts der **Diff inline** mit Hunk- und Zeilen-Häkchen (Teil-Commit ohne Moduswechsel: jede Zeile kann gewählt werden, die Dateiliste zeigt dann ◐), Minimap am Rand. Datei anklicken ersetzt die Diff-Seite (kein Modal). `↑/↓` wechselt die Datei, `Space` häkchen, `⌘Enter` springt in die Nachricht bzw. committet (bleibt: 2 Tasten). Hover an einer Datei: ↶ Verwerfen, ± Stage, Öffnen im Editor. Das Banner „Commits as …“ entfällt (Zeile in der Commit-Box), Hinweise erscheinen einmal als Zeile über der Liste, nie über dem Diff.

### 4.2 Verlauf (Hauptansicht bei sauberem Arbeitsbaum; der Graph ist die Mitte)

Graph mit Spur-Kopf (Branch-Namen als Pillen), Suche (`/`), Filter, Mehrfachauswahl (⇧-Klick; Rechtsklick: „Squash 3 commits“, „Cherry-pick 3“, „Compare“), Drag-and-drop wie heute. Details **im Inspektor** statt in einer eigenen Spalte, damit der Graph die Breite bekommt. Kopfzeile: Zurück-Schaltfläche entfällt (Navigationsleiste). Die Mini-Graph-Liste der Seitenleiste entfällt ersatzlos.

### 4.3 Konflikt (öffnet sich selbst)

Wenn ein Pull, Merge, Rebase oder Cherry-pick anhält, öffnet sich die erste Konfliktdatei im Drei-Spalten-Editor des Kits (heute: Banner → „Resolve“ → Datei → „By line“ → …). Block-Knöpfe „Ours / Theirs / Both“, „Explain this conflict“ (✨), nach dem letzten Block springt die Ansicht zur nächsten Datei; Hauptaktion „Continue“ (⌘Enter), Nachricht ist vorbelegt. Lockfile-Konflikte bieten „Regenerate lockfile“ an (Welle 7).

### 4.4 Weitere Ansichten

Vergleich (zwei Spalten: nur links / nur rechts, darunter Dateidiff, Abschnitt 7.3), Branch-Karte, Statistik (Abschnitt 8), Dateien, Blame, Dateiverlauf, Suche, Reflog, Zeitmaschine, Rebase-Editor, Stapel, Wartung: unverändert im Funktionsumfang, aber alle öffnen im Hauptbereich mit Zurück/Vor und ohne Modal.

---

## 5. Schnellwechsel der Branches (⌘B)

**Anforderung (Projektverantwortlicher):** von überall mit einem Tastendruck, Suche über lokale und Remote-Branches, zuletzt benutzte zuerst, Ahead/Behind und geparkte Änderungen sichtbar, Enter wechselt, ein Remote-Branch wird in einem Schritt als Tracking-Branch angelegt. **Ziel: jeder Branch in höchstens 2 Tasten plus Tippen.**

![Branch-Schnellwechsel](welle-8/wireframe-branch-switcher.svg)

- **Öffnen:** ⌘B (Strg+B), oder Klick auf die Branch-Schaltfläche der Kontextleiste, oder Palette `@`. Das Eingabefeld hat sofort den Fokus.
- **Reihenfolge ohne Eingabe:** 1. der **vorige Branch** („previous“, was `git switch -` wählt; Daten und Operation liefert `wave8/back`), 2. zuletzt benutzte (aus dem Reflog von `HEAD`, die letzten 10), 3. lokale Branches nach letzter Commit-Zeit, 4. Remote-Branches ohne lokales Gegenstück, 5. Tags (nur bei Eingabe).
- **Zeile:** Name (Treffer hervorgehoben), Pillen `↓n ↑m` gegen den Upstream, „parked“-Punkt mit Dateizahl (Parken, Welle 2), „stale 41d“ bei alten Branches, Autor des letzten Commits (suchbar), „current“-Haken, Remote-Zeilen mit „creates tracking branch“.
- **Enter:** wechselt. Mit ungesicherten Änderungen gilt die Einstellung „Switching branches“ (Parken, Welle 2): ein einzeiliger Plan unter der Liste („3 files will be parked on main and come back when you return“), kein Dialog. Bei Remote-Zeile: legt `feature/x` aus `origin/feature/x` mit Upstream an und wechselt, **ein** Schritt, ein Undo. **⌘Enter:** in neuem Arbeitsbaum öffnen (Worktree, wenn eingeschaltet). **⌥Enter:** Menü der Zeile (Merge in current, Compare, Rename, Delete, Copy name).
- **Neu anlegen:** keine Treffer oder letzte Zeile „+ Create branch ‚fea‘ from main“ (Enter); `⇥` ändert den Startpunkt (aktueller Branch, Remote-Branch, Commit der Auswahl).
- **Leistung:** Liste und Filter sind lokal, Budget `branch_switcher` (< 16 ms je Tastendruck bei 5 000 Refs).
- Der Branch-Wechsel aus der Seitenleiste (Doppelklick, Hover-Aktion „Switch“) und aus dem Graph (Doppelklick auf eine Branch-Pille) ist derselbe Befehl.

---

## 6. Navigation: zurück und vor

- **Speicher** `NavHistory` (je Fenster, im Speicher, nie auf Platte): Einträge `{ tab, view, selection: { commit?, path?, line? } }`; jede Ansicht, die der Nutzer aufruft, und jede Auswahl eines Commits oder einer Datei ist ein Eintrag (Auswahl innerhalb derselben Ansicht ersetzt den Eintrag nach 1 s, damit ↑/↓ die Historie nicht flutet). Höchstens 100 Einträge.
- **Bedienung:** `⌘[` / `⌘]` (macOS), `Alt+←` / `Alt+→` (Windows), Maustasten 4/5, Pfeile in der Kontextleiste (mit Tooltip „Back to Graph · ⌘[“). Schließen einer Ansicht = Zurück.
- **Integration mit `wave8/back`:** Der Strang `wave8/back` (Worktree `rpt-back`) baut die Operation „zum vorigen Branch“ im Kern und einen Navigationsspeicher. **Diese Welle baut weder das eine noch das andere noch einmal.** Verabredung: Strang A (Shell) verbraucht `NavHistory` aus `apps/ui/src/nav/**`; liefert `back` ihn mit anderen Namen, bildet A ihn in einer Adapterzeile auf die oben genannte Form ab. Strang B (Palette/Branches) verbraucht die Operation „previous branch“ über das, was `back` im Kern und in `Backend` bereitstellt; solange `back` nicht gemergt ist, programmieren A und B gegen die Schnittstelle dieses Abschnitts (Mock-Umsetzung im Schnittstellen-Commit, siehe Abschnitt 12). Dateien von `back` bleiben bei `back`.
- **Zurück** ändert nie das Repository (Ansicht und Auswahl, keine Git-Aktion). „Zurück zum vorigen Branch“ ist dagegen eine Git-Operation mit Plan und Undo (Kern).

---

## 7. Abgleich Remote ↔ Lokal

**Anforderung:** immer sichtbarer Zustand, eingehend/ausgehend auf einen Blick, Fetch/Pull/Push mit einem Klick und Plan, „diverged“ grafisch erklärt, Vergleich lokal ↔ remote als Ansicht.

### 7.1 Abgleich-Cluster (Kontextleiste)

![Ahead/Behind-Diagramm](welle-8/wireframe-sync-diagram.svg)

`[ ↓3 ↑2 ⟳ ]` neben der Branch-Schaltfläche, plus **eine Hauptaktion**, die der Zustand wählt:

| Zustand | Schaltfläche (gelb) | Klick tut | Plan (Hover/Popover) |
| --- | --- | --- | --- |
| nichts zu tun | „Fetch“ (grau) | holt | „Fetched 12 s ago“ |
| nur hinter (↓n) | **Pull ↓3** | Fast-forward-Pull | „3 commits from origin/main, fast-forward, 4 files“ |
| nur voraus (↑m) | **Push ↑2** | Push | „2 commits to origin/main“ |
| beides | **Resolve ↓3 ↑2…** | öffnet das Diagramm | Optionen Pull (merge), Pull with rebase, Compare; mit Vorher/Nachher-Graph und Git-Befehl |
| kein Upstream | **Publish branch** | Push mit Upstream | „Creates origin/feature/x“ |
| Konflikt erwartet (Radar) | wie oben, mit ⚠ | Preview zuerst | „2 files would collide“ |

Ein Klick auf `↓3` oder `↑2` öffnet das **Popover**: die Commits der Seite (Betreff, Autor, Alter), Dateien, die Aktion mit Plan; Enter führt aus. Force-Push wird nie als Standard angeboten (nur im Fall „rewritten“ mit Lease und Backup, wie Welle 3, und nie auf geschützten Branches). Jede Option hat „Preview“ (Probelauf, Welle 2) und nach der Ausführung Undo in der Statuszeile. Hintergrund-Fetch (Welle 1) hält die Zahlen aktuell; ein Fehler (Netz, Anmeldung) erscheint als ⚠ am Cluster mit Text im Tooltip, nie als Dialog.

### 7.2 Diverged als Bild

Das Popover zeichnet gemeinsame Basis, lokalen Arm (↑) und Remote-Arm (↓) wie im Wireframe; Klick auf einen Arm listet seine Commits, Hover zeigt die Dateien, die beide Seiten berühren (rot). Die Erklärung steht in einem Satz: „You and origin/main both added commits since 4f4a40b.“

### 7.3 Vergleich (Ansicht „Compare“)

Eingänge: Rechtsklick auf Branch/Commit „Compare with…“, Auswahl zweier Zeilen (⌘-Klick) im Graph oder in der Seitenleiste, Palette `>compare`, Popover „Compare“, Branch-Schnellwechsel (⌥Enter). Ansicht: oben zwei Auswahlfelder (links/rechts, tauschbar ⇄, Voreinstellung lokal ↔ Upstream), **Zwei-Spalten-Liste „nur links“ / „nur rechts“** (Commits), darunter Dateiliste mit +/−-Balken und Diff inline; Kopfzeile: Ahead/Behind-Diagramm der beiden.

---

## 8. Visualisierungen

Regel: jede Grafik ist reines SVG/Canvas im Kit (`packages/git-ui/src/viz/**`, keine neue Abhängigkeit, Lizenz-Gates bleiben), hat eine Textform für Screenreader (Tabelle oder Liste), folgt Hell/Dunkel über Tokens, bleibt bei 100 000 Commits bedienbar (Budgets) und berechnet nur aus lokalen Daten.

| # | Visualisierung | Heute | Wo | Strang |
| --- | --- | --- | --- | --- |
| V0 | **Commit-Graph als Mitte**, Drag-and-drop (`graphDrops`: Commit auf Branch, Branch auf Branch, Umsortieren), Vorab-Spuren beim Ziehen („drop zone“ leuchtet mit der Aktion beschriftet) | **vorhanden** (Kit, `rebase/drops.ts`); Ziehvorschau neu | Verlauf | C/E |
| V1 | **Branch-Karte** (U-Bahn-Plan: Branches als Linien, Abzweig-/Merge-Punkte, ↑↓ an den Enden, Stapel eingefärbt, alte Branches gedimmt; Klick = Branch, Doppelklick = wechseln) | neu | Ansicht „Branch map“, Seitenleiste „Branches“ (Mini-Vorschau) | E |
| V2 | **Ahead/Behind-Diagramm** (gemeinsame Basis, zwei Arme) | neu | Abgleich-Popover, Vergleich, Branch-Schnellwechsel (Mini) | D |
| V3 | **Diverged-Erklärung** mit Vorher/Nachher je Option (Pull-merge, Pull-rebase) | neu | Popover | D |
| V4 | **Rebase-Vorschau Vorher/Nachher** (zwei Graph-Ausschnitte nebeneinander, geänderte Commits farbig, neue Ids als Pfeile; Quelle `DryRun.graph`, exakt) | Liste; Graph-Daten **vorhanden** | Rebase-Editor, Squash, Pull-rebase | C |
| V5 | **Konflikt-Radar als Bild** (Matrix Dateien × Ziele: Upstream, Default-Branch, offene PRs; Zellen grün/gelb/rot; Klick = Zeilenbereiche) | Textliste | Ansicht `radar/forecast`, Punkt in der Kontextleiste | E |
| V6 | **Zeitleiste der Zeitmaschine** (Zeitachse mit Marken für Operationen und Schnappschüsse, Höhe = Zahl geänderter Dateien, Vorschau beim Überfahren) | Regler + Liste | Ansicht `timemachine` | E |
| V7 | **+/−-Balken** je Datei in jeder Dateiliste und je Commit im Graph (Summe als schmaler Balken) | neu | Änderungen, Commit-Details, Vergleich | C |
| V8 | **Diff-Minimap** (Streifen am Rand mit Hunks; Klick springt) | neu (Kit `w8/viz`, für die virtualisierte `TextDiff`) | jeder Textdiff | E |
| V9 | **Datei-Aktivität im Dateibaum** (Balken „Änderungen in 90 Tagen“, Farbe = Alter der letzten Änderung) | neu | Ansicht „Files“ | E |
| V10 | **Statistik (lokal):** Commit-Kalender (Jahr als Raster), Commits je Autor, Wochentag/Uhrzeit, Aktivität über Zeit, je Pfad filterbar | neu (Free, nur lokale Daten) | Ansicht „Stats“ | E |
| V11 | **Stapel-Diagramm** (senkrechte Kette mit PR-Zustand und „needs restack“-Pfeilen) | Liste | Ansicht `stacks/overview` | E |
| V12 | **Alter und Zustand von Branches** (Streifen in der Wartung und im Schnellwechsel; Kandidaten zum Aufräumen) | Liste | Wartung, ⌘B | B/E |
| V13 | **Platz-Treemap** (größte Objekte/Dateien als Flächen) | Liste „Large files“ | Wartung | E |
| V14 | **Blame nach Alter** (Rand in 6 Altersstufen) | Blame ohne Färbung | Blame | E |
| V15 | **Zusammenfassungs-Sparklines** je Tab (Commits der letzten 4 Wochen) | neu | Tab-Tooltip, Schnellwechsel ⌘P | E |

**Pro bleibt Pro:** Review-Laufzeiten, Wissensinseln je Modul, Code-Hotspots (Aktivität × Komplexität) und alle KI-Auswertungen aus „Insights“ (`repotailor-pro/ui/src/insights`). Free zeigt nur Rohzahlen aus dem lokalen Log (V9, V10, V15), keine Bewertung und keine Auswertung über Personen hinaus „Commits je Autor“. *Abgrenzung zu „Hotspots“: Entscheidung 3 in 2.1.* Die Berechnung liegt als Befehle im Kern (`rpt_app::stats`, Abschnitt 12), läuft im Hintergrund-Thread mit Abbruch, ohne Netz.

---

## 9. KI-Assistenten

### 9.1 Free (eigener Schlüssel, opt-in, wie Welle 4/5)

| Ort | Heute | Neu |
| --- | --- | --- |
| Commit-Nachricht | „More commit message actions“ → „Suggest message“ → Vorschau-Dialog → Senden → „Use message“ | ✨-Knopf **im** Nachrichtenfeld (⌘⇧G). **Jeder** Aufruf: kleines **Popover am Knopf** statt Dialog: „To api.anthropic.com · claude-sonnet · 316 B · 1 secret masked“ und `[Show what is sent]` `[Send ⏎]` (ein Klick oder Enter, Entscheidung 4). Das Ergebnis **strömt ins Feld**, `Esc`/⌘Z stellt den alten Text wieder her. Kein „Use message“-Schritt. |
| Commit/Diff/Datei erklären | Menüeintrag „Explain commit“ | Schaltfläche „✨ Explain“ in der Kopfzeile von Commit-Details und Diff, Taste `⌘⇧E` auf der Auswahl; Antwort im Inspektor-Reiter *Explain* (strömt, ist kopierbar, „Ask a follow-up“ nicht in Free) |
| Konflikt | keine | „✨ Explain this conflict“ am Block (erklärt, schlägt nichts vor) |
| Einrichten | Einstellungsseite | Wenn keine KI eingerichtet ist, zeigt ✨ **nicht** automatisch etwas an: nur die Palette kennt „AI: Set up with your own key…“, und der erste Start fragt einmal („Use AI? You bring your own key, nothing is sent without your OK“) mit „Not now“ als Vorgabe |

**Zustimmung bleibt vollständig** (Prinzip 4): Maskierung, Richtlinie (`ai.enabled`, Gerät aus), Anzeige von Ziel, Größe und maskierten Werten vor jedem Aufruf (Entscheidung 4; bei einer Überschreibung, Welle 5 `ProviderOverride`, wie bisher). Die Vorschau wird schmaler (Popover), nicht schwächer; „Show what is sent“ öffnet den rohen Aufruf wie heute. Der Kern-Weg (`Ai::preview_task`/`run_task`) bleibt der einzige.

### 9.2 Ein einheitlicher KI-Eingang

Das ✨ der Kontextleiste öffnet die Palette **gefiltert auf KI-Aktionen der aktuellen Auswahl** (Auswahl = Commit → „Explain commit“; Änderungen → „Suggest message“, „Explain changes“; Konflikt → „Explain conflict“). Aktionen kommen aus denselben Erweiterungspunkten wie alle anderen (Kit `ExtensionAction`), erhalten eine neue optionale Eigenschaft `group: "ai"` (Kit-Zweig `w8/ai-inline`) und erscheinen so auch in Menüs unter einer Überschrift „AI“. Der Kern weiß nichts von Pro.

### 9.3 Pro (liegt in `repotailor-pro`, hier nur der Erweiterungspunkt)

Heute hängt Pro 19 Einträge in das Repository-Menü und kennt kein Panel. Neu, ohne Änderung der Lizenzgrenze:

- **Inline-KI-Aktionen** (Composer, PR-Autor, Konflikt-Löser, Rebase-Planer, Push-Wächter, Review vor dem Commit) hängen sich über dieselben Erweiterungspunkte mit `group: "ai"` an den Ort der Aufgabe: Composer als ✨-Aktion in der Commit-Box („Compose commits…“), Konflikt-Löser am Konfliktblock („Propose resolution“), Rebase-Planer im Rebase-Editor (`RebasePlanSource`, Welle 5), PR-Autor in „New pull request“, Push-Wächter vor dem Push (Hinweis im Abgleich-Popover), „Review changes“ als Aktion der Änderungsansicht. Sie erscheinen in der Palette unter ✨.
- **Assistenten-Panel:** `AppAddons.panels` (Welle 5) rendert künftig **Reiter im Inspektor** statt einer eigenen Leiste; Signatur `AssistantPanel { id, title, icon, component }` bleibt, ⌘⇧A öffnet den Inspektor auf den ersten Zusatz-Reiter. Dort leben die offenen Fragen: „Ask the history“, semantische Suche, Agenten-Cockpit, Freitext. Beziehung: **inline = eine Aufgabe am Ort, Panel = ein Gespräch ohne Ort.** Beide nutzen dieselbe Vorschau-/Zustimmungskomponente aus dem Kern (Kit-Komponente `ConsentPopover`), damit sich nichts anders verhält.
- Ohne Zusatz rendert der Kern nichts davon: keine leere Leiste, kein „Pro“-Hinweis, kein Menüpunkt.

---

## 10. Gestaltung

- **Tokens:** Kit-Tokens `--rt-*` bleiben die Grundlage. Ergänzt im Kit (additiv, `w8/tokens`): Dichtestufen (`--rt-row-h-compact` 24 px, `-comfortable` 30 px, Einstellung „Density“, Standard compact für Listen), Diagramm-Farben (6 kategoriale, 5 sequentielle für Aktivität, geprüft auf Kontrast in Hell und Dunkel, getrennt von der gelben Markenfarbe), Bewegungs-Tokens (`--rt-motion-fast` 120 ms, `-base` 180 ms; bei `prefers-reduced-motion` 0).
- **Typografie:** Systemschrift, 13 px Listen, 12 px Metadaten, Mono nur für Ids, Pfade, Befehle; Zahlen in Pillen tabellarisch.
- **Symbole:** ein Satz aus dem Kit (`Icon`), ein Symbol je Konzept (Branch, Remote, Tag, Stash/Parked, Commit, PR) in Seitenleiste, Graph, Palette und Menüs gleich; Aktionen mit Text **und** Symbol, wo Platz ist.
- **Farbe:** Gelb nur für die eine Hauptaktion und die Auswahl; Grün/Rot nur für Hinzugefügt/Entfernt und Zustände; ✨ hat einen eigenen Violett-Ton (Token `--rt-ai`), damit KI immer erkennbar ist.
- **Bewegung:** nur dort, wo sie erklärt (Popover 120 ms, Ansichtswechsel Überblendung 120 ms, Graph-Ziehen); keine Dekoration.
- **Leerzustände** (jeder mit einem Satz und der einen nächsten Aktion): kein Repository (zuletzt benutzte als Liste, Ordner hierher ziehen, „Clone“ mit eingefügter URL), sauberer Arbeitsbaum („Nothing to commit · History“), kein Remote („Add a remote“), keine Branches/Stashes (Abschnitt ausgeblendet), kein Treffer, Fehler (Text + „Try again“, nie nur Rot).
- **Erster Start:** ein Bildschirm: Ordner ablegen oder wählen, zuletzt benutzte (aus `recent.json`), „Clone“ (URL aus der Zwischenablage wird erkannt), in 3 Zeilen Identität (Name, E-Mail, Profil), dann „Use AI?“ (Vorgabe aus), Dichte, Hell/Dunkel/System. Danach nie wieder.
- **Rückmeldung:** jede Aktion meldet in der Statuszeile in Klartext, was geschah („Pushed 2 commits to origin/main“, „Switched to feature/login, 3 files parked“) mit `Undo ⌘Z` (6 s sichtbar, danach im Menü der Uhr „Recent actions“), Fehler als Zeile mit Ursache und einer Handlung, Dialoge nur, wenn Eingabe nötig ist. Kein Toast, der Inhalt verdeckt.
- **Barrierefreiheit:** jede Aktion per Tastatur, sichtbarer Fokusring (2 px, Kontrast ≥ 3:1), alle Listen mit Pfeiltasten (Vim-Tasten bleiben optional), Rollen und Namen für Palette, Popover, Karten; Kontrast ≥ 4,5:1 für Text in Hell und Dunkel; jede Grafik mit Textform; `prefers-reduced-motion`, Zoom bis 200 %; ein Test (eigener Code im Playwright-Lauf: Rollen, Namen, Fokusreihenfolge, Kontrast aus den Tokens; kein axe-core, Entscheidung 6) prüft die Hauptbildschirme.
- **Hell/Dunkel/System:** Einstellung in der Palette und in den Einstellungen; Bildschirmfotos beider Modi sind Teil der Abnahme.

---

## 11. Tastenkürzel (neu und bestehend)

| Taste (macOS / Windows) | Wirkung | Status |
| --- | --- | --- |
| ⌘K / Strg+K | Palette (Befehle, `#` Commits, `@` Branches, `/` Dateien) | neu |
| ⌘B / Strg+B | Branch-Schnellwechsel | neu |
| ⌘P / Strg+P | Repository-Schnellwechsel (`group:`) | besteht |
| ⌘[ , ⌘] / Alt+← , Alt+→ | zurück, vor | neu |
| ⌘\\ | Seitenleiste ein/aus | neu |
| ⌘I | Inspektor ein/aus | neu |
| ⌘⇧A | Inspektor auf Zusatz-Reiter (wenn Panels da sind) | besteht (ändert das Ziel) |
| ⌘⇧G | ✨ Nachricht vorschlagen (in der Commit-Box) | neu |
| ⌘⇧E | ✨ Auswahl erklären | neu |
| ⌘Enter | Nachricht fokussieren / committen | besteht |
| ⌘Z | Rückgängig (Operation) | besteht |
| ⌘⌥↓ / ⌘⌥↑ | Pull / Push (mit Plan im Popover) | neu |
| ⌘⇧R | Fetch | neu |
| `/`, `n`, `N` | Suche im Graph | besteht (Vim) / neu ohne Vim |
| Strg+` | Terminal (beim ersten Druck: einzeilige Frage „Turn on the built-in terminal?“) | besteht, Frage neu |
| ⌘, / ⌘1…9 / Strg+Tab | Einstellungen / Tabs | besteht |

Die Palette zeigt zu jeder Aktion ihr Kürzel; Konflikte mit Eingaben in Textfeldern gelten wie heute (Kürzel mit ⌘ wirken im Feld, einzelne Buchstaben nie).

---

## 12. Klick- und Tastentabelle (heute → Ziel)

Zählweise: Klick = ein Mausklick oder Tipp; Taste = ein Tastenakkord (⌘Enter = 1); **Tippen** (Namen, Nachrichten, Suchtext) zählt nicht, wird mit `+T` vermerkt. „Heute“ ist gemessen oder aus den Quellen/E2E-Tests abgeleitet (`apps/dev/e2e`). Jedes Ziel hat einen Test (Spalte Test) mit dem Zähler `input-count.ts`, der echte `pointerdown` und Tastendrücke außerhalb von Textfeldern zählt und das Endergebnis prüft.

| ID | Aufgabe | Heute (Pfad) | Probleme | Ziel (Pfad) | Test |
| --- | --- | --- | --- | --- | --- |
| T-01 | Repository öffnen | ⌘O + Ordnerwahl (1 Taste) oder „Open repository“ (1 Klick) | leerer Bildschirm, ohne Liste der letzten | Klick auf ein „Recent“ (1) oder Ordner ziehen (1 Geste), ⌘O bleibt | `w8-shell` |
| T-02 | Repository klonen | „Clone…“ (1) + URL `+T` + Ordner wählen + „Clone“ (≥ 3) | URL in der Zwischenablage ungenutzt | ⌘V auf dem Startbildschirm oder in ⌘P erkennt die URL: Dialog vorbefüllt, Enter (1 Taste + Ordner) | `w8-shell` |
| T-03 | Repository wechseln | ⌘P + `T` + Enter (2 Tasten) oder Tab-Klick (1) | – | unverändert, Zeilen zeigen Sparkline und ↓↑ | `switcher.spec` |
| T-04 | Sehen, was sich geändert hat | Liste in der Seitenleiste (0), Datei öffnen = Klick → **Modal** (1) | zwei Orte, Modal | Änderungen sind die Startansicht (0), Datei = Klick oder ↓ (1) → Diff inline | `w8-changes` |
| T-05 | Alles committen | ⌘Enter, `T`, ⌘Enter (2 Tasten, Budget 3) | – | gleich (≤ 2 Tasten), Fokus im Feld nach dem ersten ⌘Enter | `keystrokes.spec` (bleibt) |
| T-06 | Einige Zeilen committen | Modus „Stage before committing“ (1 Klick, Einstellung) + Datei (1) + Zeilen (n) + Stage (1) + Commit | Moduswechsel, Modal-Diff | Datei (1) + Zeilenhäkchen (n) + ⌘Enter ×2; kein Modus | `w8-changes` |
| T-07 | Nachricht mit KI | „…“ (1) + „Suggest message“ (1) + Senden (1, nur 1. Mal) + „Use message“ (1) = 3–4 Klicks | Dialog, Roh-Prompt, Menü | ✨ (1 Klick oder ⌘⇧G = 1 Taste); Enter (1 Taste) im Popover bei jedem Aufruf; Text strömt ins Feld | `w8-ai` |
| T-08 | Letzten Commit ändern (amend) | „…“ (1) + „Change last commit…“ (1) + Assistent (≥ 2) | versteckt, 4+ Klicks | Häkchen „Amend“ in der Commit-Box (1), Nachricht lädt, ⌘Enter | `w8-changes` |
| T-09 | Branch wechseln | Branch-Schaltfläche (1) + Name (1) = 2 Klicks; nur lokale; ohne Suche | keine Suche, kein Remote | ⌘B + `T` + Enter (2 Tasten) | `w8-branches` |
| T-10 | Zum vorigen Branch zurück | Branch-Schaltfläche + Name suchen (2 Klicks, Name muss bekannt sein) | kein „previous“ | ⌘B + Enter (2 Tasten; erste Zeile ist „previous“) | `w8-branches` (mit `back`) |
| T-11 | Branch anlegen | Branch-Schaltfläche (1) + „New branch…“ (1) + Name `+T` + Anlegen (1) = 3 | Dialog | ⌘B + Name `+T` + Enter auf „Create ‚…‘ from main“ (2 Tasten) | `w8-branches` |
| T-12 | Remote-Branch auschecken | Seitenleiste scrollen + Rechtsklick + Eintrag (≥ 3 Klicks) | tief | ⌘B + `T` + Enter (2 Tasten), Tracking-Branch entsteht | `w8-branches` |
| T-13 | Pull | Abgleich-Menü (1) + „Pull“ (1) = 2 | Pull nicht primär | Klick auf **Pull ↓3** (1) | `w8-sync` |
| T-14 | Push | „Push 2“ (1) | Plan nicht sichtbar | **Push ↑2** (1), Plan im Tooltip/Popover; ⌘⌥↑ (1 Taste) | `w8-sync` |
| T-15 | Fetch | Menü (1) + „Check for changes“ (1) = 2 | benannt wie eine Prüfung | ⟳ im Cluster (1) oder ⌘⇧R (1) | `w8-sync` |
| T-16 | Divergenz verstehen und lösen | „…“ (1) + „Try pull first…“ (1) + Dialog (≥ 2) | kein Bild | Klick auf **Resolve** (1) → Diagramm, Option wählen (1) | `w8-sync` |
| T-17 | Pull Request erstellen | „…“ (1) + „Create pull request…“ (1) + Titel `+T` + Senden (1) = 3 | versteckt | Hinweis nach dem Push „Create pull request“ (1) → Formular vorbelegt → ⌘Enter (1) | `w8-sync` |
| T-18 | Pull Requests ansehen | Free: Radar zeigt offene PRs nur als Zeilen, sonst Host im Browser | nicht in der Seitenleiste | Seitenleiste „Pull requests“ (1 Klick) → Liste, Klick = Ansicht mit Diff (2) | `w8-shell` (◐ je nach Kit-`review.list`) |
| T-19 | Konflikt lösen (1 Datei, 1 Block) | Pull (2) + „Resolve“ (1) + Datei „By line“ (1) + Block (1) + „Resolve“ (1) + Nachricht `+T`, Commit (1) ≈ 7 | Weg durch 4 Ansichten | Pull (1) → Konfliktansicht öffnet selbst (0), Block „Theirs“ (1), ⌘Enter (1 Taste) | `w8-changes` |
| T-20 | Branch mergen | Branch-Menü (1) + „Merge into main…“ (1) + Bestätigen (1) ≈ 3 | – | Branch auf Branch ziehen (1 Geste) oder ⌘K `merge feat` Enter (2 Tasten) mit Plan unter der Liste | `w8-palette` |
| T-21 | Interaktiver Rebase / Squash der letzten 3 | „…“ (1) + „Interactive rebase…“ (1) + 2 Zeilen je Menü (4) + Start (1) = 7 | versteckt, viel Klicken | 3 Zeilen wählen (Klick, ⇧-Klick = 2) + Rechtsklick „Squash 3 commits“ (1) + Vorher/Nachher bestätigen (1 Taste) | `w8-graph` |
| T-22 | Cherry-pick | Rechtsklick (1) + „Copy this commit to main“ (1) = 2 | Name | Rechtsklick (1) + „Cherry-pick to main“ (1), oder Ziehen (1 Geste) | `w8-graph` |
| T-23 | Commit finden | „Graph“ (1) + Suchfeld (1) + `T` | zwei Schritte | ⌘K `#` + `T` + Enter (2 Tasten); im Graph `/` | `w8-palette` |
| T-24 | Dateiverlauf | „Browse files“ (1) + Pfad (≥ 2) + „File history“ (1) ≥ 4 | tief | Palette `/` + Datei + Enter (2 Tasten), dann „History“ (1) oder Rechtsklick auf eine Datei (2) | `w8-palette` |
| T-25 | Blame | wie T-24: ≥ 4 | tief | Datei im Diff/Baum: `B` (1 Taste) oder Palette (2) | `w8-palette` |
| T-26 | Zwei Branches vergleichen | Branch-Menü (1) + „Compare with“ (1) + Ziel (1) = 3, nur Liste | nur Dateien | ⌘-Klick auf zwei Branches (2) + „Compare“ (1) oder ⌥Enter im ⌘B; zwei-spaltige Ansicht | `w8-sync` |
| T-27 | Änderungen parken | „More for changes“ (1) + „Park changes…“ (1) + Bestätigen (1) = 3 | Dialog | Hover-Aktion „Park“ (1) in der Kopfzeile der Liste, Undo in der Statuszeile | `w8-changes` |
| T-28 | Letzte Aktion rückgängig | ⌘Z (1 Taste), „Undo“ in der Statuszeile (1) | Text „Changed the repository.“ vage | gleich, Text nennt die Aktion („Committed ‚Fix login‘“) | `undo.spec` + `w8-shell` |
| T-29 | Zeitmaschine öffnen | „…“ (1) + „Time machine…“ (1) = 2, in 23 Einträgen | versteckt | Uhr in der Statuszeile (1) | `w8-shell` |
| T-30 | Datei verwerfen | „More for changes“ → „Discard changes…“ verwirft **alle**; pro Datei nur im Staging-Diff (≥ 3) | kein Weg pro Datei | Hover ↶ an der Datei (1) + Undo in der Statuszeile (Kopie bleibt) | `w8-changes` |
| T-31 | Tag setzen | Rechtsklick (1) + „Tag this commit…“ (1) + Name `+T` + OK (1) = 3 | Dialog | Rechtsklick (1) + „Tag…“ (1) + Name `+T` + Enter (1 Taste) im Popover | `w8-graph` |
| T-32 | Terminal öffnen | Einstellungen (⌘, + Seite + Schalter, 3+), danach Strg+` (1) | nur nach Einstellung, sonst unsichtbar | Strg+` (1 Taste) fragt einmal „Turn on?“ + Enter (1) | `w8-shell` |
| T-33 | KI: Commit oder Diff erklären | Rechtsklick (1) + „Explain commit“ (1) + Senden (1, 1. Mal) = 2–3 | Menü | „✨ Explain“ in der Kopfzeile (1 Klick) oder ⌘⇧E (1 Taste); Antwort im Inspektor | `w8-ai` |
| T-34 | Zurück zur vorigen Ansicht | Schließen (1) → leerer Zustand | keine Historie | ⌘[ (1 Taste), Maustaste 4 (1) | `w8-shell` |
| T-35 | Befehl suchen | – (nur Menüs) | keine Palette | ⌘K + `T` + Enter (2 Tasten), Kürzel in der Zeile | `w8-palette` |

**Zusammenfassung:** 35 Aufgaben. Heute brauchen 17 davon drei oder mehr Klicks (T-02, T-06, T-07, T-08, T-11, T-12, T-17, T-19, T-20, T-21, T-24, T-25, T-26, T-27, T-30, T-31, T-32; T-19 und T-21 sieben), und sechs haben keinen direkten Weg (T-10 vorheriger Branch, T-16 Divergenz als Bild, T-18 Pull Requests in der Seitenleiste, T-30 Verwerfen je Datei, T-34 zurück, T-35 Befehl suchen). Ziel: **keine Aufgabe über drei Aktionen; Branch-Wechsel, Vorheriger, Anlegen, Remote-Checkout, Commit-Suche und Befehle in zwei Tasten (plus Tippen); Pull, Push und Fetch in einem Klick oder einer Taste;** Commit bleibt bei zwei Tasten.

---

## 13. Stränge

Gemeinsamer Ablauf wie in den Wellen davor: **Schnittstellen-Commit (S0) zuerst**, danach arbeiten die sechs Stränge parallel auf eigenen Branches in eigenen Dateien. Jeder Strang schreibt zuerst seine Abnahmetests (Arbeitsregel 3). Kit-Arbeit läuft je Strang in einem eigenen Kit-Zweig, ist **additiv** (neue Komponenten, neue optionale Eigenschaften, neue Exporte; kein bestehender Export ändert Signatur oder Verhalten) und wird vor dem Taggen gegen die Tests von RequestTailor geprüft; getaggt wird `v0.8.0` (Kit `w8/interfaces`) und danach je Zweig `v0.8.x`. Dieses Repo ändert `kit/` nie direkt.

### S0 Schnittstellen-Commit (Branch `wave8/interfaces`, Kit `w8/interfaces`)

Setzt alle gemeinsamen Dateien einmal vollständig; Stränge füllen nur Rümpfe.

- `apps/ui/src/shell/regions.ts`: Vertrag der Zonen (Kontextleiste links/rechts, Inspektor-Reiter, Statuszeilen-Elemente, Seitenleisten-Abschnitte) als Register, damit kein Strang `AppShell.svelte` anfassen muss, der ihn nicht besitzt. Erweiterungen von `AppAddons`: `toolbarItems`, `inspectorTabs`, `paletteCommands` (allgemein formuliert, ohne Pro-Bezug; `panels` wird zu Inspektor-Reitern).
- `apps/ui/src/nav/types.ts`: `NavEntry`, `NavHistory` (Abschnitt 6) mit Mock-Umsetzung; `wave8/back` ersetzt die Umsetzung.
- `apps/ui/src/commands/{types.ts,backend.ts}`, `mock/`, Tauri-Hülle `apps/desktop/src/wave8/*.ts`, `apps/desktop/src-tauri/src/{overview,stats}.rs`, `crates/rpt-app/src/{branches_overview,sync_overview,stats}.rs` (Rümpfe, `AppError::coming(8, "X", …)`), Vertragstest `contract.rs`: Typen `BranchOverview { name, kind: local|remote, upstream?, ahead, behind, parked?, last_used?, last_commit: { unix, author }, current }`, `SyncOverview { branch, upstream?, ahead, behind, incoming: CommitBrief[], outgoing: CommitBrief[], base?, touched_both: string[], fetched_at? }`, `StatsQuery { path?, since?, until? }`, `ActivityStats`, `AuthorStats`, `ChurnStats`; Befehle `branches_list` (liest), `sync_overview` (liest), `stats_activity`, `stats_authors`, `stats_churn` (lesen), alle in `READ_ONLY`; Mock mit festen Beispieldaten. Dreifach registriert, in `WAVE8_COMMANDS`.
- `apps/dev/e2e/support/input-count.ts` (Zähler für Klicks und Tasten, Abschnitt 12) und `apps/dev/e2e/w8-gate.spec.ts` (Gerüst, übersprungen, benannt nach den Punkten).
- `apps/ui/src/extensions/sync.ts` wird mechanisch geteilt: `sync.ts` (Commit-Formular und Commit-Aktionen, **Besitzer C**) und `sync-actions.ts` (Pull, Push, Fetch, Pull Request, **Besitzer D**); `extensions/index.ts` registriert alle Wave-8-Erweiterungen mit Rumpf `null`.
- `perf/budgets.toml`: `palette_open`, `branch_switcher`, `sync_popover`, `stats_activity`, `viz_branch_map` mit `pending`.
- Kit `w8/interfaces`: `ExtensionAction.group?: "ai" | …`, `packages/git-ui/src/viz/index.ts` (leere Exporte), Typen `NavEntry`.

**Gebaut (Stand des Schnittstellen-Commits; die Zeilen oben sind die Absicht, diese die Dateien):**

- Kit (`w8/interfaces`, Commit `64d8970`, noch nicht getaggt; wird `v0.8.0`): `ExtensionAction.group?: ExtensionActionGroup` (`"ai"`), Typen `NavEntry`/`NavSelection` (`packages/git-ui/src/nav.ts`, `view` ist das `GitView` des Kits oder `null` = Standardansicht), leeres `packages/git-ui/src/viz/index.ts` (aus dem Index exportiert). Rein additiv; Kit-Tests grün.
- Rust `rpt-app`: `branches_overview` (`BranchOverview`, `BranchKind`, `LastCommit`, Trait `BranchesService`, `Branches`), `sync_overview` (`SyncOverview`, `CommitBrief`, `MAX_COMMITS` = 200, `SyncOverviewService`, `SyncOverviews`), `stats` (`StatsQuery`, `ActivityStats`/`DayCount`, `AuthorStats`/`AuthorCount`, `ChurnStats`/`FileChurn`, `StatsService` mit `cancel: &AtomicBool`, `Stats`). Rümpfe antworten `AppError::coming(8, "B"|"D"|"E", …)`.
- Desktop: `overview.rs` (`branches_list` = B, `sync_overview { branch: null|<name> }` = D), `stats.rs` (`stats_activity|authors|churn { query }` = E); dreifach registriert, `WAVE8_COMMANDS` und `READ_ONLY` in `apps/desktop/src/backend.ts`; Tauri-Seite `apps/desktop/src/wave8/{branches,sync,stats}.ts`. Kein Befehl schreibt, daher keine Zeile in `WRITE_COMMANDS`; `wave8_gate.rs` `w8_12_…` prüft das.
- TypeScript: `Backend.branches: BranchesApi { list }`, `Backend.syncOverview: SyncOverviewApi { get(branch?) }`, `Backend.stats: StatsApi { activity, authors, churn }`; Typen in `types.ts`, Vertrag erneuert (`wave8_fixtures`). Mocks `commands/mock/{branches,sync-overview,stats}.ts` mit festen Beispieldaten (je ein Strang ersetzt sie durch Zahlen aus dem Mock-Git).
- `apps/ui/src/shell/regions.ts` (`Regions`, Regionen `toolbar`, `inspector`, `sidebar`, `status`, `main`, `commit-box` (Slot `assist`), `shortcut`, `palette`; Ids je Region eindeutig, `order`, `when`; `registerAddons`); `AppState.regions` und `AppState.nav`; `AppAddons.toolbarItems`, `inspectorTabs`, `paletteCommands` (`panels` landen als Inspektor-Reiter im Register). Das Register rendert nichts selbst: A zeichnet die Regionen, die anderen Stränge tragen sich ein.
- `apps/ui/src/nav/{types,memory}.ts`: `NavHistory` (Schnittstelle: `current`, `canBack`, `canForward`, `size`, `record`, `back`, `forward`, `forget(tab?)`, `subscribe`), `MemoryNavHistory` (Auswahl in derselben Ansicht innerhalb 1 s ersetzt den Eintrag, höchstens 100).
- `apps/ui/src/shortcuts.ts`: die Tabelle aus Abschnitt 11 als Daten (`SHORTCUTS`, `matchShortcut`, `shortcutLabel`).
- `extensions/sync.ts` geteilt: `sync.ts` (`syncExtension`, Commit-Formular, `commitShortcut`, Besitzer C) und `sync-actions.ts` (`syncActionsExtension`, Id `sync-actions`, Pull-Request-Aktionen und Hinweis, Besitzer D); beide teilen `syncStateFor(app)` aus `sync-state.svelte.ts`. `wave8Extensions` in `extensions/index.ts`: `palette.ts`, `branches.ts` (B), `viz.ts` (E), Rumpf `null`. Einstellungsseite `settings/appearance.ts` (A, `null`).
- `apps/dev/e2e/support/input-count.ts` (`trackInputs`, `TARGETS` = Ziele der Tabelle 12), Selbsttest `input-count.spec.ts`, `w8-gate.spec.ts` (übersprungen), `crates/rpt-app/tests/wave8_gate.rs`. Budgets in `perf/budgets.toml` (`pending = "8, X"`), Tabelle in `perf/README.md`.

### Strang A – Fenster, Navigation, erster Start, Gestaltung (`wave8/a-shell`, Kit `w8/layout`, `w8/tokens`)

Kontextleiste, Seitenleiste neu (Referenzbaum mit Filter, ohne Formular/Kacheln/Mini-Graph), Inspektor, Statuszeile (Rückmeldung mit Undo, Uhr, Pfad im Tooltip), Navigationshistorie (Verbraucher von `wave8/back`), Leerzustände, erster Start, Dichte/Hell-Dunkel, Fokus und Barrierefreiheit der Hülle.

- Dateien: `apps/ui/src/shell/{AppShell,Sidebar,StatusBar,RepoTabs}.svelte` (Besitzer A), neu `shell/{ContextBar,Inspector,FirstRun,EmptyState}.svelte`, `apps/ui/src/nav/**` (Verbraucher; Besitz bei `back`), `apps/ui/src/styles/**`, `apps/ui/src/state/{app.svelte.ts,git-host.ts}`, `apps/ui/src/settings/{appearance.ts}`, Tests `apps/dev/e2e/w8-shell.spec.ts`, `apps/ui/src/shell/*.test.ts`.
- Kit `w8/layout`: `packages/shell/src/**` (SplitPane, Inspector-Rahmen, optionale Eigenschaften), `w8/tokens`: `packages/ui/src/styles/tokens.css` (nur Ergänzungen).
- Darf minimal anfassen: `apps/ui/src/addons.ts` (nur die Typen aus S0 verdrahten).
- Aus S0: `regions.ts` zeichnen (Kontextleiste `toolbar` links/rechts, Inspektor `inspector`, Seitenleiste `sidebar`, Statuszeile `status`, Standardansicht `main`) und `AppState.nav` verbrauchen (`NavHistory`, Typen in `nav/types.ts`; `AppAddons.panels` sind schon Inspektor-Reiter im Register); Tastenzeile ⌘\\ und ⌘I in `AppShell`. Neue Dateien: `shell/{ContextBar,Inspector,FirstRun,EmptyState}.svelte`, `settings/appearance.ts` (Rumpf `null`, Seite füllen), Test `shell/regions.test.ts` bleibt, `nav/memory.test.ts` bleibt. Die Seitenleiste setzt A aus Kit-Teilen zusammen (Entscheidung 2); `GitPanel` wird dort nicht mehr benutzt.

### Strang B – Palette und Branch-Schnellwechsel (`wave8/b-palette`, Kit `w8/palette`)

Palette (⌘K) mit Modi, Verlauf und Kürzel-Anzeige; alle Erweiterungsaktionen werden Befehle; Branch-Schnellwechsel (⌘B) mit lokal+remote, Zuletzt, Ahead/Behind, Geparkt, Anlegen, Remote-Checkout in einem Schritt; Kürzel-Tabelle (Abschnitt 11).

- Dateien: `apps/ui/src/palette/**`, `apps/ui/src/branches/**`, `apps/ui/src/extensions/palette.ts`, `crates/rpt-app/src/branches_overview.rs`, `apps/desktop/src-tauri/src/overview.rs` (nur `branches_list`), `apps/desktop/src/wave8/branches.ts`, `apps/ui/src/shortcuts.ts`, Tests `apps/dev/e2e/w8-{palette,branches}.spec.ts`, `crates/rpt-app/tests/branches_overview.rs`.
- Kit `w8/palette`: `packages/shell/src/CommandPalette.svelte` (Modi, Gruppen, Verlauf, Kürzel; bisherige Eigenschaften unverändert), `packages/git-ui/src/builtin-actions.ts` (+ `commandsFor(target)` als neuer Export).
- Verbraucht von `wave8/back`: Operation „vorheriger Branch“.
- Darf minimal anfassen: `shell/AppShell.svelte` **nur** die Tastenzeile für ⌘K/⌘B (eine Zeile über `regions.ts`), `shell/QuickSwitcher.svelte` (Zeilen mit Sparkline, falls Strang E sie liefert: nur Aufrufstelle).
- Aus S0: `shortcuts.ts` (Tabelle fertig, B baut die Zuordnung: Einträge in `regions.shortcut` mit der Id aus `SHORTCUTS`, Aufruf aus der einen Tastenzeile in `AppShell`), `palette`-Region und `AppAddons.paletteCommands` (alle Kit-`gitActions` kommen aus `commandsFor(target)` dazu), `extensions/{palette,branches}.ts` (Rümpfe `null`), `BranchesApi.list()` (Mock mit festen Zeilen, B ersetzt durch Zeilen aus dem Mock-Git), Körper `crates/rpt-app/src/branches_overview.rs` (Regeln im Modulkommentar). „Vorheriger Branch“ kommt von `wave8/back` (`Backend.back`); bis dahin Zeile ohne Wirkung.

### Strang C – Änderungen, Commit, Konflikt, Graph-Aktionen (`wave8/c-changes`, Kit `w8/changes`)

Zweispaltige Änderungsansicht mit Inline-Diff und Zeilen-Häkchen ohne Modus, Commit-Box (Amend, Identität als Zeile, ✨-Platz), Hover-Aktionen und Kontextmenü an Dateien (Verwerfen mit Kopie, Parken), selbst öffnende Konfliktansicht mit Block-Knöpfen, Mehrfachauswahl im Graph („Squash n“, „Cherry-pick n“), Rebase-Vorschau Vorher/Nachher (V4), +/−-Balken (V7), Ziehvorschau (V0).

- Dateien: `apps/ui/src/workspace/**` (neu: Änderungsansicht), `apps/ui/src/staging/**`, `apps/ui/src/extensions/{sync,staging}.ts` (Commit-Formular-Teil), `apps/ui/src/extensions/MergeFilesView.svelte`, `apps/ui/src/rebase/**` (Vorschau, Drops), Tests `apps/dev/e2e/w8-{changes,graph}.spec.ts` und die bestehenden `commit`, `staging`, `conflict`, `keystrokes`, `rebase`.
- Kit `w8/changes`: `packages/git-ui/src/changes/**`, `panel/**` (GitPanel bleibt unverändert nutzbar; neue Komponente `ChangesWorkspace`), `conflict/**` (Autoöffnen, Block-Knöpfe als optionale Eigenschaften), `graph/**` (Mehrfachauswahl, Ziehvorschau, optional).
- Darf minimal anfassen: `shell/AppShell.svelte` (Hauptbereich-Standardansicht über `regions.ts`).
- Aus S0: Region `main` (Standardansicht: schmutzig → Änderungen, sauber → Verlauf) und `commit-box` (Slot `assist` für ✨ von F; Props `CommitBoxProps` mit `message.get/set` und `paths`); `extensions/sync.ts` gehört C (nur Commit-Formular und `commitShortcut`), `syncStateFor(app)` bleibt gemeinsam (C liest nur `template`). Die Konfliktansicht öffnet sich selbst; Lockfile-Aktion und Banner bleiben (`AppAddons.conflictBanners`).

### Strang D – Abgleich und Vergleich (`wave8/d-sync`, Kit `w8/sync`)

Abgleich-Cluster mit Zustandsautomat (Fetch → Pull → Push → Resolve), Popover mit Plan, Ahead/Behind- und Diverged-Diagramm (V2, V3), Vorschau über `DryRun`, Vergleichsansicht zweispaltig (Abschnitt 7.3), Pull-Request-Hinweis nach dem Push, Fehler als ⚠ am Cluster, ⌘⌥↓/↑, ⌘⇧R.

- Dateien: `apps/ui/src/sync/**` (neu), `apps/ui/src/compare/**` (neu), `apps/ui/src/extensions/sync-actions.ts`, `crates/rpt-app/src/sync_overview.rs`, `apps/desktop/src-tauri/src/overview.rs` (nur `sync_overview`), `apps/desktop/src/wave8/sync.ts`, Tests `apps/dev/e2e/w8-sync.spec.ts`, `crates/rpt-app/tests/sync_overview.rs` (Vergleich mit echtem `git rev-list --left-right --count`, `merge-base`).
- Kit `w8/sync`: `packages/git-ui/src/sync/**` (SyncCluster, DivergeDiagram, CompareView; Datei-Diff aus dem vorhandenen `DiffView`).
- Darf minimal anfassen: `shell/ContextBar.svelte` (A) **nur** den Platz über `regions.ts` (D registriert sein Element), `extensions/index.ts` (eine Zeile).
- Aus S0: Region `toolbar` (`placement: "left"`, Element „Sync“; D trägt es in `extensions/sync-actions.ts` oder in einer eigenen Datei unter `sync/` ein, ohne `ContextBar.svelte` zu ändern), `SyncOverviewApi.get(branch?)` (Mock mit einem divergierten Beispiel, D ersetzt es), Körper `crates/rpt-app/src/sync_overview.rs` (Regeln im Modulkommentar: Zahlen gleich `git rev-list --left-right --count`, höchstens 200 Commits je Seite), `extensions/sync-actions.ts` (Besitzer D, Id `sync-actions`; der Pull-Request-Teil des alten `sync.ts`), Kürzel `pull`, `push`, `fetch` aus `SHORTCUTS` über Region `shortcut`.

### Strang E – Visualisierungen und Statistik (`wave8/e-viz`, Kit `w8/viz`, `w8/diff-minimap`)

Branch-Karte (V1), Radar als Bild (V5), Zeitleiste (V6), Diff-Minimap (V8), Datei-Aktivität (V9), Statistik-Ansicht (V10), Stapel-Diagramm (V11), Branch-Alter (V12), Treemap (V13), Blame-Färbung (V14), Sparklines der Tabs (V15). Rust: `rpt_app::stats` (Log-Lauf im Hintergrund, Abbruch, Zwischenspeicher im Speicher, kein Netz, nur lesen).

- Dateien: `apps/ui/src/viz/**` (neu: Ansichten und Adapter), `apps/ui/src/stats/**`, `apps/ui/src/radar/**` (Ansicht), `apps/ui/src/timemachine/**` (Zeitleiste), `apps/ui/src/stacks/**` (Diagramm), `apps/ui/src/maintenance/**` (Treemap, Alter), `crates/rpt-app/src/stats.rs`, `apps/desktop/src-tauri/src/stats.rs`, `apps/desktop/src/wave8/stats.ts`, `crates/rpt-app/examples/perf_stats.rs`, `scripts/perf/stats.mjs`, Tests `apps/dev/e2e/w8-viz.spec.ts`, `crates/rpt-app/tests/stats.rs` (Zahlen gegen echtes `git shortlog`/`git log --numstat`).
- Kit `w8/viz`: `packages/git-ui/src/viz/**` (Branch-Karte, Raster, Balken, Zeitachse, Treemap, Sparkline), `w8/diff-minimap`: `packages/git-ui/src/diff/**` (nur Minimap-Komponente und eine optionale Eigenschaft an `TextDiff`), `blame` (Färbung als optionale Eigenschaft).
- Aus S0: `StatsApi` und die Rümpfe in `crates/rpt-app/src/stats.rs` (Regeln im Modulkommentar: Listen nach Name/Pfad, nie nach Zahl, Abbruch über `&AtomicBool`; die Verdrahtung des Abbruchs mit dem Fenster ist E), `apps/desktop/src-tauri/src/stats.rs` (E), Kit-Platz `packages/git-ui/src/viz/index.ts` (leer, E füllt und exportiert), `extensions/viz.ts` (Rumpf `null`), Ansichten über `GitView` `extension` oder die Region `sidebar`/`palette`.

### Strang F – KI am Ort (`wave8/f-ai`, Kit `w8/ai-inline`)

✨ in der Commit-Box (Platz aus C, Registrierung über `commitFormActions`), „Explain“ an Commit, Diff, Konflikt; Inspektor-Reiter *Explain*; Zustimmungs-Popover statt Dialog (`ConsentPopover`, bei jedem Aufruf, ein Klick „Send“), Einrichtung beim ersten Start (Frage „Use AI?“, Vorgabe aus), einheitlicher ✨-Eingang (Palette gefiltert), `AppAddons.panels` → Inspektor-Reiter, Kürzel ⌘⇧G/⌘⇧E.

- Dateien: `apps/ui/src/ai/**` (Ersatz von `AiTaskDialog` durch Popover und Reiter; der Dialog bleibt als Rückfall), `apps/ui/src/extensions/ai.ts`, `apps/ui/src/settings/ai.ts`, `crates/rpt-app/src/ai/**` nur, wenn die Zustimmung je Ziel einen neuen Zustand braucht (Einstellung in `<config>/ai.json`, kein neues Gerät), Tests `apps/dev/e2e/w8-ai.spec.ts`, `crates/rpt-app/tests/ai*.rs` (bestehen weiter grün).
- Kit `w8/ai-inline`: `packages/ai-ui/src/**` (`ConsentPopover`, `InlineAiButton`, Stream-Anzeige), `packages/git-ui/src/extension*.ts` (nur `group`, aus S0).
- Darf minimal anfassen: `shell/Inspector.svelte` (A) nur über `regions.ts`; `workspace/**` (C) nur den Platz für ✨ über eine Slot-Eigenschaft aus S0.
- Aus S0: `ExtensionAction.group: "ai"` im Kit (neue optionale Eigenschaft; die Palette und die ✨-Aktion der Kontextleiste filtern darauf), Region `commit-box` Slot `assist` (✨-Knopf, `CommitBoxProps`), Region `toolbar` rechts (✨ der Kontextleiste), `AppAddons.panels`/`inspectorTabs` als Inspektor-Reiter (Reiter „Explain“ trägt F in `regions.inspector` ein), Kürzel `ai-message` und `ai-explain` aus `SHORTCUTS`; Zustimmung: Popover bei jedem Aufruf, ein Klick „Send“ (Entscheidung 4).

### Dateien, die mehrere Stränge berühren (genau geregelt)

| Datei | Besitzer | Andere |
| --- | --- | --- |
| `shell/AppShell.svelte`, `Sidebar`, `StatusBar`, `RepoTabs` | A | B: eine Tastenzeile, C: Standardansicht, beide nur über `regions.ts` |
| `extensions/index.ts` | S0 (alle Zeilen vorgesetzt) | jeder Strang füllt nur seine Datei |
| `extensions/sync.ts` / `sync-actions.ts` | C / D | – |
| `commands/types.ts`, `backend.ts`, `mock/**` | S0 | Stränge füllen Rümpfe in ihren Dateien |
| `perf/budgets.toml` | S0 | Strang nimmt `pending` seines Budgets im selben Commit weg |
| `shell/regions.ts`, `nav/types.ts`, `addons.ts` (Typen), `shortcuts.ts` (Tabelle) | S0 | Änderung am Vertrag = Schnittstellenänderung in CLAUDE.md; A rendert, B besitzt `shortcuts.ts` ab S0 |
| `commands/mock/{branches,sync-overview,stats}.ts` | S0 legt an | B, D, E ersetzen je ihre Datei durch echte Mock-Daten |
| `apps/desktop/src/wave8/{branches,sync,stats}.ts` | B, D, E (je eine Datei) | `backend.ts` gehört S0 (`WAVE8_COMMANDS`, `READ_ONLY`); `wave8/back.ts` gehört `back` |
| `src-tauri/src/overview.rs` | B (`branches_list`), D (`sync_overview`) | je eine Funktion; `stats.rs` gehört E |
| `extensions/sync-state.svelte.ts` | D | C liest `template` |
| `kit/` | nie direkt | Kit-Zweige je Strang, Tag, Zeiger anheben |

---

## 14. Abnahme

| Punkt | Test | Status |
| --- | --- | --- |
| W8-1 Klick-Budget | `w8-*.spec.ts`: jede Zeile der Tabelle 12 hat einen Test mit `input-count`; kein Ziel überschritten | ☑ alle 35 Zeilen mit `input-count`, kein Ziel überschritten: `w8-shell`, `w8-repos` (T-03), `w8-changes`, `w8-graph`, `w8-branches`, `w8-sync`, `w8-palette`, `w8-ai`, `keystrokes` (T-05); T-19 über die Pull-Taste (`git pull` auf dem divergierten Branch) |
| W8-2 Zonen | Playwright: Hauptbereich nie leer (schmutzig → Änderungen, sauber → Verlauf), Seitenleiste ohne Formular, Kontextleiste in jeder Ansicht gleich, kein Modal für Diffs (`w8-shell`) | ☑ (Strang A) |
| W8-3 Palette | ⌘K findet jede Aktion jeder Erweiterung (Test über alle `gitActions` des Mocks), Verlauf, Modi `#`, `@`, `/`, Kürzel-Anzeige; Budget `palette_open`; gebaut in Strang B (`w8-palette.spec.ts`, `collect.test.ts`) | ☑ |
| W8-4 Branch-Schnellwechsel | ⌘B: Reihenfolge, Suche lokal+remote, ↑↓/parked-Anzeige, Remote-Checkout in einem Schritt, Anlegen; mit echtem `git` verglichen (`crates/rpt-app/tests/branches_overview.rs`), 5 000 Refs unter Budget `branch_switcher`; gebaut in Strang B (`w8-branches.spec.ts`; „previous“ aus dem Reflog, die Operation kommt von `back`) | ☑ |
| W8-5 Navigation | ⌘[ ⌘], Maustasten, Zurück nach Schließen; „previous branch“ über `wave8/back` (Test dort); Navigation ändert nie das Repository (`.git` byte-gleich) | ☑ (Strang A) |
| W8-6 Abgleich | Cluster in allen sechs Zuständen (Tabelle 7.1), Zahlen gleich `git rev-list --left-right --count` (`sync_overview.rs`), Popover-Plan, Pull-Preview, Fehler als ⚠, Diverged-Diagramm | ☑ `w8-sync.spec.ts` (sechs Zustände, T-13…T-17) im Cluster der Kontextleiste von A, `sync_overview.rs`; Pull-Taste = `git pull` auch bei Divergenz |
| W8-7 Vergleich | zwei-spaltig „nur links/rechts“, Dateiliste, Tausch ⇄, gleiche Zahlen wie `git log a..b`/`b..a` | ☑ `w8-sync.spec.ts` (T-26, Tausch), `sync_overview.rs` `w8_7_…` |
| W8-8 KI am Ort | ✨ im Feld streamt ins Feld, `Esc` stellt wieder her; Zustimmung je Aufruf nie übersprungen (Test: ohne Bestätigung kein Netz, Mock zählt Aufrufe); „Explain“ im Inspektor; Pro-Hängepunkte (`group: "ai"`, `panels` → Reiter) funktionieren im Dev-Harness mit `?addons=demo`; **ohne Zusatz rendert der Kern keine Spur von Pro** (Test auf Text und Rollen) | ☑ `w8-ai.spec.ts`: ✨ in der Commit-Box (T-07 mit Budget), Antwort von „Explain“ im Inspektor-Reiter (die Hülle nimmt `REVEAL_EVENT`), ✨ der Kontextleiste öffnet die Palette nur mit KI-Aktionen (die Palette nimmt `PALETTE_EVENT`), Zustimmung je Aufruf gezählt, ohne Zusatz keine Pro-Spur |
| W8-9 Visualisierungen | V1–V15 je Rendertest und Textform; Zahlen der Statistik gegen echtes `git`; Budgets `viz_branch_map`, `stats_activity`; Kit-Tests | ☑ Strang E gebaut und grün; V15 im Tab-Tooltip und im Schnellwechsel; `stats_activity` im Release-Build gemessen: 335,5 ms bei 100 000 Commits (Budget 1 500 ms, macOS, 28.11.2026); `viz_branch_map` ca. 68 ms bei 500 Branches |
| W8-10 Gestaltung | Bildschirmfotos aller Hauptansichten hell und dunkel im Anhang der Welle, eigene Prüfung von Rollen, Namen und Kontrast ohne Befund (kein axe-core), alle Aktionen per Tastatur (Tab-Reihenfolge-Test), `prefers-reduced-motion` | ☑ (Strang A); Bildschirmfotos des fertigen Fensters in `welle-8/nachher/` (`w8-shots.spec.ts`, Anhang) |
| W8-11 Erster Start | `w8-shell`: Startbildschirm mit Recents, URL aus Zwischenablage, „Use AI?“ Vorgabe aus | ☑ (Strang A) |
| W8-12 Sicherheitsnetz unverändert | alle bisherigen Tests (`undo_all`, `wave2_gate`, `wave3_gate`, `wave4_gate`, `commit_keystrokes`, …) bleiben grün; jede neue Schreib-Aktion hat Plan, Sicherungspunkt, Undo | ☑ `scripts/check-all.sh` grün (alle Rust-Suiten, ganze Playwright-Suite); kein Befehl der Welle schreibt (`wave8_gate.rs` `w8_12_…`); Squash, Cherry-pick, Verwerfen, Parken, Pull sind Operationen mit Undo |
| W8-13 Kit-Verträglichkeit | Kit-Tests grün; RequestTailor baut und besteht seine E2E gegen jeden Kit-Tag der Welle (Vorführung durch den Projektverantwortlichen vor dem Zeiger-Anheben) | ◐ vorbereitet: RequestTailor (Stand `origin/main`, Kit v0.2.3) gegen Kit v0.8.6 im lokalen Zweig `kit-v0.8.6` (`e3984e0`, nicht gepusht): Typprüfungen, 754 Unit-Tests, `cargo test --workspace`, Clippy, Web-E2E 529 grün. Nötig waren Kit v0.8.6 (`ReviewProvider` für `Box<P>`, damit RT die seit v0.3.1 benannten Review-Arten an den Hinweis-Provider des Kits gibt) und in RT neue Felder in Literalen sowie das Menü „Revert this commit…“ (v0.8.5); offen: Vorführung und Push durch den Projektverantwortlichen |
| W8 Gate | `scripts/check-all.sh` grün auf macOS; Windows-Prüfungen von Hand; Vorführung der Tabelle 12 | ◐ `scripts/check-all.sh` grün auf macOS (6fae1a5, 28.11.2026: alle Rust-Suiten, 250 Playwright-Tests); offen: Windows-Prüfungen von Hand (`e2e:tauri`, Desktop-Build, Messung) und die Vorführung der Tabelle 12 |

### Neue Budgets (`perf/budgets.toml`, `pending` bis zum Strang)

`palette_open` ≤ 50 ms (Tastendruck bis erstes Ergebnis, 500 Befehle); `branch_switcher` ≤ 16 ms je Tastendruck bei 5 000 Refs; `sync_popover` ≤ 100 ms (Klick bis Zeichnen, 1 000 ein-/ausgehende Commits werden gekappt auf 200 mit „+800“); `stats_activity` ≤ 1,5 s bei 100 000 Commits (Hintergrund, Oberfläche bleibt bedienbar); `viz_branch_map` ≤ 200 ms bei 500 Branches.

---

### Folgepunkte nach dem Gate (29.11.2026)

| Punkt | Umsetzung | Status |
| --- | --- | --- |
| Umbenennung zu RepoTailor | `rename-repotailor.py` auf Kern (`37d1c6c`, volles Gate grün), Kit `v0.8.7` (nur Text) und Pro (auf Kern-Welle 8 angehoben, Pro-Gate grün); GitHub-Repos noch unter den alten Namen | ◐ offen: Umbenennen der GitHub-Repos (Freigabe des Projektverantwortlichen) |
| Auswahl im Graphen | Kit `v0.8.8` `GitHost.selected`; `shell/graph-selection.ts` macht das gewählte Commit zur Auswahl (ohne den Inspektor zu öffnen, `select(…, { reveal: false })`); ⌘⇧E und das ✨ der Kontextleiste erklären es (`w8-ai.spec.ts`) | ☑ |
| Blame doppelt in den Commit-Details | Kit `v0.8.8`: der eigene Knopf des Kits weicht einer Inline-Aktion gleicher Id (`w8-graph.spec.ts`) | ☑ |
| Editor-Wahl in der Änderungsansicht | `InlineDiff` zeigt `FileEditorSwitch` des Kits („Structure“, `fileEditors` der Zusätze; `structure.spec.ts`) | ☑ |
| Startpunkt im Branch-Schnellwechsel | die Spitze des aktuellen Branches ist kein zweiter Startpunkt (Folge der Graph-Auswahl) | ☑ |
| Reflog-Eintrag beim Wechsel im Kit | bleibt als Naht in `back.rs` (erkennt selbst, wenn das Kit einmal loggt); eine Kit-Änderung änderte auch das Reflog von RequestTailor | bewusst gelassen |
| Konflikt-Hinweise im Zeilen-Editor | Kit-Hinweise sind synchron und wegklickbar, `conflictBanners` asynchron; eine Brücke bräuchte eigenen Zwischenspeicher. Einziger Nutzer wäre ein Zusatz | offen, bis ein Zusatz es braucht |

## 15. Bewusst ausgelassen

- **Kein Web-Client, kein Mobil, keine Teamfunktion**; keine Änderungen am Git-Kern außer lesenden Übersichten (`branches_list`, `sync_overview`, `stats_*`).
- **Kein Chatfenster als Hauptweg** (Konzept, Leitsatz 6); das Panel ist für Fragen ohne Ort, und nur, wenn ein Zusatz es bringt.
- **Keine Pro-Platzhalter**, keine „Upgrade“-Hinweise, keine Insights-Auswertung in Free (Review-Laufzeiten, Wissensinseln, Hotspot-Bewertung).
- **Kein eigener Tab-Fenster-Manager** (mehrere Fenster, Abreißen von Tabs), kein Layout-Editor (Zonen nicht frei verschiebbar, nur ein-/ausblenden und Breite ziehen).
- **Kein Theme-Editor**; nur Hell, Dunkel, System und Dichte.
- **Kein Vim-Modus im Textfeld**, keine neue Tastenbelegung durch den Nutzer in dieser Welle (Kürzel-Editor später; die Tabelle liegt aber als Daten vor).
- **Keine 3D-/animierten Grafiken**, keine Grafik, die mehr als lokale Daten braucht; keine Telemetrie über die Nutzung der Oberfläche (die Klickzahlen entstehen nur im Test).
- **KI-Antworten in Folgefragen** (Chat) und **Vorschläge zur Konfliktlösung** sind Pro; Free erklärt nur.
- **Windows-Feinheiten** der neuen Kürzel (AltGr-Belegungen) werden in der Abnahme von Hand geprüft, nicht automatisch.

---

## 16. Offene Entscheidungen für den Projektverantwortlichen

Die Entscheidungen 1 bis 9 der ersten Fassung sind getroffen (Abschnitt 2.1). Offen bleibt nur, was aus dem Bau entsteht; ein Strang trägt hier ein, was er nicht selbst entscheiden darf.

---

## Anhang `docs/wellen/welle-8/`

Bildschirmfotos der heutigen Oberfläche (Mock-Harness, 1600×1000): `01-home-{light,dark}.png` Start mit zwei Tabs, `02-graph-{light,dark}.png` Verlauf, `03-allchanges.png` Änderungsansicht, `04-branch-menu.png`, `05-sync-menu.png`, `06-repo-menu.png` (23 Einträge), `07-commitrow-menu.png`, `08-switcher-dark.png` (⌘P), `09-ai-suggest.png` (Zustimmungsdialog), `10-firstrun-{light,dark}.png`, `11-timemachine.png`, `12-rebase.png`, `13-radar.png`, `14-settings.png`, `18-pro-repomenu.png` (Pro-Harness: 42 Einträge), `22-row-context.png`, `23-file-diff.png` (Modal), `25-sidebar-bottom.png` (Referenzen unter dem Falz). Beschriftete Fassungen: `annotated-home.svg`, `annotated-graph.svg`, `annotated-repo-menu.svg`. Entwürfe: `wireframe-layout.svg`, `wireframe-branch-switcher.svg`, `wireframe-sync-diagram.svg`, `wireframe-ai-inline.svg`.

**Nachher** (`welle-8/nachher/`, je `-light.png` und `-dark.png`, 1600×1000, Mock-Harness; neu erzeugen mit `RPT_SHOTS_DIR=$PWD/docs/wellen/welle-8/nachher npm run e2e -w apps/dev -- w8-shots.spec.ts`): `01-first-start` erster Start, `02-changes` Änderungen mit Commit-Box und Inline-Diff, `03-history` Verlauf mit Inspektor, `04-branch-switcher` ⌘B, `05-palette` ⌘K, `06-sync-diverged` Abgleich mit Bild und Optionen, `07-compare` Vergleich, `08-conflict` Konfliktansicht nach der Pull-Taste, `09-statistics` Statistik, `10-branch-map` Branch-Karte, `11-repository-actions` Repository-Aktionen in der Kontextleiste.

![Änderungen (nachher)](welle-8/nachher/02-changes-light.png)
![Abgleich bei Divergenz (nachher, dunkel)](welle-8/nachher/06-sync-diverged-dark.png)

![Beschriftete Startansicht](welle-8/annotated-home.svg)
![KI am Ort](welle-8/wireframe-ai-inline.svg)

---

## Anhang: Strang „back“ (Zurück zum vorherigen Branch)

Dieser Abschnitt gehört zu Welle 8 (Bedienung). Die Wellen-Leitung ergänzt Ziel, Entscheidungen und die übrigen Stränge; hier steht nur, was „Zurück“ zusagt. Status: ☐ offen · ◐ teilweise · ☑ grün.

**Auftrag (Projektverantwortlicher):** „Back-Buttons: wenn man z. B. in einen Branch gewechselt hat, dass man direkt zurückkommt.“

### Entscheidungen

1. **Vorheriger Branch = `@{-1}` von Git.** Das „von“ des neuesten `checkout: moving from X to Y` im HEAD-Reflog. Der Kit schreibt für einen Wechsel keinen Reflog-Eintrag; `Writer::apply_unhooked` hängt deshalb nach jedem Wechsel (`switch`, `create-branch` mit Wechsel) die Zeile an, die Git schreiben würde (`rpt_app::back::after_switch`). Danach folgt auch `git checkout -` auf der Kommandozeile den Wechseln der App (Prinzip 1).
2. **Losgelöster HEAD wie bei `git checkout -`:** der Rückweg zu einem Commit ist erlaubt und löst `HEAD` wieder; `git switch -` lehnt das ab. Ein gelöschter vorheriger Branch ist eine klare Ablehnung mit dem Namen, ohne Änderung.
3. **Zurück ist ein gewöhnlicher Wechsel** über den `Writer` (Parken der Änderungen, Hooks, geschützte Branches, Undo wie bei `git_checkout`). Das Zurück vom Zurück führt wieder dorthin, wo man war.
4. **Verlauf der Ansichten** (Zurück/Vor): `AppState.nav` des Schnittstellen-Commits, ein Verlauf je Fenster (Einträge tragen den Tab), im Speicher, nie auf der Platte; das Schließen einer Ansicht ist ein Eintrag.

### Abnahmepunkte

| Punkt | Test | Status |
| --- | --- | --- |
| B-1 Der vorherige Branch ist der von `git checkout -`, auch nach Wechseln der App | `cargo test -p rpt-app --test back` (`b1_*`) | ☑ |
| B-2 Losgelöster HEAD wie bei Git | `back` `b2_*` | ☑ |
| B-3 Gelöschter vorheriger Branch und frisches Repository: klare Ablehnung, nichts ändert sich | `back` `b3_*` | ☑ |
| B-4 Zurück ist eine Operation mit Undo, parkt Änderungen wie jeder Wechsel | `back` `b4_*`, `undo_all` (`git_switch_back` in `ELSEWHERE`) | ☑ |
| B-5 Ein Klick zurück: Statuszeile, Aktion am Repository, ⌘/Strg+Shift+B, Schnellwechsel | `apps/dev/e2e/back.spec.ts`, `commands/mock/back.test.ts` | ☑ |
| B-6 Verlauf der Ansichten: Knöpfe, ⌘[ / ⌘] (macOS), Alt+←/→ (sonst), Maustasten 4/5 | `back.spec.ts` und `w8-shell.spec.ts` (W8-5); der Verlauf gehört der Hülle (Strang A) |

Nicht gebaut: das im Graphen gewählte Commit gehört dem Kit und ist von außen nicht zu beobachten, der Graph ist daher ein Eintrag im Verlauf; ein CLI-Unterbefehl `switch` (die CLI führt `repotailor run "git switch -"` über den Befehls-Parser aus).
