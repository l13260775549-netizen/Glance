# Glance 0.4.3

[简体中文](使用说明.md) · [English](Guide-en.md) · [日本語](Guide-ja.md) · [Deutsch](Guide-de.md)

Öffne Glance und arbeite wie gewohnt mit Codex. Glance hat nur Lesezugriff auf die lokalen Codex-Daten. Die Anzeige und die Hooks benötigen keinen API-Schlüssel und führen keine zusätzlichen KI-Aufrufe aus. Es gelten weiterhin die normalen Preise und Nutzungslimits deines Clients. Verbindungen von Claude Code werden abgelehnt.

## Antigravity, Grok Build oder Qwen Code für ein Projekt einrichten

Wähle deinen Client aus der Tabelle. Passe im Beispiel für dein System den Wert von `client` und den Pfad zum Projektordner an. Mit `--hooks-config` siehst du die vorgeschlagene Konfiguration. Mit `--install-hooks` fügst du die Hooks nur in diesem Projekt hinzu. Lass Glance laufen, öffne das Projekt erneut und starte eine neue Aufgabe.

| Client | Wert | Datei im Projekt |
| --- | --- | --- |
| Antigravity App, IDE oder CLI | `antigravity` | `.agents/hooks.json` |
| Grok Build Terminal UI | `grok` | `.grok/hooks/glance.json` |
| Grok Build Agents Window | `grok-desktop` | `.cursor/hooks.json` |
| Qwen Code | `qwen` | `.qwen/settings.json` |

**Windows · PowerShell** — Führe die Befehle im Ordner mit `Glance.exe` aus.

```powershell
$client = 'antigravity'
$project = 'C:\Work\My Project'
.\Glance.exe --hooks-config $client | Out-String
.\Glance.exe --install-hooks $client $project | Out-String
```

Um die Verbindung später zu entfernen, führe `.\Glance.exe --remove-hooks $client $project | Out-String` mit denselben Werten aus.

**macOS · Terminal**

```sh
glance=/Applications/Glance.app/Contents/MacOS/Glance
client=antigravity
project="$HOME/Work/My Project"
"$glance" --hooks-config "$client"
"$glance" --install-hooks "$client" "$project"
```

Zum Entfernen verwende `"$glance" --remove-hooks "$client" "$project"` mit denselben Werten.

**Grok-Hooks unter Windows aktualisieren** — Liegt Glance noch am selben Ort, führe `--install-hooks` für jedes aktivierte Projekt erneut mit der bisherigen Kennung `grok` oder `grok-desktop` aus. Prüfe die Befehle und lade die Hooks neu. Ab v0.4.3 wartet PowerShell auf das Ende des Hooks, damit Glance den übergeordneten Prozess auch bei langsamem Start prüfen kann.

- Aktiviere Hooks nur in vertrauenswürdigen Projekten und prüfe zuerst die bereits eingetragenen Befehle. Antigravity kann eine Bestätigung für den Arbeitsbereich verlangen. In Grok Terminal UI musst du das Projekt über `/hooks-trust` freigeben. Die Grok-Befehle setzen unter Windows die standardmäßige PowerShell und unter macOS `sh` voraus. Bei einer anderen `GROK_SHELL` musst du eventuell die Anführungszeichen anpassen.
- Die Einträge enthalten den absoluten Pfad zu Glance. Übernimm sie nicht ins Repository, da die Befehle sonst auch auf anderen Rechnern laufen könnten. Entferne die Hooks vor dem Verschieben von Glance und richte sie am neuen Ort erneut ein.
- Die Hooks sind experimentell. Die Anzeige hängt von den Ereignissen des jeweiligen Clients ab. Glance wertet nur deren Metadaten aus und speichert weder Eingabetexte noch Werkzeugausgaben. Es genehmigt keine Werkzeugaufrufe und sendet keine Nachrichten.

Prüfe die Projekthooks von Qwen Code vor der Freigabe. Ein Stop kann weitere Arbeit nach sich ziehen und gilt deshalb nicht als Erfolg. Starte Grok Build im Terminal mit `grok`.

### Kimi Code CLI

Führe unter Windows `.\Glance.exe --hooks-config kimi | Out-Host` aus. Starte auf dem Mac Glance mit `--hooks-config kimi`. Prüfe die Pfade, füge die ausgegebenen `[[hooks]]` einmal in `~/.kimi-code/config.toml` ein und starte Kimi Code CLI neu. Unter Windows ist Git Bash erforderlich. Die Regeln gelten für alle Projekte. Glance ändert die Datei nie selbst. Entferne zum Trennen nur die Regeln mit `--hook kimi`. Die Tests verwenden simulierte Clients.

