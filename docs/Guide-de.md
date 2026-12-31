# Glance 0.3.2

[简体中文](使用说明.md) · [English](Guide-en.md) · [日本語](Guide-ja.md) · [Deutsch](Guide-de.md)

Öffne Glance und arbeite wie gewohnt mit Codex. Die Anzeige erkennt auch Aufgaben, die bereits laufen. Sie liest lokale Einträge, sendet keine Chatnachrichten und ruft für die Aktualisierung kein KI-Modell auf. MCP ist optional.

## Neues Symbol und Aktualisierung

Das Pixelkätzchen mit dem Stern befindet sich in der Menüleiste oder im Infobereich. Ein eigenes Profilbild bleibt im schwebenden Fenster sichtbar.

Für ein Update von 0.3.1 beenden Sie Glance, ersetzen die App am selben Ort und starten sie erneut. Ihre Einstellungen und Ihr Bild bleiben erhalten. Codex kann weiterlaufen. Die Hinweise zu Codex Island weiter unten gelten für ältere Versionen.

## Auf Deutsch umstellen

**Rechtsklick auf das Fenster → Sprache → Deutsch**. Die vorletzte Zeile zeigt die Sprachen immer in derselben Reihenfolge an — **简体中文 · English · 日本語 · Deutsch**. Fenster und Menüs wechseln sofort zur gewählten Sprache. Die App merkt sich deine Auswahl auch nach einem Neustart. Die Taste **Standardoptik** behält die Sprache bei.

Die Voreinstellung **System** verwendet die erste unterstützte Sprache aus deinen Systemeinstellungen. Chinesisch erscheint in vereinfachter Schrift. Gibt es keine passende Sprache, erscheint die Oberfläche auf Englisch. Die Standardtasten der Dateiauswahl können der Systemsprache folgen. Projektnamen und Chattitel bleiben im Original. Alle Übersetzungen sind in der App enthalten.

## Installation und Update

- **Mac** — Verschiebe `Glance.app` an einen festen Ort, etwa in den Ordner „Programme“, und öffne die App mit einem Doppelklick. Die Universalversion ist für macOS 12 oder neuer auf Macs mit Apple Chip oder Intel-Prozessor ausgelegt.
- **Windows** — Entpacke die gesamte ZIP-Datei in einen festen Ordner und öffne `Glance.exe`. Die x64-Version ist für Windows 10 oder neuer ausgelegt.
- **Update** — Beende nur die alte App. Codex kann weiterlaufen. Lege auf dem Mac `Glance.app` neben die alte App. Lege unter Windows `Glance.exe` in den bisherigen Ordner oder den entpackten Ordner `Glance` neben den Ordner `Codex Island`. Öffne Glance einmal. Deine Einstellungen und dein Profilbild bleiben erhalten. Ein passender Autostarteintrag wird aktualisiert.
- Wenn du die App an einen anderen Ort verschoben hast, wähle die Startoption erneut. Bei einer vorhandenen MCP-Konfiguration genügt es, den Pfad unter `command` zu ändern. Behalte den Servernamen bei, damit der Dienst nur einmal registriert ist.
- Dies sind Vorabversionen. Die Mac-App hat eine Ad-hoc-Signatur und wurde von Apple noch nicht notarisiert. Die Windows-App hat keine Herausgebersignatur.

## Fortschritt verstehen

Bewege den Mauszeiger über das Fenster oder klicke auf den Pfeil, um die Liste zu öffnen. Klicke auf den Namen, den Balken oder die Prozentzahl einer Aufgabe, um zum zugehörigen Chat zu wechseln. Die App übergibt dafür nur eine geprüfte Chat-ID. Falls sich der Chat nicht öffnen lässt, wähle **Link kopieren**. Mit Esc oder einem Klick außerhalb der Liste klappst du sie wieder ein.

| Anzeige | Bedeutung |
| --- | --- |
| Kleine Kapsel | Bereit. Das Fenster vergrößert sich, wenn du den Mauszeiger darüber bewegst. |
| Türkiser Balken | Die Aufgabe läuft. Sie beginnt bei 1%. |
| 50% und „2/4 Schritte fertig“ | Zwei von vier geplanten Schritten sind erledigt. |
| „6 Aktionen ausgeführt“ | Die App schätzt den Fortschritt anhand der erfassten Aktionen und bisheriger Laufzeiten. |
| 99% und „Warte auf Abschluss“ | Alle Schritte sind erledigt. Der Abschluss der Hauptaufgabe steht noch aus. |
| Rotes Ausrufezeichen | Die Aufgabe läuft langsam, macht keinen Fortschritt oder ist fehlgeschlagen. Die Liste zeigt den Grund. |
| Gelbes Pausensymbol | Eine Freigabe oder Eingabe ist nötig. |
| Grau | Die App wartet auf Daten oder die Aufgabe wurde gestoppt. Der letzte Wert bleibt erhalten. |
| Grüner Haken und 100% | Die Hauptaufgabe wurde erfolgreich abgeschlossen. Die Meldung verschwindet nach rund drei Sekunden. |

Jede Aufgabe hat ihren eigenen Balken. **+N** öffnet die übrigen Aufgaben. Rote und gelbe Zahlen zeigen ausgeblendete Warnungen und ausstehende Eingaben an. Weitere Einträge erreichst du durch Scrollen. Abgeschlossene Aufgaben erscheinen kurz ganz oben, während die übrigen weiterlaufen.

