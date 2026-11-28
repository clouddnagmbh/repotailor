# Welle 8 – Abschnitt „Zurück“

Dieser Abschnitt gehört zu Welle 8 (Bedienung). Die Wellen-Leitung ergänzt Ziel, Entscheidungen und die übrigen Stränge; hier steht nur, was „Zurück“ zusagt. Status: ☐ offen · ◐ teilweise · ☑ grün.

**Auftrag (Projektverantwortlicher):** „Back-Buttons: wenn man z. B. in einen Branch gewechselt hat, dass man direkt zurückkommt.“

## Entscheidungen

1. **Vorheriger Branch = `@{-1}` von Git.** Das „von“ des neuesten `checkout: moving from X to Y` im HEAD-Reflog. Der Kit schreibt für einen Wechsel keinen Reflog-Eintrag; `Writer::apply_unhooked` hängt deshalb nach jedem Wechsel (`switch`, `create-branch` mit Wechsel) die Zeile an, die Git schreiben würde (`gt_app::back::after_switch`). Danach folgt auch `git checkout -` auf der Kommandozeile den Wechseln der App (Prinzip 1).
2. **Losgelöster HEAD wie bei `git checkout -`:** der Rückweg zu einem Commit ist erlaubt und löst `HEAD` wieder; `git switch -` lehnt das ab. Ein gelöschter vorheriger Branch ist eine klare Ablehnung mit dem Namen, ohne Änderung.
3. **Zurück ist ein gewöhnlicher Wechsel** über den `Writer` (Parken der Änderungen, Hooks, geschützte Branches, Undo wie bei `git_checkout`). Das Zurück vom Zurück führt wieder dorthin, wo man war.
4. **Verlauf der Ansichten** (Zurück/Vor) je Tab, im Speicher der Oberfläche, nie auf der Platte. Geschlossene Ansichten sind kein Eintrag.

## Abnahmepunkte

| Punkt | Test | Status |
| --- | --- | --- |
| B-1 Der vorherige Branch ist der von `git checkout -`, auch nach Wechseln der App | `cargo test -p gt-app --test back` (`b1_*`) | ☑ |
| B-2 Losgelöster HEAD wie bei Git | `back` `b2_*` | ☑ |
| B-3 Gelöschter vorheriger Branch und frisches Repository: klare Ablehnung, nichts ändert sich | `back` `b3_*` | ☑ |
| B-4 Zurück ist eine Operation mit Undo, parkt Änderungen wie jeder Wechsel | `back` `b4_*`, `undo_all` (`git_switch_back` in `ELSEWHERE`) | ☑ |
| B-5 Ein Klick zurück: Statuszeile, Aktion am Repository, ⌘/Strg+Shift+B, Schnellwechsel | `apps/dev/e2e/back.spec.ts`, `commands/mock/back.test.ts` | ☑ |
| B-6 Verlauf der Ansichten je Tab: Knöpfe, ⌘[ / ⌘] (macOS), Alt+←/→ (sonst), Maustasten 4/5 | `back.spec.ts`, `navigation/history.test.ts` | ☑ |

Nicht gebaut: das im Graphen gewählte Commit gehört dem Kit und ist von außen nicht zu beobachten, der Graph ist daher ein Eintrag im Verlauf; ein CLI-Unterbefehl `switch` (die CLI führt `gittailor run "git switch -"` über den Befehls-Parser aus).