## Auf Deutsch umstellen

**Rechtsklick auf das Fenster → Sprache → Deutsch**. Die vorletzte Zeile zeigt die Sprachen immer in derselben Reihenfolge an — **简体中文 · English · 日本語 · Deutsch**. Fenster und Menüs wechseln sofort zur gewählten Sprache. Die App merkt sich deine Auswahl auch nach einem Neustart. Die Taste **Standardoptik** behält die Sprache bei.

Die Voreinstellung **System** verwendet die erste unterstützte Sprache aus deinen Systemeinstellungen. Chinesisch erscheint in vereinfachter Schrift. Gibt es keine passende Sprache, erscheint die Oberfläche auf Englisch. Die Standardtasten der Dateiauswahl können der Systemsprache folgen. Projektnamen und Chattitel bleiben im Original. Alle Übersetzungen sind in der App enthalten.

## Installation und Update

- **macOS 12+ · Apple silicon / Intel**　Öffne das DMG und ziehe **Glance.app** nach „Programme“. Wirf das Image aus und starte Glance in „Programme“. Entpacke die ZIP-Version zuerst.
- **Windows** — Entpacke die gesamte ZIP-Datei in einen festen Ordner und öffne `Glance.exe`. Die x64-Version ist für Windows 10 oder neuer ausgelegt.
- **Update** — Beende Glance, ersetze die App am bisherigen Ort und öffne sie erneut. Codex kann weiterlaufen. Wenn du von Codex Island umsteigst, lege auf dem Mac `Glance.app` neben die alte App oder unter Windows den entpackten Ordner `Glance` neben den Ordner `Codex Island`. Öffne Glance einmal. Deine Einstellungen und dein Profilbild bleiben erhalten. Ein passender Autostarteintrag wird aktualisiert.
- Entferne vor einem Umzug die Hooks in jedem verbundenen Projekt mit `--remove-hooks`. Installiere sie am neuen Ort mit `--install-hooks` erneut. Für Kimi führe `--hooks-config kimi` erneut aus und ersetze in deiner persönlichen Konfiguration nur die bisherigen Glance-Regeln.
- Wenn du die App an einen anderen Ort verschoben hast, wähle die Startoption erneut. Bei einer vorhandenen MCP-Konfiguration genügt es, den Pfad unter `command` zu ändern. Behalte den Servernamen bei, damit der Dienst nur einmal registriert ist.

### Vor dem Öffnen prüfen

