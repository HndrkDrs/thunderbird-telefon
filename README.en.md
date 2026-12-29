# Phone for Betterbird and Thunderbird

[Deutsch](README.md)

Make calls through your Fritz!Box, straight from the mail program and with its address book.

![Contacts and a call in progress (German interface)](docs/gespraech.png)

- **Contacts** from all address books in Betterbird or Thunderbird, including synchronised ones. Type a name or number, press Enter, done.
- **Incoming calls** open a small window with the name from the address book.
- **Click phone numbers** in the address book, in emails (select, right-click) and in the web browser.
- **Calls:** mute, hold, switch microphone and speaker, send digits, HD audio (G.722), echo and noise reduction.
- **Call history** with missed calls, light and dark design, in English and German.

The phone is deliberately simple: one call at a time, no transfer, no conference, no video.

> **Status:** Early. It is tested in Betterbird and Thunderbird 153 against a simulated Fritz!Box, but hardly on real devices yet. Do not rely on it for emergency calls.

## Set up

You need Windows 10 or 11, Betterbird or Thunderbird 140 or later, and a Fritz!Box in the same network.

1. **Download:** get `Telefon-fuer-Thunderbird.zip` from the [latest release](https://github.com/HndrkDrs/thunderbird-telefon/releases/latest) and extract it.
2. **Install:** double-click `Installieren.cmd`. It sets up a small helper program for your Windows account and needs no administrator rights. The programs are not signed, so Windows may warn you first.
3. **Add the add-on:** in Betterbird or Thunderbird open *Add-ons and Themes*, click the gear icon, choose *Install Add-on From File* and open `telefon.xpi`.
4. **Create an IP telephone:** on [fritz.box](http://fritz.box) go to *Telephony → Telephony Devices → Configure New Device* and add a *Telephone* connected through *LAN/Wi-Fi (IP telephone)*. Every program needs its own; please do not share an account that another phone app already uses.
5. **Sign in:** click the phone icon on the left of the mail program and enter the user name and password of the IP telephone.

If Windows Firewall asks about `telefon-helfer.exe`, allow private networks.

### Numbers from the web browser

In the phone's settings click *Choose default app in Windows* and select “Telefon für Thunderbird” for **TEL**. After that, clicking a number in the browser opens the call window. It only dials after you confirm, because websites can trigger such links on their own.

### Numbers in the mail program's address book

Betterbird and Thunderbird pass `tel:` links to the Windows default app without asking. If another phone app is set there, that app dials. Under *Settings → General → Files & Attachments* you can choose “Telefon (Thunderbird)” for `tel`. Clicking a known contact then calls right away; for unknown numbers and control codes the phone asks first.

### Hide the address bar

Betterbird and Thunderbird show an address bar above the phone page. An add-on cannot hide it, but a style rule in your profile can:

1. Open *Help → Troubleshooting Information* and click *Open Folder* next to *Profile Folder*.
2. Create a folder named `chrome` there, and in it a text file named `userChrome.css` with this content. If the file already exists, add the rule at the end.

```css
.contentTabInstance:has(browser[initialBrowsingContextGroupId]) .contentTabToolbox {
  display: none;
}
```

3. Under *Settings → General*, open the *Config Editor* at the very bottom, search for `toolkit.legacyUserProfileCustomizations.stylesheets` and set it to `true`.
4. Restart the mail program.

The rule applies to the pages of all add-ons; normal web pages keep their address bar. To undo it, delete the rule. It is tested with version 153, and a major update of the mail program may break it.

## Update and remove

The mail program finds and installs new versions by itself if automatic updates are enabled under *Add-ons and Themes*. The helper program is part of the add-on and is renewed with it.

To remove the phone, choose *Remove account* in its settings, which also deletes the saved password. Then remove the add-on in the mail program and run this in the extracted folder:

```powershell
powershell -ExecutionPolicy Bypass -File installieren.ps1 -Uninstall
```

## Privacy and security

The phone only talks to your Fritz!Box; only the update check goes to GitHub. The [privacy policy](PRIVACY.md) explains what the add-on reads, exchanges with the helper program and stores. Please report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Development

The code, its comments and the [detailed README](README.md) are in German. Interface texts are in [`erweiterung/_locales`](erweiterung/_locales).

## License

[MIT](LICENSE). The licenses of the libraries used are included in each release as `LIZENZEN-DRITTER.txt`.

This is a private project, not affiliated with Mozilla, Betterbird, FRITZ! or MicroSIP. The names belong to their owners.
