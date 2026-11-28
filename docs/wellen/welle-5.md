# Welle 5 – Erweiterungspunkte und Funktionsschalter

**Ziel (öffentlicher Teil):** Der Kern bekommt die allgemein formulierten Erweiterungspunkte, über die sich eine andere Distribution einhängen kann, und die Schnittstelle „Funktion freigeschaltet: ja/nein“, die ohne weiteres Modul immer „nein“ antwortet. Alles Weitere dieser Welle entsteht außerhalb dieses Repositorys; dieses Dokument beschreibt nur, was hier liegt.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Status: ☐ offen · ◐ teilweise · ☑ grün.

## Ausgangslage (Stand 28.11.2026, Kit `v0.4.2`, Welle 4 gemergt)

| Vorhanden | Folge |
| --- | --- |
| `rpt_desktop::builder()` ist die ganze App ohne `run`; `build.rs` exportiert Befehle und Capabilities als `DEP_RPT_DESKTOP_*` | Eine andere Hülle baut auf `builder()` auf und hängt eigene Tauri-Plugins an (`.plugin`, eigene Capability). Kein neuer Rust-Punkt in der Hülle nötig. |
| Kit-Erweiterungspunkte: `gitActions` (auch Ziel `changes`, `conflict`), `commitFormActions`, `rangeActions`, `gitViews`, `gitHints`, `fileEditors` (`diff` und `merge`), `graphDrops` | „Aktionen in der Änderungsansicht“, „Vorschläge im Merge-Editor“ (Merge-Editor über `fileEditors` Art `merge`, der eine Lösung über `resolve(text)` schreibt) und Befunde an der Zeile (Diff-Editor über `fileEditors` Art `diff`) sind schon möglich. Kein Kit-Teil in dieser Welle. |
| Die Erweiterungen und Einstellungsseiten der App sind feste Listen (`createGitHost`, `settingsPages()`); `startApp(target, backend)` | Neu: Zusätze beim Start übergeben. |
| Rebase-Editor (`apps/ui/src/rebase/`) baut sein Todo nur aus `RebaseApi.todo` | Neu: Quelle für Rebase-Pläne. |
| `rpt_app::ai` (Welle 4, E): Prompts, maskierter Kontext, Aufzeichnungen | Andere Aufgaben nutzen dieselben Bausteine; keine Änderung hier. |

## Entscheidungen dieses Schnittstellen-Commits

1. **Funktionsschalter.** `rpt_app::features`: Trait `FeatureGate { fn enabled(&self, feature: &str) -> bool }`, ein Schalter je Prozess (`install_gate`, einmal; danach `enabled(id)`), ohne installierten Schalter antwortet `enabled` immer `false`. Kennungen sind freie Zeichenketten (`[a-z0-9-]`, höchstens 64 Zeichen, sonst `false`); dieses Repo nennt keine. Tauri-Befehl `features_enabled { feature }` (`READ_ONLY`), TypeScript `FeaturesApi.enabled(feature)`, Mock über `MockOptions.features` und `?features=a,b` im Harness. Der Kern fragt den Schalter selbst nirgends; er ist für Zusätze da, die sich einhängen.
2. **Zusätze beim Start.** `startApp(target, backend, addons?)` mit `AppAddons { extensions?(deps): GitExtension[]; settingsPages?: SettingsPage[]; rebasePlanSources?: RebasePlanSource[]; panels?: AssistantPanel[] }`. Die Erweiterungen der Zusätze kommen nach denen der App (gleiche Ids sind ein Fehler beim Start, nicht still überschrieben), die Einstellungsseiten nach den eigenen. Ohne `addons` ist alles wie heute. Exporte aus `@repotailor/ui`: `startApp`, `AppAddons`, `ExtensionDeps`, `SettingsPage`, `RebasePlanSource`, `AssistantPanel`, `AppState`; aus `@repotailor/desktop`: `TauriBackend`, `COMMANDS` (die Hülle der Desktop-App ist so wiederverwendbar).
3. **Quelle für Rebase-Pläne.** `RebasePlanSource { id; title; propose(request: RebaseRequest, todo: RebaseTodo): Promise<RebasePlanProposal> }`, `RebasePlanProposal { todo: RebaseTodo; notes: string[] }`. Der Rebase-Editor zeigt je Quelle eine Schaltfläche („Suggest: <title>“); ein Vorschlag ersetzt nur die Zeilen des Editors (zurück mit „Reset“), nichts läuft ohne „Start“; Vorher-Nachher ist die vorhandene Vorschau (`RebaseApi.preview`). Ein Vorschlag mit unbekannten Commits oder einem Commit doppelt wird abgelehnt und gezeigt, nicht übernommen.
4. **Seitenleiste für Zusätze.** `AssistantPanel { id; title; icon; component: Component<{ app: AppState }> }`. Die Hülle zeigt rechts eine einklappbare Leiste mit einem Reiter je Panel; ohne Panels gibt es weder Leiste noch Schaltfläche (Free sieht keinen Unterschied). Kürzel ⌘/Strg+Shift+A schaltet sie, wenn es Panels gibt.
5. **Keine Pro-Platzhalter.** Weder Kennungen noch Texte noch leere Menüeinträge für fremde Funktionen; Tests prüfen, dass die App ohne Zusätze keinen der neuen Punkte sichtbar macht.
6. **KI-Ziel eines Zusatzes.** `rpt_app::ai::install_provider_override` (einmal je Prozess): ein Zusatz kann die KI-Aufrufe über einen eigenen `tk_ai::AiProvider` leiten (`tk_ai::execute_on`, Kit `v0.5.0`). Die Vorschau nennt das Ziel; Maskierung, Richtlinie und Bestätigung bleiben, ohne Override ändert sich nichts. Dazu `PromptTask`/`run_task` als allgemeiner Weg für KI-Aufgaben.