[SHA256SUMS.txt](https://github.com/l13260775549-netizen/Glance/releases/download/v0.4.3/SHA256SUMS.txt) · [GitHub Attestations](https://github.com/l13260775549-netizen/Glance/blob/v0.4.3/CODE_SIGNING.md) · [Apple](https://support.apple.com/de-de/102445)

Vergleiche den vollständigen Hash mit dem Eintrag für denselben Dateinamen und dieselbe Version. Führe den passenden Befehl im Downloadordner aus. Für die Mac-ZIP-Datei ersetze .dmg durch .zip.

**Windows · PowerShell**

```powershell
Get-FileHash .\Glance-Windows-x64.zip -Algorithm SHA256
```

**macOS · Terminal**

```sh
shasum -a 256 Glance-macOS-Universal.dmg
```

- Die Windows-Version hat keine Herausgebersignatur. Prüfe Quelle und Herkunftsnachweis, falls SmartScreen warnt. Wenn eine Richtlinie oder das System die Ausführung sperrt, lass den Schutz aktiviert und frage die Systemverwaltung.
- Die Mac-App ist ad hoc signiert und nicht von Apple notarisiert. Nur wenn die Warnung ausschließlich den unbekannten Entwickler betrifft und du der geprüften Datei vertraust, versuche zuerst, Glance zu öffnen. Wähle dann unter „Systemeinstellungen → Datenschutz & Sicherheit“ für Glance „Dennoch öffnen“.

**Brich bei abweichender Prüfsumme, beschädigten Dateien oder einem Malwarefund ab.**

## Fortschritt verstehen

Bewege den Mauszeiger über das Fenster oder klicke auf den Pfeil, um die Liste zu öffnen. Klicke auf den Namen, den Balken oder die Prozentzahl einer Codex-Aufgabe, um zum zugehörigen Chat zu wechseln. Die App übergibt dafür nur eine geprüfte Chat-ID. Falls sich der Chat nicht öffnen lässt, wähle **Link kopieren**. Öffne Aufgaben von Antigravity und Grok im jeweiligen Client. Mit Esc oder einem Klick außerhalb der Liste klappst du sie wieder ein.

| Anzeige | Bedeutung |
| --- | --- |
| Kleine Kapsel | Bereit. Das Fenster vergrößert sich, wenn du den Mauszeiger darüber bewegst. |
| Türkiser Balken | Eine Codex-Aufgabe läuft. Sie beginnt bei 1 %. |
| 50% und „2/4 Schritte fertig“ | Zwei von vier geplanten Schritten sind erledigt. |
| „6 Aktionen ausgeführt“ | Die App schätzt den Fortschritt anhand der erfassten Aktionen und bisheriger Laufzeiten. |
| 99% und „Warte auf Abschluss“ | Alle Schritte sind erledigt. Der Abschluss der Hauptaufgabe steht noch aus. |
| Rotes Ausrufezeichen | Die Aufgabe läuft langsam, macht keinen Fortschritt oder ist fehlgeschlagen. Die Liste zeigt den Grund. |
| Gelbes Pausensymbol | Eine Freigabe oder Eingabe ist nötig. |
| Grau | Die App wartet auf Daten oder die Aufgabe wurde gestoppt. Der letzte Wert bleibt erhalten. |
| Grüner Haken und 100% | Die Hauptaufgabe wurde erfolgreich abgeschlossen. Die Meldung verschwindet nach rund drei Sekunden. |

Für Antigravity und Grok siehst du den Status und die Zahl der erfassten Aktionen. Erst bei bestätigtem Erfolg erscheint 100 %. Klicke in der kompakten Ansicht auf eine solche Aufgabe, um die Details in Glance zu sehen. **+N** öffnet die übrigen Aufgaben. Rote und gelbe Zahlen zeigen ausgeblendete Warnungen und ausstehende Eingaben an. Weitere Einträge erreichst du durch Scrollen. Abgeschlossene Aufgaben erscheinen kurz ganz oben, während die übrigen weiterlaufen.

Wenn neue Schritte hinzukommen, verteilt die App die verbleibenden Prozentpunkte auf die offenen Schritte. Ohne Plan fasst sie schnell aufeinanderfolgende Aktionen zusammen. Der Zeitablauf allein erhöht die Anzeige nicht. Kurze Aufgaben können direkt zur Abschlussanimation wechseln. 100% erscheint erst, wenn die gesamte Hauptaufgabe erfolgreich beendet wurde. Aus dem Wert lässt sich keine verlässliche Restzeit ableiten.

Eine normale Aufgabe wird nach drei Minuten ohne Fortschritt rot. Liegen mindestens fünf Zeitmessungen vor, kann eine Warnung nach mindestens 90 Sekunden erscheinen, wenn die Pause mehr als doppelt so lang wie üblich ist. Bei einem laufenden Werkzeug wartet die App mindestens fünf Minuten. Die Warnung unterbricht die Aufgabe nicht.

## Spielmodus

Der Spielmodus ist standardmäßig aktiv. Sobald die App im Vordergrund einen Bildschirm ausfüllt, blendet Glance sein Fenster aus und verfolgt die Aufgaben im Hintergrund weiter. Fortschritte, Eingabeaufforderungen und stockende Aufgaben bleiben stumm. Nach dem Vollbild kehrt die Anzeige zurück.

Wenn eine laufende Aufgabe abgeschlossen wird, fehlschlägt oder gestoppt wird, erscheint für etwa 2,4 Sekunden ein lautloser Hinweis mit Status und Anzahl. Titel, Projektnamen und Profilbilder bleiben verborgen. Klicks gelangen zur App darunter, der Tastaturfokus bleibt erhalten. Mehrere Ergebnisse in kurzer Folge erscheinen gemeinsam. Ältere Meldungen werden nicht wiederholt.

Über **Spielmodus · Im Vollbild ausblenden** im Infobereich, in der Mac-Menüleiste oder im Kontextmenü lässt sich die Funktion umschalten. Bei normal maximierten Fenstern bleibt Glance meist sichtbar. Exklusiver Vollbildmodus oder geschützte Videos können den Hinweis verdecken. Die Ergebnisse sind nach dem Vollbild wieder sichtbar.

## Position und Aussehen

Ziehe das Fenster an die gewünschte Stelle. Oben und unten ordnet es die Balken waagerecht an, links und rechts senkrecht. In der Mitte richtet es sich nach dem Bildschirmformat. Per Rechtsklick findest du **Immer im Vordergrund**, **Position sperren**, **Bewegung reduzieren** und **Nach oben**. Die Einstellungen erreichst du auch über die Menüleiste oder den Infobereich.

- Die Größe lässt sich von 60% bis 200% ändern. Du kannst auch über dem Fenster scrollen und dabei am Mac die Wahltaste oder unter Windows die Alt-Taste gedrückt halten.
- **Glastransparenz** verändert nur den Hintergrund. Bei 0% ist er undurchsichtig. Hell und Dunkel folgen dem System. Die Hintergrundunschärfe hängt vom System und den Einstellungen zur Barrierefreiheit ab.
- Klicke auf das Profilbild und wähle eine JPG-, PNG- oder WebP-Datei. Du kannst sie auch einfügen oder auf das Fenster ziehen. Mit **Übernehmen** speicherst du lokal einen mittigen Ausschnitt mit 256 × 256 Pixeln. Die Obergrenzen sind 16 MB, 32 Megapixel und 10.000 Pixel pro Seite.

## Startverhalten

**Manuell** entfernt den Autostarteintrag. **Bei Anmeldung** öffnet die App ab der nächsten Anmeldung automatisch. **Mit Codex** startet bei der Anmeldung einen Hintergrundprozess. Das Fenster erscheint, wenn die unterstützte Desktop-App von Codex oder ChatGPT läuft oder eine über Hooks erfasste Aufgabe vorliegt. Wenn du Glance beendest, öffne die App erneut, um die Erkennung fortzusetzen. Im reinen Terminalbetrieb eignen sich **Manuell** und **Bei Anmeldung**. Wähle die Startoption nach einem Umzug der App erneut. Entferne vor der Deinstallation die Hooks in deinen Projekten, wähle **Manuell** und beende die App.

## Optionaler Zugriff über MCP

MCP ist optional und nur für Codex verfügbar. Starte Glance mit `--mcp-config`, um die Konfiguration auszugeben. In 0.4.1 entfällt der Kopierbefehl in der Menüleiste und im Infobereich. Füge den Abschnitt in `~/.codex/config.toml` oder `%USERPROFILE%\.codex\config.toml` ein. Ersetze einen vorhandenen gleichnamigen Abschnitt. Wenn du `CODEX_HOME` gesetzt hast, nutze diesen Ordner. Der Zugriff über `--mcp` funktioniert nur, wenn Codex Glance direkt startet. Ergebnisse über MCP enthalten keine Aufgaben aus Antigravity oder Grok.

Das einzige Werkzeug `progress` gibt mit `{}` alle Codex-Aufgaben und mit `{"id":"B"}` nur B zurück. Eine typische Antwort ist `[["A",76,"run"],["B",42,"stuck"]]`. Sie enthält nur vorläufige Kennungen, Prozentwerte und sprachunabhängige Statuscodes. Titel, Pfade, Chat-IDs und Nachrichten werden nicht übertragen. Das Einbinden und gezielte Aufrufen des Werkzeugs kann Tokens kosten. Die laufende Anzeige benötigt keine Aufrufe. Die App öffnet keinen Netzwerkport.

## Fehlende Aufgaben und lokale Daten

Prüfe, ob Glance und Codex dasselbe Benutzerkonto und Datenverzeichnis nutzen. Reine Cloud-Aufgaben und unbekannte lokale Formate können fehlen. Ein langer Build ohne neue Einträge kann eine Warnung auslösen.

Einstellungen und Profilbild liegen auf dem Mac unter `~/Library/Application Support/CodexIsland` und unter Windows in `%LOCALAPPDATA%\CodexIsland`. Beim normalen Beenden löscht die App die temporäre Fortschrittsdatei. Codex läuft weiter.

## Sechs Beispielaufgaben ausprobieren

Die folgenden Befehle öffnen ein separates Demofenster. Klicke auf **+N**, scrolle durch die Liste und drücke Esc. Ziehe das Fenster an den seitlichen Bildschirmrand. Die Demo öffnet keine echten Chats und ändert keine Anmeldeobjekte. Zum Beenden klicke mit der rechten Maustaste auf das Fenster.

**macOS · Terminal**

```sh
/Applications/Glance.app/Contents/MacOS/Glance --demo 6 --lang de
```

**Windows · PowerShell** (Glance.exe)

```powershell
.\Glance.exe --demo 6 --lang de
```
