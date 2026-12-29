# Telefon für Betterbird und Thunderbird

[English](README.en.md)

Telefonieren über die Fritz!Box, direkt aus dem Mailprogramm und mit dessen Adressbuch.

![Kontakte und laufendes Gespräch](docs/gespraech.png)

- **Kontakte** aus allen Adressbüchern von Betterbird oder Thunderbird, auch aus synchronisierten. Name oder Nummer tippen, Eingabetaste, fertig.
- **Eingehende Anrufe** öffnen ein kleines Fenster mit dem Namen aus dem Adressbuch.
- **Telefonnummern anklicken**: im Adressbuch, in E-Mails (markieren, rechte Maustaste) und im Webbrowser.
- **Gespräch**: stummschalten, halten, Mikrofon und Lautsprecher umschalten, Tasten senden, HD-Klang (G.722), Echo- und Rauschunterdrückung.
- **Anrufliste** mit verpassten Anrufen, helles und dunkles Design, auf Deutsch und Englisch.

Das Telefon ist bewusst einfach gehalten: ein Gespräch zur Zeit, kein Weiterverbinden, keine Konferenz, kein Video.

> **Stand:** Früh. Geprüft ist es in Betterbird und Thunderbird 153 gegen eine nachgebaute Fritz!Box, aber noch kaum an echten Geräten. Verlassen Sie sich für Notrufe nicht darauf.

## Einrichten

Voraussetzung: Windows 10 oder 11, Betterbird oder Thunderbird ab Version 140 und eine Fritz!Box im selben Netz.

