# Welle 6 – Erweiterungspunkte für Werkzeuge, Akteure und Suche

**Ziel (öffentlicher Teil):** Der Kern bekommt die allgemein formulierten Punkte, über die sich Zusätze für Agenten-Arbeit, schreibende Werkzeuge, Suche nach Bedeutung, Richtlinien und Profildaten einhängen. Ohne Zusatz ändert sich für Free nichts. Was sich einhängt, liegt nicht in diesem Repository.

Dieses Dokument entsteht vor dem Code (Arbeitsregel 3). Status: ☐ offen · ◐ teilweise · ☑ grün.

## Ausgangslage (Stand 28.11.2026, Kit `v0.5.0`, Welle 5 gemergt)

| Vorhanden | Folge |
| --- | --- |
| `repotailor mcp`: lesende Werkzeuge als feste Liste (`rpt_cli::mcp::TOOLS`), `serve(repo, input, output, stderr)` | Neu: weitere Werkzeuge über einen Anbieter, auch schreibende, die über dieselben Operationen laufen. |
| Operationen mit `OperationSource` (`app`, `cli`, `mcp`) | Neu: wer genau eine Operation auslöste (`actor`), damit sich Arbeit verschiedener Akteure im selben Repository auseinanderhalten lässt. |
| Zeitmaschine mit Schnappschüssen, Worktrees, Undo je Operation | Reicht für Sicherungspunkte und parallele Arbeitsbäume; kein neuer Punkt. |
| `tk-ai`: Antworten, Werkzeugaufrufe, keine Vektoren | Neu im Kit: Vektoren (Embeddings) als optionale Fähigkeit eines Anbieters. |
| KI-Richtlinie aus Gerät und `.repotailor.yml` (`AiPolicy`) | Neu: weitere Richtlinienquelle eines Zusatzes, die nur strenger machen kann. |
| Profile (`profiles.json`) | Neu: Zusatzdaten je Profil, die der Kern unverändert erhält. |

## Entscheidungen dieses Schnittstellen-Commits

1. **Werkzeuge für `repotailor mcp`.** `rpt_cli::mcp::ToolProvider` (`tools() -> Vec<ToolSpec>`, `call(name, args, ctx) -> Result<Value, ToolError>`), `ToolSpec { name, description, input_schema, read_only }`; `serve_with(repo, providers, input, output, stderr)`; `serve` ist `serve_with` ohne Anbieter. Namen dürfen die eingebauten nicht verdecken (Fehler beim Start). Jede Ausgabe passiert weiter die Maskierung. Ein Werkzeug mit `read_only: false` bekommt `readOnlyHint: false` und läuft nur über Operationen des Kerns (`ctx` reicht `OperationSource::Mcp` und den `actor` weiter). Free registriert keinen Anbieter.
2. **Akteur einer Operation.** `OperationStart.actor: Option<String>` und `Operation.actor` (serde `default`, leer nicht geschrieben; frei, höchstens 64 Zeichen, etwa `agent:claude-code#3`). `oplog::set_actor` je Prozess wie `set_source`, dazu `undo::record_as(actor, …)`. Die Zeitleiste zeigt den Akteur, wenn es einen gibt.
3. **Vektoren im Kit.** `tk_ai::AiProvider::embed(texts) -> Result<Vec<Vec<f32>>, AiError>` mit Vorgabe `Unsupported`; umgesetzt für OpenAI, OpenAI-kompatibel (auch Ollama), Gemini, Mistral, Azure OpenAI. Maskierung wie bei Antworten (`execute_embed_on`). Kein Anbieter ist vorgewählt; Free nutzt es nicht.
4. **Weitere Richtlinie.** `rpt_app::ai::install_policy_source(Arc<dyn PolicySource>)` (einmal je Prozess); `PolicySource::policy(worktree) -> Option<AiPolicy>` wird mit der Richtlinie von Gerät und Datei zusammengeführt und kann nur verbieten, nie erlauben.
5. **Zusatzdaten je Profil.** `Profile.extensions: BTreeMap<String, serde_json::Value>` (serde `default`, leer nicht geschrieben); der Kern liest, prüft und ändert sie nie, schreibt sie beim Speichern unverändert zurück. Schlüssel `[a-z0-9-]`. Kein Geheimnis darin (Prinzip 4).