## Abnahme

| Punkt | Test oder Vorführung | Status |
| --- | --- | --- |
| W5-1 Schalter | `crates/rpt-app/tests/features.rs`: ohne Schalter `false`; mit Schalter seine Antwort; zweites `install_gate` ist ein Fehler; ungültige Kennungen `false`. `apps/desktop/src-tauri/tests/features.rs`: Befehl über IPC. Vertrag und `backend.test.ts` (dreifach registriert, `READ_ONLY`). | ☑ |
| W5-2 Zusätze | `apps/ui/src/addons.test.ts`: Erweiterung, Einstellungsseite, Panel eines Zusatzes erscheinen; doppelte Id scheitert beim Start; ohne Zusätze unverändert. `apps/dev/e2e/addons.spec.ts` (Harness `?addons=demo`, ein Demo-Zusatz nur im Harness): Aktion in den Änderungen, Panel öffnen und schließen mit Kürzel, Seite in den Einstellungen. | ☑ |
| W5-3 Rebase-Quelle | `apps/ui/src/rebase/source.test.ts` (Übernahme, Ablehnung bei fremdem oder doppeltem Commit, Reset), `apps/dev/e2e/rebase.spec.ts` ergänzt (Vorschlag aus der Demo-Quelle, Vorschau, Start, Undo). | ☑ |
| W5-4 Nichts sichtbar ohne Zusatz | `apps/dev/e2e/addons.spec.ts`: ohne `?addons` keine Panel-Schaltfläche, kein „Suggest“, kein Kürzel. `node scripts/release/public-ready.mjs` grün. | ☑ |
| W5-5 Gate | `scripts/check-all.sh` grün; Vorführung von Hand: Desktop-App ohne Zusätze unverändert. | ◐ (check-all grün auf `ca65b89`, 125 Playwright; Vorführung von Hand offen) |
| W5-6 KI-Ziel | `crates/rpt-app/tests/ai_override.rs` (`w5_6_an_addon_can_route_ai_calls_through_its_own_provider`): ohne aktiven Override der eingerichtete Weg; mit Override erreicht der Aufruf den Anbieter des Zusatzes, die Vorschau nennt das Ziel, Geheimnisse sind maskiert, jeder Aufruf braucht seine Vorschau, Richtlinie (Team-Datei, Gerät) sperrt weiter; allgemeiner `run_task` mit Prüfung der Antwort. Kit: `tk-ai` `execute_on` (Maskierung, Abbruch). | ☑ |

## Bewusst ausgelassen

- Kein Kit-Teil: Merge-Vorschläge und Befunde an der Zeile laufen über die vorhandenen `fileEditors`.
- Keine neue Rust-Naht in der Hülle: eigene Befehle kommen als Tauri-Plugin mit eigener Capability.
- Was sich einhängt, ist nicht Teil dieses Repositorys und nicht Teil dieses Gates.