1. **Herunterladen:** `Telefon-fuer-Thunderbird.zip` aus der [neuesten Fassung](https://github.com/HndrkDrs/thunderbird-telefon/releases/latest) laden und entpacken.
2. **Installieren:** `Installieren.cmd` doppelt anklicken. Das richtet ein kleines Hilfsprogramm für Ihr Windows-Konto ein, Administratorrechte braucht es nicht. Die Programme sind nicht signiert, deshalb kann Windows vorher warnen.
3. **Add-on hinzufügen:** In Betterbird oder Thunderbird *Add-ons und Themes* öffnen, auf das Zahnrad klicken, *Add-on aus Datei installieren* wählen und `telefon.xpi` öffnen.
4. **IP-Telefon anlegen:** Auf [fritz.box](http://fritz.box) unter *Telefonie → Telefoniegeräte → Neues Gerät einrichten* ein *Telefon* mit Anschluss *LAN/WLAN (IP-Telefon)* anlegen. Jedes Programm braucht ein eigenes; ein Konto, das schon MicroSIP oder ein anderes Telefon benutzt, bitte nicht mitverwenden.
5. **Anmelden:** Im Mailprogramm links auf das Telefon klicken und Benutzername und Kennwort des IP-Telefons eintragen.

Fragt die Windows-Firewall nach `telefon-helfer.exe`, erlauben Sie private Netzwerke.

### Nummern aus dem Webbrowser

In den Einstellungen des Telefons auf *Standard-App in Windows wählen* klicken und dort bei **TEL** „Telefon für Thunderbird“ auswählen. Danach öffnet ein Klick auf eine Nummer im Browser das Anruffenster. Gewählt wird erst, wenn Sie zustimmen, denn Webseiten können solche Links auch von selbst auslösen.

Läuft das Mailprogramm nicht, wird das zuletzt benutzte gestartet.

### Nummern im Adressbuch des Mailprogramms

Betterbird und Thunderbird geben `tel:`-Links zunächst an die Standard-App von Windows weiter, und das ohne Rückfrage. Ist dort noch ein anderes Telefonprogramm eingetragen, wählt dieses. Unter *Einstellungen → Allgemein → Dateien und Anhänge* können Sie bei `tel` „Telefon (Thunderbird)“ einstellen. Dann ruft ein Klick auf einen bekannten Kontakt sofort an; bei unbekannten Nummern und Steuercodes fragt das Telefon nach.

### Adresszeile ausblenden

Betterbird und Thunderbird zeigen über der Telefonseite eine Adresszeile. Ein Add-on kann sie nicht selbst ausblenden, eine Stilregel in Ihrem Profil schon:

1. *Hilfe → Informationen zur Fehlerbehebung* öffnen und beim *Profilordner* auf *Ordner öffnen* klicken.
2. Dort einen Ordner `chrome` anlegen und darin eine Textdatei `userChrome.css` mit diesem Inhalt. Gibt es die Datei schon, die Regel unten anfügen.

```css
.contentTabInstance:has(browser[initialBrowsingContextGroupId]) .contentTabToolbox {
  display: none;
}
```

3. Unter *Einstellungen → Allgemein* ganz unten *Konfiguration bearbeiten* öffnen, nach `toolkit.legacyUserProfileCustomizations.stylesheets` suchen und den Wert auf `true` stellen.
4. Das Mailprogramm neu starten.

Die Regel gilt für die Seiten aller Add-ons, normale Webseiten behalten ihre Adresszeile. Zum Rückgängigmachen die Regel wieder löschen. Geprüft ist sie mit Version 153, ein größeres Update des Mailprogramms kann sie unwirksam machen.

## Aktualisieren

Das Mailprogramm sucht selbst nach neuen Fassungen und installiert sie, wenn unter *Add-ons und Themes* die automatischen Updates eingeschaltet sind. Das Hilfsprogramm steckt in der Erweiterung und erneuert sich mit. Ein laufendes Gespräch wird dafür nicht unterbrochen.

## Entfernen

In den Einstellungen des Telefons *Konto entfernen* wählen, das löscht auch das gespeicherte Kennwort. Dann das Add-on im Mailprogramm entfernen und im entpackten Ordner ausführen:

```powershell
powershell -ExecutionPolicy Bypass -File installieren.ps1 -Entfernen
```

## Datenschutz und Sicherheit

- Das Telefon spricht nur mit Ihrer Fritz!Box. Es gibt keine Statistik und keinen eigenen Server. Nur die Suche nach Updates geht an GitHub.
- Das Kennwort liegt in der Windows-Anmeldeinformationsverwaltung, nicht im Profil des Mailprogramms.
- Anrufe und Ton werden nur von der Adresse der Fritz!Box angenommen. Löst `fritz.box` auf eine Adresse im Internet auf, meldet sich das Telefon nicht an.
- Gespräche sind im Heimnetz wie bei SIP-Telefonen an der Fritz!Box üblich nicht verschlüsselt.

Was das Add-on liest, mit dem Hilfsprogramm austauscht und speichert, steht in der [Datenschutzerklärung](DATENSCHUTZ.md). Sicherheitslücken bitte wie in [SECURITY.md](SECURITY.md) beschrieben melden.

## Aufbau

Erweiterungen dürfen keine UDP-Verbindungen öffnen. Deshalb besteht das Telefon aus zwei Teilen:

| Teil | Aufgabe |
| --- | --- |
| [`erweiterung/`](erweiterung) | Oberfläche, Kontakte, Anrufliste (JavaScript ohne Fremdbibliotheken) |
| [`helfer/`](helfer) | SIP, RTP, Ton über WASAPI und Telefonlinks aus Windows (Rust) |

Beide reden über [Native Messaging](https://developer.mozilla.org/docs/Mozilla/Add-ons/WebExtensions/Native_messaging). Das Mailprogramm startet und beendet das Hilfsprogramm.

## Entwickeln

Benötigt werden [Rust](https://rustup.rs) mit den Visual Studio Build Tools und Node.js ab Version 22.

```powershell
npm test                  # Nummern, vCards, Suche, Texte
npm run test:helfer       # Hilfsprogramm gegen eine nachgebaute Fritz!Box
.\bauen.ps1               # Baut alles nach dist\
```

Die Prüfung in den echten Programmen läuft mit Wegwerf-Profilen und ohne Fenster:

```powershell
cargo build --release --manifest-path helfer\Cargo.toml
cargo build --examples --manifest-path helfer\Cargo.toml
npm run test:programme
```

Sie sperrt alle Links nach außen, damit kein anderes Telefonprogramm wirklich wählt. Alle Nummern darin sind für Film und Fernsehen reserviert.

**Neue Fassung veröffentlichen:** Nummer in `erweiterung/manifest.json`, `helfer/Cargo.toml` und `package.json` erhöhen, [CHANGELOG.md](CHANGELOG.md) ergänzen und ein Tag wie `v0.2.1` pushen. GitHub Actions baut und veröffentlicht den Rest.

**Texte ändern:** Alle Texte der Oberfläche stehen in [`erweiterung/_locales`](erweiterung/_locales), auf Deutsch und Englisch. Fehlt einer, schlägt `npm test` fehl. Ändert sich, welche Daten das Add-on nutzt, gehören [DATENSCHUTZ.md](DATENSCHUTZ.md) und [PRIVACY.md](PRIVACY.md) angepasst.

## Lizenz

[MIT](LICENSE). Die Lizenzen der verwendeten Bibliotheken liegen jeder Fassung als `LIZENZEN-DRITTER.txt` bei.

Dies ist ein privates Projekt ohne Verbindung zu Mozilla, Betterbird, FRITZ! oder MicroSIP. Die Namen gehören ihren Inhabern.