## Abnahme

| Punkt | Test | Status |
| --- | --- | --- |
| W6-1 Werkzeuge | `crates/rpt-cli/tests/mcp_tools.rs`: ein Test-Anbieter mit einem lesenden und einem schreibenden Werkzeug erscheint in `tools/list` mit `readOnlyHint`; Aufruf, Maskierung, Namenskonflikt beim Start; ohne Anbieter ist `tools/list` unverändert. | ☑ |
| W6-2 Akteur | `crates/rpt-app/tests/actor.rs`: `actor` landet im Protokoll, Undo und Redo behalten ihn, alte Protokolle ohne Feld lesen sich weiter. | ☑ |
| W6-3 Vektoren | Kit `tk-ai` Tests gegen aufgezeichnete Antworten je Anbieter, Maskierung, `Unsupported` als Vorgabe. | ☑ |
| W6-4 Richtlinie | `crates/rpt-app/tests/ai_policy_source.rs`: eine Quelle kann sperren, nie freigeben; ohne Quelle unverändert. | ☑ |
| W6-5 Profildaten | `crates/rpt-app/tests/profiles.rs` ergänzt: Zusatzdaten überleben Laden, Ändern und Speichern byte-gleich. | ☑ |
| W6-6 Gate | `scripts/check-all.sh` grün; ohne Zusatz keine sichtbare Änderung (`node scripts/release/public-ready.mjs` grün). | ☑ |
| W6-7 Maskierung | `crates/rpt-app/tests/mask_failure.rs`: die Zusammenfassung einer fehlgeschlagenen Operation im Protokoll enthält weder einen Fund des Scanners noch ein gespeichertes Geheimnis (Pfad-Argument mit Geheimnis); Erfolge bleiben unverändert. | ☑ |
| W6-8 Überschreibung je Arbeitsbaum | `crates/rpt-app/tests/ai_followups.rs` `w6_8_*`: `destination_for`/`provider_for` bekommen den Arbeitsbaum des Aufrufs; ein Zusatz nur mit den alten Methoden kompiliert und antwortet für alle. | ☑ |
| W6-9 Vektoren auf dem allgemeinen Weg | `ai_followups.rs` `w6_9_*`: `embed_preview`/`embed_task` mit Richtlinie, Maskierung, `embedding_model`, Bestätigung der Vorschau (Fake-Transport); ohne `embedder_for` bei aktiver Überschreibung abgelehnt. | ☑ |
| W6-10 Kontextgrenze | `ai_followups.rs` `w6_10_*`: `PromptTask.max_context_bytes` und `AiPolicy.max_context_bytes` kürzen an Zeilengrenzen, die kleinere Grenze gewinnt, auch bei den Free-Aufgaben; zusammengeführte Richtlinien nehmen die kleinere. | ☑ |
| W6-11 Statuszeile | `apps/ui/src/addons.test.ts` (Zusatz-Einträge, doppelte Kennung = Fehler) und `apps/dev/e2e/addons.spec.ts` `W6-11` (`?addons=demo`: Eintrag nach den eigenen, ohne Zusatz nichts). | ☑ |
| W6-12 Kit 0.6.1 | Kit `packages/git-ui` `extension-git.test.ts` (`badge` bis in die Menüeinträge) und `review/open-new-pull.test.ts` (Vorbelegung); im Kern `addons.spec.ts` (Badge in der Oberfläche). | ☑ |

## Bewusst ausgelassen

- Agenten-Sitzungen, Freigaberegeln, Audit, Fragen an die Historie, Suche, Assistenten, Team und Auswertungen sind nicht Teil dieses Repositorys.
- Keine neue Oberfläche in Free.
