# Datenschutzerklärung

[English](PRIVACY.md)

Diese Erklärung gilt für das Add-on „Telefon“ für Betterbird und Thunderbird und sein Hilfsprogramm `telefon-helfer.exe`. Stand: 29. Dezember 2026, Version 0.3.0.

**Kurz gesagt:** Das Telefon spricht nur mit Ihrer Fritz!Box. Der Entwickler bekommt keine Daten. Es gibt keine Statistik, keine Werbung und keinen eigenen Server.

## Was das Add-on liest

- **Adressbücher:** Namen, Firmen, Rufnummern und E-Mail-Adressen, um Kontakte anzuzeigen und Anrufern einen Namen zu geben.
- **Angezeigte Nachricht:** nur die Absenderadresse, und nur wenn Sie in der Nachricht auf *Anrufen* klicken. Das Add-on sucht dazu die Rufnummer im Adressbuch. Den Inhalt der Nachricht liest es nicht.
- **Markierter Text:** wenn Sie das Kontextmenü öffnen, um zu erkennen, ob es eine Rufnummer ist.

## Was das Add-on mit dem Hilfsprogramm austauscht

Add-ons können nicht selbst telefonieren. Deshalb läuft auf demselben Computer ein Hilfsprogramm, das vom Mailprogramm gestartet und beendet wird.

An das Hilfsprogramm gehen:

- Adresse der Fritz!Box, Benutzername und, wenn Sie es neu eingeben, das Kennwort
- Orts- und Landesvorwahl, die gewählten Tongeräte und Toneinstellungen
- die Nummer, die Sie anrufen, und der Name des Kontakts dazu
- Bedienung im Gespräch: annehmen, auflegen, stummschalten, halten, Zifferntasten
- nach einem Update die neue Fassung des Hilfsprogramms

Vom Hilfsprogramm kommen:

- Zustand der Anmeldung und des Gesprächs
- Nummer und Name eines Anrufers, wie die Fritz!Box sie übermittelt
- Namen der Mikrofone und Lautsprecher
- Rufnummern aus Links, die Sie außerhalb des Mailprogramms anklicken, etwa im Webbrowser
- ob das Telefon in Windows als Standard für Telefonnummern eingestellt ist, und die eigene Versionsnummer

Das Adressbuch, E-Mails und die Anrufliste gehen nicht an das Hilfsprogramm.

## Was den Computer verlässt

- **An Ihre Fritz!Box:** Benutzername, ein Anmeldenachweis (das Kennwort selbst wird nicht übertragen), die gewählte Nummer, Zifferntasten und während eines Anrufs der Ton. Namen aus dem Adressbuch gehen nicht an die Box. Diese Verbindung ist wie bei IP-Telefonen an der Fritz!Box üblich nicht verschlüsselt und deshalb nur für Ihr Heimnetz gedacht. Die Fritz!Box und Ihr Telefonanbieter verarbeiten Anrufe wie bei jedem anderen Telefon.
- **An GitHub:** Betterbird oder Thunderbird fragt dort nach neuen Fassungen und lädt sie herunter. GitHub sieht dabei wie bei jedem Aufruf Ihre IP-Adresse. Es gilt die [Datenschutzerklärung von GitHub](https://docs.github.com/de/site-policy/privacy-policies/github-general-privacy-statement). Abschalten können Sie das unter *Add-ons und Themes* bei den automatischen Updates.

Das Add-on nimmt keine Gespräche auf.

## Was gespeichert wird

| Was | Wo | Löschen |
| --- | --- | --- |
| Einstellungen, ohne Kennwort | Profil des Mailprogramms | Add-on entfernen |
| Anrufliste: die letzten 500 Anrufe mit Nummer, Name, Zeit und Dauer | Profil des Mailprogramms | *Anrufliste leeren* oder Add-on entfernen |
| Kennwort | Windows-Anmeldeinformationsverwaltung | *Konto entfernen* |
| Welches Mailprogramm zuletzt benutzt wurde | Ordner des Hilfsprogramms | `installieren.ps1 -Entfernen` |

Bei eingehenden und verpassten Anrufen zeigt das Mailprogramm eine Benachrichtigung mit Name oder Nummer. Windows kann sie im Info-Center aufbewahren.

## Fragen

Bitte als [Issue auf GitHub](https://github.com/HndrkDrs/thunderbird-telefon/issues), ohne persönliche Daten hineinzuschreiben. Vertrauliches wie in [SECURITY.md](SECURITY.md) beschrieben. Änderungen an dieser Erklärung stehen im [Verlauf der Datei](https://github.com/HndrkDrs/thunderbird-telefon/commits/main/DATENSCHUTZ.md).
