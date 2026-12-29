// Prüft die Erweiterung in echtem Thunderbird und Betterbird mit Wegwerf-Profilen.
//
//   node tests/thunderbird.mjs [--sichtbar]
//
// Ohne weitere Angaben laufen alle installierten Programme gleichzeitig. Startet
// je eine Testbox, meldet das Hilfsprogramm vorübergehend in der Registry an,
// spielt die wichtigsten Wege durch und legt Bilder in tests/bilder ab.

import { execFileSync, spawn } from "node:child_process";
import { appendFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { connect } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const wurzel = resolve(import.meta.dirname, "..");
const SCHLUESSEL = "HKCU\\Software\\Mozilla\\NativeMessagingHosts\\thunderbird_telefon";
const PROGRAMME = {
  thunderbird: "C:\\Program Files\\Mozilla Thunderbird\\thunderbird.exe",
  betterbird: "C:\\Program Files\\Betterbird\\betterbird.exe"
};
const schlaf = ms => new Promise(r => setTimeout(r, ms));
const reg = (...a) => execFileSync("reg", a, { stdio: ["ignore", "pipe", "ignore"] }).toString();
const NAME = process.env.TELEFON_PRUEFLING;

// ---- Leitung: ein Unterprozess je Programm --------------------------------

if (!NAME) {
  const arbeit = mkdtempSync(join(tmpdir(), "tb-telefon-"));
  let vorher = null;
  try { vorher = /REG_SZ\s+(.+?)\s*$/m.exec(reg("query", SCHLUESSEL, "/ve"))?.[1] ?? null; } catch { /* nicht eingerichtet */ }
  cpSync(join(wurzel, "helfer", "target", "release", "telefon-helfer.exe"), join(arbeit, "telefon-helfer.exe"));
  writeFileSync(join(arbeit, "wirt.json"), JSON.stringify({
    name: "thunderbird_telefon", description: "Test", path: "telefon-helfer.exe", type: "stdio",
    allowed_extensions: ["telefon@thunderbird-telefon.local"]
  }));
  reg("add", SCHLUESSEL, "/ve", "/d", join(arbeit, "wirt.json"), "/f");
  let codes = [];
  try {
    codes = await Promise.all(Object.keys(PROGRAMME).filter(n => existsSync(PROGRAMME[n])).map((name, i) => new Promise(r => {
      let text = "";
      const k = spawn(process.execPath, [import.meta.filename, ...process.argv.slice(2)], {
        env: { ...process.env, TELEFON_PRUEFLING: name, TELEFON_NR: String(i), TELEFON_ARBEIT: arbeit }
      });
      k.stdout.on("data", d => text += d);
      k.stderr.on("data", d => text += d);
      k.on("exit", code => { console.log(`== ${name}\n${text}`); r(code); });
    })));
  } finally {
    if (vorher) reg("add", SCHLUESSEL, "/ve", "/d", vorher, "/f");
    else reg("delete", SCHLUESSEL, "/f");
    try { rmSync(arbeit, { recursive: true, force: true, maxRetries: 5, retryDelay: 300 }); } catch { console.warn("Rest in " + arbeit); }
  }
  process.exit(codes.some(Boolean) ? 1 : 0);
}

const bilder = join(wurzel, "tests", "bilder", NAME);
const arbeit = join(process.env.TELEFON_ARBEIT, NAME);
const helferExe = join(process.env.TELEFON_ARBEIT, "telefon-helfer.exe");
const profil = join(arbeit, "profil");
const PORT = 2847 + Number(process.env.TELEFON_NR);
const BOXPORT = 5071 + Number(process.env.TELEFON_NR);
const SERVER = `127.0.0.1:${BOXPORT}`;
// Nummer des Kontakts, der über einen echten tel:-Link angeklickt wird. Voreingestellt ist eine
// Nummer, die für Filme reserviert ist und niemandem gehört. Eigene: TELEFON_TESTNUMMER=0170…
const KLICKNUMMER = (process.env.TELEFON_TESTNUMMER ?? "03023125042").replace(/\D/g, "");
const umgebung = { ...process.env, TELEFON_TON: "virtuell", TELEFON_LEITUNG: `-pruefung-${NAME}-${process.pid}` };
mkdirSync(profil, { recursive: true });
mkdirSync(bilder, { recursive: true });

// ---- Marionette: Fernsteuerung von Thunderbird ----------------------------

class Marionette {
  #sock; #puffer = Buffer.alloc(0); #offen = new Map(); #nr = 0;
  static async verbinden() {
    for (let i = 0; i < 100; i++) {
      const m = new Marionette();
      const da = await new Promise(r => {
        m.#sock = connect(PORT, "127.0.0.1", () => r(true)).on("error", () => r(false));
      });
      if (da) {
        m.#sock.on("data", d => m.#lesen(d));
        await m.sagen("WebDriver:NewSession", { capabilities: { alwaysMatch: {} } });
        await m.sagen("Marionette:SetContext", { value: "chrome" });
        await m.sagen("WebDriver:SetTimeouts", { script: 15000 });
        return m;
      }
      await schlaf(200);
    }
    throw new Error("Thunderbird antwortet nicht");
  }
  #lesen(d) {
    this.#puffer = Buffer.concat([this.#puffer, d]);
    for (;;) {
      const i = this.#puffer.indexOf(58);
      if (i < 0) return;
      const n = Number(this.#puffer.subarray(0, i));
      if (this.#puffer.length < i + 1 + n) return;
      const m = JSON.parse(this.#puffer.subarray(i + 1, i + 1 + n));
      this.#puffer = this.#puffer.subarray(i + 1 + n);
      if (!Array.isArray(m)) continue;
      const [, nr, fehler, wert] = m;
      const [ja, nein] = this.#offen.get(nr) ?? [];
      this.#offen.delete(nr);
      fehler ? nein?.(new Error(`${fehler.error}: ${fehler.message}\n${fehler.stacktrace}`)) : ja?.(wert);
    }
  }
  sagen(befehl, werte = {}) {
    return new Promise((ja, nein) => {
      const nr = ++this.#nr;
      this.#offen.set(nr, [ja, nein]);
      const b = JSON.stringify([0, nr, befehl, werte]);
      this.#sock.write(`${Buffer.byteLength(b)}:${b}`);
    });
  }
  /** Führt JavaScript mit vollen Rechten in Thunderbird aus. */
  async js(code, ...args) {
    const r = await this.sagen("WebDriver:ExecuteAsyncScript", {
      script: `const fertig = arguments[arguments.length - 1]; const args = [...arguments].slice(0, -1);
        (async () => { ${code} })().then(w => fertig({ w }), e => fertig({ e: String(e) + "\\n" + e.stack }));`,
      args, sandbox: "system", newSandbox: false
    });
    if (r.value.e) throw new Error(r.value.e);
    return r.value.w;
  }
}

// ---- Aufbau ---------------------------------------------------------------

const box = spawn(join(wurzel, "helfer", "target", "debug", "examples", "testbox.exe"), [BOXPORT], { stdio: ["pipe", "pipe", "inherit"] });
let boxText = "";
box.stdout.on("data", d => boxText += d);
const boxSagt = async text => {
  for (let i = 0; i < 80; i++) {
    if (boxText.includes(text)) return;
    await schlaf(100);
  }
  throw new Error(`Testbox meldet nicht „${text}“:\n${boxText}`);
};

writeFileSync(join(profil, "user.js"), Object.entries({
  // Sperre: Kein Link darf an ein Programm außerhalb gehen. Sonst wählt das Telefonprogramm, das in
  // Windows für tel: eingestellt ist, wirklich hinaus. Nur mitTelLinks() hebt sie kurz auf.
  "network.protocol-handler.external-default": false, "network.protocol-handler.external.tel": false,
  "network.protocol-handler.external.callto": false, "network.protocol-handler.external.sip": false,
  "marionette.port": PORT, "app.update.enabled": false, "ui.systemUsesDarkTheme": 0, "app.donation.eoy.version.viewed": 999,
  "mailnews.start_page.enabled": false, "mail.provider.suppress_dialog_on_startup": true,
  "mail.spotlight.firstRunDone": true, "mail.shell.checkDefaultClient": false, "mail.rights.version": 1,
  "datareporting.policy.dataSubmissionEnabled": false, "toolkit.telemetry.enabled": false,
  "mailnews.start_page_override.mstone": "ignore", "extensions.logging.enabled": true, "intl.locale.requested": "de"
}).map(([k, w]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(w)});`).join("\n"));

const tb = spawn(PROGRAMME[NAME], ["-profile", profil, "-no-remote", "-marionette", "-remote-allow-system-access",
  ...(process.argv.includes("--sichtbar") ? [] : ["-headless"])],
  { env: umgebung, stdio: "ignore" });

let ok = 0;
const schlecht = [];
async function pruefe(name, f) {
  try {
    await f();
    ok++;
    console.log(`✔ ${name}`);
  } catch (e) {
    schlecht.push(name);
    console.log(`✘ ${name}\n   ${String(e.message).split("\n").slice(0, 8).join("\n   ")}`);
  }
}

const HILFEN = `
  const HTML = "http://www.w3.org/1999/xhtml";
  const ID = "telefon@thunderbird-telefon.local";
  const { setTimeout: spaeter } = ChromeUtils.importESModule("resource://gre/modules/Timer.sys.mjs");
  const schlaf = ms => new Promise(r => spaeter(r, ms));
  const haupt = () => Services.wm.getMostRecentWindow("mail:3pane");
  const politik = () => WebExtensionPolicy.getByID(ID);
  /** Alle Browser-Elemente der Erweiterung, mit ihrer Seite */
  const seiten = () => {
    const l = [];
    for (const w of Services.wm.getEnumerator(null)) {
      for (const b of w.document.querySelectorAll("browser")) {
        if (b.currentURI?.scheme === "moz-extension" && b.currentURI.host === politik()?.mozExtensionHostname) l.push(b);
      }
    }
    return l;
  };
  const seite = async name => {
    for (let i = 0; i < 60; i++) {
      const b = seiten().find(b => b.currentURI.filePath === "/" + name);
      if (b) return b;
      await schlaf(100);
    }
    throw new Error("Seite fehlt: " + name + ", offen: " + seiten().map(b => b.currentURI.spec));
  };
  const drin = async (name, code, ...a) => {
    const b = await seite(name);
    return b.browsingContext.currentWindowGlobal.getActor("MarionetteCommands") && null;
  };
`;

let m;
try {
  m = await Marionette.verbinden();
  const js = (code, ...a) => m.js(HILFEN + code, ...a);

  /** Führt Code in einer Seite der Erweiterung aus und wartet, bis er etwas Wahres liefert. */
  const inSeite = (name, code, ...a) => js(`
    const [name, code, a] = args;
    const quelle = "data:text/javascript;charset=utf-8," + encodeURIComponent(\`
      addMessageListener("tel-test", function h(n) {
        if (n.data.nr !== NR) return;
        removeMessageListener("tel-test", h);
        const sb = new Cu.Sandbox(content, { sandboxPrototype: content, wantXrays: false });
        let w; try { w = Cu.evalInSandbox("JSON.stringify((" + n.data.code + ")(..." + JSON.stringify(n.data.a) + ") ?? null)", sb); }
        catch (e) { w = JSON.stringify({ fehler: String(e) }); }
        sendAsyncMessage("tel-antwort", { nr: n.data.nr, w });
      });\`);
    let letzte;
    for (let i = 0; i < 80; i++) {
      const b = await seite(name);
      const nr = Math.floor(Math.random() * 1e9);
      const mm = b.messageManager;
      letzte = await Promise.race([schlaf(1000), new Promise(r => {
        mm.addMessageListener("tel-antwort", function h(n) {
          if (n.data.nr !== nr) return;
          mm.removeMessageListener("tel-antwort", h);
          r(JSON.parse(n.data.w));
        });
        mm.loadFrameScript(quelle.replaceAll("NR", nr), false);
        mm.sendAsyncMessage("tel-test", { nr, code, a });
      })]);
      if (letzte && !letzte.fehler) return letzte;
      await schlaf(100);
    }
    throw new Error("Bedingung in " + name + " nicht erfüllt: " + code + " → " + JSON.stringify(letzte));
  `, name, String(code), a);

  const text = (name, wert, wo = "body") => inSeite(name, (wo, wert) => document.querySelector(wo)?.innerText.includes(wert), wo, wert);
  const klick = (name, wahl, inhalt = "") => inSeite(name, (wahl, inhalt) => {
    const e = [...document.querySelectorAll(wahl)].find(e => e.innerText.includes(inhalt) && !e.disabled);
    e?.click();
    return !!e;
  }, wahl, inhalt);
  const tippen = (name, wahl, wert) => inSeite(name, (wahl, wert) => {
    const e = document.querySelector(wahl);
    if (!e) return false;
    e.value = wert;
    e.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  }, wahl, wert);
  const bild = async (datei, name) => {
    await schlaf(250);
    const daten = await js(`
      const b = await seite(args[0]);
      const r = b.getBoundingClientRect();
      const bm = await b.browsingContext.currentWindowGlobal.drawSnapshot(new DOMRect(0, 0, r.width, r.height), 1.5, "white");
      const c = b.ownerDocument.createElementNS(HTML, "canvas");
      c.width = bm.width; c.height = bm.height;
      c.getContext("2d").drawImage(bm, 0, 0);
      return c.toDataURL("image/png").split(",")[1];`, name);
    writeFileSync(join(bilder, datei + ".png"), Buffer.from(daten, "base64"));
  };
  const weg = name => js(`
    for (let i = 0; i < 60; i++) { if (!seiten().some(b => b.currentURI.filePath === "/" + args[0])) return true; await schlaf(100); }
    throw new Error("Seite noch offen: " + args[0]);`, name);

  await pruefe("Erweiterung installieren", async () => {
    await js(`
      const { MailServices } = ChromeUtils.importESModule("resource:///modules/MailServices.sys.mjs");
      const { VCardUtils } = ChromeUtils.importESModule("resource:///modules/VCardUtils.sys.mjs");
      for (let i = 0; i < 100 && !haupt()?.gSpacesToolbar; i++) await schlaf(100);
      haupt().resizeTo(1240, 820);
      const buch = MailServices.ab.directories[0];
      for (const v of args[0]) buch.addCard(VCardUtils.vCardToAbCard(v));
      const { AddonManager } = ChromeUtils.importESModule("resource://gre/modules/AddonManager.sys.mjs");
      const { FileUtils } = ChromeUtils.importESModule("resource://gre/modules/FileUtils.sys.mjs");
      await AddonManager.installTemporaryAddon(new FileUtils.File(args[1]));`,
    [
      ["Erna Müller", "", "cell:0171 3920012", "home:+49 (0)30 23125 100"], ["Bäckerei Krume", "", "work:030 23125200"],
      ["Jonas Weber", "Weber Elektrotechnik", "work:+49 40 66969 333", "cell:0171 3920034"], ["Aylin Yıldız", "Stadtwerke", "work:030 23125010"],
      ["Dr. Petra Sommer", "Praxis am Markt", "work:030 23125 440", "fax:030 23125 441"], ["Tom Becker", "", "cell:+49 171 3920056"],
      ["Mia Lindner", "", "cell:" + KLICKNUMMER], ["Karl Vogt", "Vogt & Söhne", "work:089 99998 221"]
    ].map(([n, f, ...t]) => ["BEGIN:VCARD", "VERSION:4.0", `FN:${n}`, f && `ORG:${f}`, `EMAIL:${n.split(" ").at(-1).toLowerCase()}@example.org`,
      ...t.map(x => { const [a, z] = x.split(/:(.*)/); return `TEL;TYPE=${a};VALUE=TEXT:${z}`; }), "END:VCARD"].filter(Boolean).join("\r\n")),
    join(wurzel, "erweiterung"));
  });

  const bereichOeffnen = (titel = "Telefon") => js(`
      for (let i = 0; i < 60; i++) {
        const k = [...haupt().document.querySelectorAll("#spacesToolbar button")].find(b => b.title.startsWith(args[0]));
        if (k) { k.click(); return; }
        await schlaf(100);
      }
      throw new Error("Kein Knopf " + args[0]);`, titel);

  await pruefe("Bereich in der Seitenleiste öffnen", async () => {
    await bereichOeffnen();
    await text("telefon.html", "Noch nicht eingerichtet");
    await inSeite("telefon.html", () => document.querySelector("#lautsprecher")?.options.length > 0);
    await bild("1-einrichten", "telefon.html");
  });

  await pruefe("Falsches Kennwort wird erklärt", async () => {
    await tippen("telefon.html", "#server", SERVER);
    await tippen("telefon.html", "#nutzer", "thunderbird");
    await tippen("telefon.html", "#vorwahl", "030");
    await tippen("telefon.html", "#kennwort", "falsch");
    await klick("telefon.html", ".wichtig");
    await text("telefon.html", "Benutzername oder Kennwort stimmt nicht", "#konto");
  });

  await pruefe("Anmelden", async () => {
    await tippen("telefon.html", "#kennwort", "geheim-1234");
    await klick("telefon.html", ".wichtig");
    await text("telefon.html", "Mit der Fritz!Box verbunden", "#konto");
    await klick("telefon.html", "[data-ansicht=kontakte]");
    await text("telefon.html", "Jonas Weber", "#ansicht");
    await bild("2-kontakte", "telefon.html");
  });

  await pruefe("Kontakt suchen und mit Eingabetaste anrufen", async () => {
    await tippen("telefon.html", "#eingabe", "krume");
    await inSeite("telefon.html", () => document.querySelectorAll(".liste > li").length === 1);
    await inSeite("telefon.html", () => { document.querySelector("#waehlen").requestSubmit(); return true; });
    await boxSagt("GEWAEHLT 03023125200");
    await text("telefon.html", "Verbunden", ".tafel");
    await text("telefon.html", "Bäckerei Krume", ".tafel");
    await klick("telefon.html", ".tastenfeld button", "7");
    await boxSagt("ZIFFER 7");
    await klick("telefon.html", "[data-id=stumm]");
    await text("telefon.html", "Ton an", ".tafel");
    await bild("3-gespraech", "telefon.html");
    await klick("telefon.html", "[data-id=auflegen]");
    await boxSagt("BYE");
    await inSeite("telefon.html", () => document.querySelector(".tafel").hidden);
  });

  await pruefe("Eingehender Anruf öffnet das Fenster mit Namen", async () => {
    box.stdin.write("ruf 01713920012 Irgendwer\n");
    await text("anruf.html", "Erna Müller");
    await text("anruf.html", "Ruft an");
    await bild("4-anruf", "anruf.html");
    await klick("anruf.html", "[data-id=annehmen]");
    await text("anruf.html", "Verbunden");
    await inSeite("anruf.html", () => document.querySelector("[data-geraet=mikrofon]").checkVisibility()
      && document.documentElement.scrollHeight <= innerHeight);
    await bild("5-anruf-verbunden", "anruf.html");
  });

  await pruefe("Mikrofon und Lautsprecher im Gespräch umschalten", async () => {
    // Das künstliche Mikrofon „stille“ gibt es nur für Tests, deshalb steht es nicht in der Liste.
    const schalten = (name, wert) => inSeite("anruf.html", (name, wert) => {
      const s = document.querySelector(`[data-geraet=${name}]`);
      if (![...s.options].some(o => o.value === wert)) s.append(new Option(wert, wert));
      s.value = wert;
      s.dispatchEvent(new Event("change", { bubbles: true }));
      return true;
    }, name, wert);
    const steht = (seite, name, wert) => inSeite(seite, (name, wert) => document.querySelector(`[data-geraet=${name}]`)?.value === wert, name, wert);
    await schalten("mikrofon", "stille");
    await boxSagt("still");
    await schalten("lautsprecher", "anderer");
    // Das Telefon zeigt dieselbe Wahl, und sie bleibt nach dem Gespräch gespeichert.
    for (const s of ["anruf.html", "telefon.html"]) {
      await steht(s, "mikrofon", "stille");
      await steht(s, "lautsprecher", "anderer");
    }
    await bild("5-anruf-geraete", "telefon.html");
    await schalten("mikrofon", "");
    await schalten("lautsprecher", "");
    await steht("telefon.html", "lautsprecher", "");
    box.stdin.write("ende\n");
    await text("anruf.html", "Aufgelegt");
    await inSeite("telefon.html", () => !document.querySelector(".tonwahl").checkVisibility());
    await weg("anruf.html");
  });

  await pruefe("Verpasster Anruf steht in der Liste", async () => {
    box.stdin.write("ruf 04066969999 Unbekannt GmbH\n");
    await text("anruf.html", "Unbekannt GmbH");
    box.stdin.write("abbruch\n");
    await weg("anruf.html");
    await klick("telefon.html", "[data-ansicht=verlauf]");
    await text("telefon.html", "Verpasst", "#ansicht");
    await text("telefon.html", "Erna Müller", "#ansicht");
    await bild("6-anrufliste", "telefon.html");
  });

  /** Lässt tel:-Links zu, solange f läuft, und nur, wenn sie sicher bei der Erweiterung landen. */
  const mitTelLinks = async f => {
    try {
      await js(`
        const dienst = Cc["@mozilla.org/uriloader/external-protocol-service;1"].getService(Ci.nsIExternalProtocolService);
        // So stellt man es unter Einstellungen → Allgemein → Dateien und Anhänge ein.
        const wahl = dienst.getProtocolHandlerInfo("tel");
        wahl.preferredAction = Ci.nsIHandlerInfo.useHelperApp;
        wahl.alwaysAskBeforeHandling = false;
        Cc["@mozilla.org/uriloader/handler-service;1"].getService(Ci.nsIHandlerService).store(wahl);
        const i = dienst.getProtocolHandlerInfo("tel");
        const h = i.preferredApplicationHandler;
        const eigene = "moz-extension://" + politik().mozExtensionHostname + "/";
        if (i.preferredAction !== Ci.nsIHandlerInfo.useHelperApp || i.alwaysAskBeforeHandling
          || !(h instanceof Ci.nsIWebHandlerApp) || !h.uriTemplate.startsWith(eigene)) {
          throw new Error("tel: ginge nicht an die Erweiterung, Klick unterlassen");
        }
        Services.prefs.setBoolPref("network.protocol-handler.external.tel", true);`);
      await f();
    } finally {
      await js(`Services.prefs.setBoolPref("network.protocol-handler.external.tel", false);`);
    }
  };

  await pruefe("Klick auf eine Nummer im Thunderbird-Adressbuch wählt", () => mitTelLinks(async () => {
    await js(`
      const w = await haupt().toAddressBook();
      const d = () => haupt().document.getElementById("tabmail").currentTabInfo.browser.contentWindow;
      for (let i = 0; i < 60 && !d()?.cardsPane?.cardsList?.view?.rowCount; i++) await schlaf(100);
      const f = d();
      const n = [...Array(f.cardsPane.cardsList.view.rowCount).keys()].find(i => f.cardsPane.cardsList.view.getCardFromRow(i).displayName === "Mia Lindner");
      f.cardsPane.cardsList.selectedIndex = n;
      for (let i = 0; i < 60; i++) {
        const a = f.document.querySelector(".details-phone-numbers a[href^='tel:']");
        if (a?.offsetParent) { a.click(); return; }
        await schlaf(100);
      }
      throw new Error("Kein tel:-Link");`);
    await boxSagt("GEWAEHLT " + KLICKNUMMER);
    await text("anruf.html", "Mia Lindner");
    await schlaf(500);
    const da = await js(`return { url: haupt().document.getElementById("tabmail").currentTabInfo.browser.currentURI.spec,
      seiten: seiten().map(b => b.currentURI.filePath) };`);
    if (da.url !== "about:addressbook") throw new Error("Adressbuch wurde verlassen: " + JSON.stringify(da));
    if (da.seiten.includes("/waehlen.html")) throw new Error("waehlen.html bleibt offen");
    await klick("anruf.html", "[data-id=auflegen]");
    await weg("anruf.html");
  }));

  await pruefe("Fremde Nummern und Steuercodes werden nie ohne Rückfrage gewählt", async () => {
    await js(`
      const uri = Services.io.newURI("tel:" + encodeURIComponent("**21*0900123#"));
      Cc["@mozilla.org/uriloader/external-protocol-service;1"].getService(Ci.nsIExternalProtocolService)
        .getProtocolHandlerInfo("tel").preferredApplicationHandler.QueryInterface(Ci.nsIWebHandlerApp).launchWithURI(uri);`);
    await text("anruf.html", "Steuercode");
    await bild("7-rueckfrage", "anruf.html");
    if (boxText.includes("GEWAEHLT **21")) throw new Error("wurde gewählt!");
    await js(`(await seite("anruf.html")).ownerDocument.defaultView.close();`);
    await weg("anruf.html");
  });

  await pruefe("Telefonlink aus Windows fragt nach und wählt erst dann", async () => {
    // Genau so ruft Windows das Programm auf, wenn man im Browser auf eine Nummer klickt.
    execFileSync(helferExe, ["tel:+49%2030%2023125010"], { env: umgebung, timeout: 5000 });
    await text("anruf.html", "Diese Nummer anrufen?");
    await text("anruf.html", "Aylin Yıldız");
    if (boxText.includes("GEWAEHLT 03023125010")) throw new Error("ohne Zustimmung gewählt");
    await klick("anruf.html", "[data-id=annehmen]");
    await boxSagt("GEWAEHLT 03023125010");
    await text("anruf.html", "Verbunden");
    await klick("anruf.html", "[data-id=auflegen]");
    await weg("anruf.html");
  });

  await pruefe("Hilfsprogramm merkt sich das Mailprogramm", async () => {
    const merk = readFileSync(join(process.env.TELEFON_ARBEIT, "mailprogramm.txt"), "utf8").toLowerCase();
    if (!Object.values(PROGRAMME).some(p => p.toLowerCase() === merk)) throw new Error(merk);
  });

  await pruefe("Kennwort liegt nicht im Thunderbird-Profil", async () => {
    const e = await js(`
      const { ExtensionStorageIDB } = ChromeUtils.importESModule("resource://gre/modules/ExtensionStorageIDB.sys.mjs");
      const k = await ExtensionStorageIDB.open(ExtensionStorageIDB.getStoragePrincipal(politik().extension), false);
      return JSON.stringify(await k.get());`);
    if (!e.includes(SERVER)) throw new Error("Einstellungen fehlen: " + e.slice(0, 200));
    if (e.includes("geheim")) throw new Error("Kennwort im Speicher der Erweiterung");
  });

  await pruefe("Absender einer E-Mail wird im Adressbuch gefunden", async () => {
    // Betterbird schließt beim Anzeigen einer Nachricht deren Windows-Hinweis. Ohne Fenster fehlt der Dienst
    // dafür, und die Nachricht gilt nie als geladen. Ein leerer Ersatz genügt.
    await js(`
      const name = "@mozilla.org/system-alerts-service;1";
      try { Cc[name].getService(Ci.nsIAlertsService); } catch {
        const dienst = { QueryInterface: ChromeUtils.generateQI(["nsIAlertsService"]), showAlert() {}, showAlertNotification() {}, closeAlert() {} };
        Components.manager.QueryInterface(Ci.nsIComponentRegistrar)
          .registerFactory(Services.uuid.generateUUID(), "", name, { createInstance: iid => dienst.QueryInterface(iid) });
      }`);
    await inSeite("telefon.html", () => {
      const mail = ["From: J. Weber <weber@example.org>", "To: ich@example.org", "Subject: Angebot", "Date: Mon, 5 Jan 2026 10:00:00 +0100",
        "Message-ID: <pruefung@example.org>", "Content-Type: text/plain", "", "Hallo"].join("\r\n");
      window.pruefung = {};
      messenger.messageDisplay.open({ file: new File([mail], "angebot.eml", { type: "message/rfc822" }), location: "tab", active: true });
      return true;
    });
    await inSeite("telefon.html", () => {
      messenger.runtime.sendMessage({ typ: "absender" }).then(a => window.pruefung.antwort = a, () => {});
      messenger.runtime.sendMessage({ typ: "gibt es nicht" }).then(a => window.pruefung.fremd = a === undefined, () => window.pruefung.fremd = true);
      const { antwort, fremd } = window.pruefung;
      return antwort?.mail === "weber@example.org" && antwort.kontakt?.name === "Jonas Weber" && fremd;
    });
    await js(`const t = haupt().document.getElementById("tabmail"); t.closeTab(t.currentTabInfo);`);
  });

  await pruefe("Dunkles Design", async () => {
    await js(`Services.prefs.setIntPref("ui.systemUsesDarkTheme", 1);
      const t = haupt().document.getElementById("tabmail");
      t.switchToTab(t.tabInfo.find(i => i.browser?.currentURI.filePath === "/telefon.html"));`);
    await klick("telefon.html", "[data-ansicht=kontakte]");
    await tippen("telefon.html", "#eingabe", "030 23");
    await inSeite("telefon.html", () => matchMedia("(prefers-color-scheme: dark)").matches);
    await bild("8-dunkel", "telefon.html");
  });

  const neu = join(arbeit, "neu");
  await pruefe("Update der Erweiterung erneuert das Hilfsprogramm", async () => {
    // Eine höhere Fassung bringt ein Hilfsprogramm mit, das an seinem Anhang zu erkennen ist.
    const marke = "NEUE FASSUNG";
    cpSync(join(wurzel, "erweiterung"), neu, { recursive: true });
    const manifest = JSON.parse(readFileSync(join(neu, "manifest.json"), "utf8"));
    writeFileSync(join(neu, "manifest.json"), JSON.stringify({ ...manifest, version: "99.0.0" }));
    mkdirSync(join(neu, "helfer"), { recursive: true });
    cpSync(join(wurzel, "helfer", "target", "release", "telefon-helfer.exe"), join(neu, "helfer", "telefon-helfer.exe"));
    appendFileSync(join(neu, "helfer", "telefon-helfer.exe"), marke);
    await js(`
      const { AddonManager } = ChromeUtils.importESModule("resource://gre/modules/AddonManager.sys.mjs");
      const { FileUtils } = ChromeUtils.importESModule("resource://gre/modules/FileUtils.sys.mjs");
      await AddonManager.installTemporaryAddon(new FileUtils.File(args[0]));`, neu);
    await bereichOeffnen();
    await text("telefon.html", "Mit der Fritz!Box verbunden", "#konto");
    for (let i = 0; !readFileSync(helferExe).subarray(-marke.length).equals(Buffer.from(marke)); i++) {
      if (i > 50) throw new Error("Hilfsprogramm ist noch das alte");
      await schlaf(100);
    }
  });

  await pruefe("Oberfläche auf Englisch", async () => {
    // Die Sprache wählt die Erweiterung beim Start, deshalb wird sie neu geladen.
    await js(`
      Services.prefs.setIntPref("ui.systemUsesDarkTheme", 0);
      Services.locale.availableLocales = ["en-US"];
      Services.locale.requestedLocales = ["en-US"];
      const { AddonManager } = ChromeUtils.importESModule("resource://gre/modules/AddonManager.sys.mjs");
      const { FileUtils } = ChromeUtils.importESModule("resource://gre/modules/FileUtils.sys.mjs");
      const a = await AddonManager.installTemporaryAddon(new FileUtils.File(args[0]));
      if (a.name !== "Phone") throw new Error("Name: " + a.name);`, neu);
    await bereichOeffnen("Phone");
    await text("telefon.html", "Connected to the Fritz!Box", "#konto");
    await inSeite("telefon.html", () => document.documentElement.lang === "en" && document.title === "Phone"
      && document.querySelector("#eingabe").placeholder === "Name or number");
    await text("telefon.html", "Mobile", "#ansicht");
    await bild("9-englisch-kontakte", "telefon.html");
    await klick("telefon.html", "[data-ansicht=verlauf]");
    await text("telefon.html", "Outgoing, ", "#ansicht");
    await bild("9-englisch-anrufliste", "telefon.html");
    box.stdin.write("ruf 01713920012 Irgendwer\n");
    await text("anruf.html", "Incoming call");
    await bild("9-englisch-anruf", "anruf.html");
    await klick("anruf.html", "[data-id=annehmen]", "Answer");
    await text("anruf.html", "Connected");
    await bild("9-englisch-verbunden", "anruf.html");
    box.stdin.write("ende\n");
    await text("anruf.html", "Call ended");
    await weg("anruf.html");
    await klick("telefon.html", "[data-ansicht=einstellungen]");
    await inSeite("telefon.html", () => document.querySelector("#lautsprecher")?.options[0]?.text === "Windows default");
    await bild("9-englisch-einstellungen", "telefon.html");
    await inSeite("telefon.html", () => { document.querySelector("#ansicht").scrollTop = 9999; return true; });
    await bild("9-englisch-einstellungen-unten", "telefon.html");
  });

  await pruefe("Konto entfernen löscht auch das Kennwort", async () => {
    await klick("telefon.html", "[data-ansicht=einstellungen]");
    await klick("telefon.html", ".einfach", "Remove account");
    await boxSagt("ABGEMELDET");
    await text("telefon.html", "Not set up yet", "#konto");
    const liste = execFileSync("cmdkey", ["/list"]).toString("latin1");
    if (liste.includes(`thunderbird@${SERVER}`)) throw new Error("Kennwort noch gespeichert");
  });

  const fehler = await js(`
    return Services.console.getMessageArray().map(n => { try { n.QueryInterface(Ci.nsIScriptError);
      return n.sourceName.includes("moz-extension") || n.errorMessage.includes("telefon") ? (n.flags & 1 ? "Warnung " : "Fehler ") + n.errorMessage + " " + n.sourceName + ":" + n.lineNumber : null; } catch { return null; } })
      .filter(Boolean);`);
  if (fehler.length) console.log("Konsole:\n  " + [...new Set(fehler)].join("\n  "));
} catch (e) {
  schlecht.push("Ablauf");
  console.error(e);
} finally {
  await Promise.race([m?.sagen("Marionette:Quit", { flags: ["eForceQuit"] }).catch(() => {}), schlaf(3000)]);
  await Promise.race([new Promise(r => tb.exitCode !== null ? r() : tb.once("exit", r)), schlaf(5000)]);
  if (tb.exitCode === null) tb.kill();
  box.kill();
  // Falls die Prüfung vor „Konto entfernen“ abbrach
  const rest = execFileSync("cmdkey", ["/list"]).toString("latin1").match(/target=(thunderbird@127\.0\.0\.1\S*.*)/g) ?? [];
  for (const r of rest) if (r.includes(SERVER)) execFileSync("cmdkey", ["/delete:" + r.slice(7).trim()]);
}
console.log(`\n${ok} bestanden, ${schlecht.length} fehlgeschlagen`);
process.exit(schlecht.length ? 1 : 0);