Wenn neue Schritte hinzukommen, verteilt die App die verbleibenden Prozentpunkte auf die offenen Schritte. Ohne Plan fasst sie schnell aufeinanderfolgende Aktionen zusammen. Der Zeitablauf allein erhöht die Anzeige nicht. Kurze Aufgaben können direkt zur Abschlussanimation wechseln. 100% erscheint erst, wenn die gesamte Hauptaufgabe erfolgreich beendet wurde. Aus dem Wert lässt sich keine verlässliche Restzeit ableiten.

Eine normale Aufgabe wird nach drei Minuten ohne Fortschritt rot. Liegen mindestens fünf Zeitmessungen vor, kann eine Warnung nach mindestens 90 Sekunden erscheinen, wenn die Pause mehr als doppelt so lang wie üblich ist. Bei einem laufenden Werkzeug wartet die App mindestens fünf Minuten. Die Warnung unterbricht die Aufgabe nicht.

## Position und Aussehen

Ziehe das Fenster an die gewünschte Stelle. Oben und unten ordnet es die Balken waagerecht an, links und rechts senkrecht. In der Mitte richtet es sich nach dem Bildschirmformat. Per Rechtsklick findest du **Immer im Vordergrund**, **Position sperren**, **Bewegung reduzieren** und **Nach oben**. Die Einstellungen erreichst du auch über die Menüleiste oder den Infobereich.

- Die Größe lässt sich von 60% bis 200% ändern. Du kannst auch über dem Fenster scrollen und dabei am Mac die Wahltaste oder unter Windows die Alt-Taste gedrückt halten.
- **Glastransparenz** verändert nur den Hintergrund. Bei 0% ist er undurchsichtig. Hell und Dunkel folgen dem System. Die Hintergrundunschärfe hängt vom System und den Einstellungen zur Barrierefreiheit ab.
- Klicke auf das Profilbild und wähle eine JPG-, PNG- oder WebP-Datei. Du kannst sie auch einfügen oder auf das Fenster ziehen. Mit **Übernehmen** speicherst du lokal einen mittigen Ausschnitt mit 256 × 256 Pixeln. Die Obergrenzen sind 16 MB, 32 Megapixel und 10.000 Pixel pro Seite.

## Startverhalten

**Manuell** entfernt den Autostarteintrag. **Bei Anmeldung** öffnet die App ab der nächsten Anmeldung automatisch. **Mit Codex** startet bei der Anmeldung einen Hintergrundprozess. Das Fenster erscheint, sobald die unterstützte Desktop-App von Codex oder ChatGPT läuft. Wenn du Glance beendest, öffne die App erneut, um die Erkennung fortzusetzen. Im reinen Terminalbetrieb eignen sich **Manuell** und **Bei Anmeldung**. Wähle die Startoption nach einem Umzug der App erneut. Vor dem Löschen wählst du **Manuell** und beendest die App.

## Optionaler Zugriff über MCP

Wähle in der Mac-Menüleiste oder im Windows-Infobereich **MCP-Konfiguration kopieren**. Alternativ kannst du die ausführbare Datei mit `--mcp-config` starten. Füge den Abschnitt für einen lokalen stdio-Client in `~/.codex/config.toml` oder `%USERPROFILE%\.codex\config.toml` ein. Ersetze einen vorhandenen gleichnamigen Abschnitt. Wenn du `CODEX_HOME` gesetzt hast, nutze diesen Ordner. Falls dein Client die Konfiguration neu laden muss, warte das Ende der aktuellen Aufgabe ab.

Das einzige Werkzeug `progress` gibt mit `{}` alle Aufgaben und mit `{"id":"B"}` nur B zurück. Eine typische Antwort ist `[["A",76,"run"],["B",42,"stuck"]]`. Sie enthält nur vorläufige Kennungen, Prozentwerte und sprachunabhängige Statuscodes. Titel, Pfade, Chat-IDs und Nachrichten werden nicht übertragen. Das Einbinden und gezielte Aufrufen des Werkzeugs kann Tokens kosten. Die laufende Anzeige benötigt keine Aufrufe. Die App öffnet keinen Netzwerkport.

## Fehlende Aufgaben und lokale Daten

Prüfe, ob Glance und Codex dasselbe Benutzerkonto und Datenverzeichnis nutzen. Reine Cloud-Aufgaben und unbekannte lokale Formate können fehlen. Ein langer Build ohne neue Einträge kann eine Warnung auslösen.

Einstellungen und Profilbild liegen auf dem Mac unter `~/Library/Application Support/CodexIsland` und unter Windows in `%LOCALAPPDATA%\CodexIsland`. Beim normalen Beenden löscht die App die temporäre Fortschrittsdatei. Codex läuft weiter.

## Sechs Beispielaufgaben ausprobieren

Die folgenden Befehle öffnen ein separates Demofenster. Klicken Sie auf **+N**, scrollen Sie durch die Liste und drücken Sie Esc. Ziehen Sie das Fenster an den seitlichen Bildschirmrand. Die Demo öffnet keine echten Chats und ändert keine Anmeldeobjekte. Zum Beenden klicken Sie mit der rechten Maustaste auf das Fenster.

**macOS · Terminal**

```sh
/Applications/Glance.app/Contents/MacOS/Glance --demo 6 --lang de
```

**Windows · PowerShell** (Glance.exe)

```powershell
.\Glance.exe --demo 6 --lang de
```
