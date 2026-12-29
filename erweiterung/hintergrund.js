// Verbindet Thunderbird mit dem Hilfsprogramm und hält den gemeinsamen Stand.

import { aelter, ausLink, istNummer, kanonisch, waehlbar } from "./nummern.js";
import { aufbauen } from "./kontakte.js";

const HELFER = "thunderbird_telefon";
const VERLAUF_MAX = 500;
const t = (schluessel, ...werte) => messenger.i18n.getMessage(schluessel, werte);
const VORGABEN = {
  server: "fritz.box", nutzer: "", land: "49", vorwahl: "",
  mikrofon: "", lautsprecher: "", klingel: "", klingeln: true, echo: true
};

const stand = {
  helfer: "startet", konto: { zustand: "aus", grund: "" }, ruf: null, vorschlag: null, verpasst: 0,
  einstellungen: { ...VORGABEN }
};
let verlauf = [];
let kontakte = aufbauen([]);
let helfer = null;
let versuche = 0;
let erneuert = false;
let updateWartet = false;
let fenster = null;
let raum = null;
const seiten = new Set();

const ort = () => ({ land: stand.einstellungen.land || "49", vorwahl: stand.einstellungen.vorwahl });
const anAlle = nachricht => seiten.forEach(s => s.postMessage(nachricht));
const standMelden = () => anAlle({ typ: "stand", stand });
const sagen = nachricht => helfer?.postMessage(nachricht);

// ---- Hilfsprogramm --------------------------------------------------------

function helferStarten() {
  if (helfer) return;
  stand.helfer = "startet";
  const port = helfer = messenger.runtime.connectNative(HELFER);
  let bereit = false;
  port.onMessage.addListener(m => {
    if (m.typ === "bereit") {
      bereit = true;
      versuche = 0;
      if (!erneuert && aelter(m.version, messenger.runtime.getManifest().version)) return helferErneuern();
      helferBereit();
    } else if (m.typ === "erneuert") {
      if (!m.ok) {
        console.error("Hilfsprogramm nicht erneuert:", m.einzelheit);
        return helferBereit();
      }
      helfer = null;
      port.disconnect();
      helferStarten();
    } else if (m.typ === "konto") {
      stand.konto = { zustand: m.zustand, grund: m.grund };
      standMelden();
      raumAnzeigen();
    } else if (m.typ === "anruf") anrufGemeldet(m);
    else if (m.typ === "link") vorschlagen(ausLink(m.ziel), true);
    else anAlle(m);
  });
  port.onDisconnect.addListener(p => {
    if (helfer !== port) return;
    helfer = null;
    console.warn("Hilfsprogramm beendet:", p.error?.message ?? "");
    if (stand.ruf) anrufGemeldet({ ...stand.ruf, zustand: "beendet", grund: "helfer" });
    stand.konto = { zustand: "aus", grund: "" };
    stand.helfer = "fehlt";
    if (bereit && versuche++ < 3) setTimeout(helferStarten, 1000 * versuche);
    standMelden();
    raumAnzeigen();
  });
}

function helferBereit() {
  stand.helfer = "bereit";
  kontoVerbinden();
  standMelden();
}

/** Nach einem Update der Erweiterung: gibt dem Hilfsprogramm die mitgelieferte neue Fassung. */
async function helferErneuern() {
  erneuert = true;
  const port = helfer;
  try {
    const antwort = await fetch("helfer/telefon-helfer.exe");
    const inhalt = await antwort.blob();
    const daten = await new Promise((ja, nein) => {
      const l = new FileReader();
      l.onload = () => ja(l.result.split(",")[1]);
      l.onerror = () => nein(l.error);
      l.readAsDataURL(inhalt);
    });
    port.postMessage({ typ: "erneuern", daten });
    // Fassung 0.1 kennt den Befehl nicht und antwortet nie.
    setTimeout(() => { if (helfer === port && stand.helfer === "startet") helferBereit(); }, 10_000);
  } catch (e) {
    console.error("Hilfsprogramm nicht erneuert:", e);
    if (helfer === port) helferBereit();
  }
}

function kontoVerbinden(kennwort = "") {
  if (stand.einstellungen.nutzer) sagen({ typ: "verbinden", ...stand.einstellungen, kennwort });
}

// ---- Anrufe ---------------------------------------------------------------

const kontaktZu = nummer => kontakte.nachNummer.get(kanonisch(nummer, ort()));

function waehlen(nummer, name = "", imTab = false) {
  const ziel = waehlbar(nummer, ort());
  if (!ziel || stand.ruf) return;
  stand.vorschlag = null;
  sagen({ typ: "waehlen", nummer: ziel, name: name || kontaktZu(nummer)?.name || "" });
  if (!imTab) fensterZeigen();
}

/**
 * Klick auf eine Nummer außerhalb des Telefons. Bekannte Nummern werden gleich
 * gewählt. Bei fremden, etwa aus einer E-Mail, fragt das Fenster erst nach:
 * Dahinter könnte eine teure Nummer oder ein Steuercode der Box stecken.
 * Links aus dem Webbrowser fragen immer, denn Webseiten können sie selbst auslösen.
 */
function vorschlagen(nummer, immerFragen = false) {
  if (stand.ruf) return fensterZeigen();
  const kontakt = kontaktZu(nummer);
  if (!immerFragen && kontakt && stand.konto.zustand === "angemeldet") return waehlen(nummer, kontakt.name);
  const ziel = waehlbar(nummer, ort());
  if (!ziel) return;
  stand.vorschlag = { nummer: ziel, name: kontakt?.name ?? "" };
  standMelden();
  fensterZeigen();
}

function anrufGemeldet(m) {
  const kontakt = kontaktZu(m.nummer);
  const vorher = stand.ruf?.id === m.id ? stand.ruf : null;
  const ruf = {
    ...m,
    name: kontakt?.name || m.name || "",
    firma: kontakt?.firma ?? "",
    beginn: vorher?.beginn ?? Date.now(),
    seit: vorher?.seit ?? (m.zustand === "verbunden" ? Date.now() : null)
  };
  if (m.zustand !== "beendet") {
    stand.ruf = ruf;
    standMelden();
    if (!vorher && m.eingehend) klingelt(ruf);
    if (ruf.seit) messenger.notifications.clear("anruf");
    return;
  }
  if (vorher || !stand.ruf) stand.ruf = null;
  if (vorher) messenger.notifications.clear("anruf");
  const verpasst = m.eingehend && ["verpasst", "anderes_gespraech"].includes(m.grund);
  verlauf.unshift({
    zeit: ruf.beginn, nummer: m.nummer, name: ruf.name, eingehend: m.eingehend, grund: m.grund,
    dauer: ruf.seit ? Math.round((Date.now() - ruf.seit) / 1000) : null, verpasst
  });
  verlauf.length = Math.min(verlauf.length, VERLAUF_MAX);
  if (verpasst) {
    stand.verpasst++;
    messenger.notifications.create("verpasst", {
      type: "basic", iconUrl: "bilder/telefon.svg",
      title: t("verpasster_anruf"), message: ruf.name || m.nummer || t("unbekannte_nummer")
    });
  }
  messenger.storage.local.set({ verlauf, verpasst: stand.verpasst });
  anAlle({ typ: "ende", ruf });
  anAlle({ typ: "verlauf", verlauf });
  standMelden();
  raumAnzeigen();
  if (updateWartet && !stand.ruf) messenger.runtime.reload();
}

function klingelt(ruf) {
  messenger.notifications.create("anruf", {
    type: "basic", iconUrl: "bilder/telefon.svg",
    title: ruf.name || ruf.nummer || t("unbekannte_nummer"),
    message: ruf.name ? t("nummer_ruft_an", ruf.nummer) : t("ruft_an")
  });
  fensterZeigen();
}

// ---- Fenster und Seitenleiste --------------------------------------------

async function fensterZeigen() {
  if (fenster !== null) {
    const da = await messenger.windows.update(await fenster, { focused: true }).catch(() => null);
    if (da) return;
  }
  const breite = 380, hoehe = 440;
  fenster = messenger.windows.create({
    type: "popup", url: "anruf.html", width: breite, height: hoehe, allowScriptsToClose: true,
    left: Math.max(0, screen.availLeft + screen.availWidth - breite - 24),
    top: Math.max(0, screen.availTop + screen.availHeight - hoehe - 24)
  }).then(w => w.id);
  fenster.catch(e => { console.error(e); fenster = null; });
}

messenger.windows.onRemoved.addListener(async id => {
  if (fenster === null || await fenster !== id) return;
  fenster = null;
  if (stand.vorschlag) {
    stand.vorschlag = null;
    standMelden();
  }
  sagen({ typ: "klingeln_aus" });
});

async function raumAnzeigen() {
  const knopf = {
    title: t(stand.konto.zustand === "angemeldet" || !stand.einstellungen.nutzer ? "name" : "nicht_verbunden_titel"),
    themeIcons: [16, 32].map(size => ({ light: "bilder/telefon-hell.svg", dark: "bilder/telefon-dunkel.svg", size })),
    badgeText: stand.verpasst ? String(stand.verpasst) : "",
    badgeBackgroundColor: "#c9302c"
  };
  raum ??= messenger.spaces.query({ isSelfOwned: true, name: "telefon" })
    .then(([r]) => r ?? messenger.spaces.create("telefon", "telefon.html", knopf));
  await messenger.spaces.update((await raum).id, "telefon.html", knopf);
}

// ---- Kontakte -------------------------------------------------------------

let warten = null;
async function kontakteLaden() {
  const buecher = await messenger.addressBooks.list(false);
  // Ein gestörtes Adressbuch soll die anderen nicht mitreißen.
  const teile = await Promise.all(buecher.map(b =>
    messenger.addressBooks.contacts.list(b.id).catch(e => (console.warn(b.name, e), []))));
  kontakte = aufbauen(teile.flat(), ort());
  anAlle({ typ: "kontakte", liste: kontakte.liste });
}
/** Beim Abgleich ändern sich viele Kontakte auf einmal, dann nur einmal neu lesen. */
function kontakteGeaendert() {
  clearTimeout(warten);
  warten = setTimeout(() => kontakteLaden().catch(console.error), 800);
}
const { contacts, onCreated, onDeleted } = messenger.addressBooks;
for (const e of [contacts.onCreated, contacts.onManyCreated, contacts.onUpdated, contacts.onDeleted, onCreated, onDeleted]) {
  e?.addListener(kontakteGeaendert);
}

// ---- Nachrichten der eigenen Seiten ---------------------------------------

const befehle = {
  waehlen: m => waehlen(m.nummer, m.name, m.imTab),
  vorschlagen: m => vorschlagen(m.nummer),
  annehmen: () => sagen({ typ: "annehmen" }),
  auflegen: () => sagen({ typ: "auflegen" }),
  stumm: m => sagen({ typ: "stumm", an: m.an }),
  halten: m => sagen({ typ: "halten", an: m.an }),
  ziffer: m => sagen({ typ: "ziffer", ziffer: m.ziffer }),
  geraete: () => sagen({ typ: "geraete" }),
  standard: () => sagen({ typ: "standard" }),
  standard_waehlen: () => sagen({ typ: "standard_waehlen" }),
  probe: m => sagen({ typ: "probe", geraet: m.geraet }),
  helfer: () => { versuche = 0; helferStarten(); standMelden(); },
  gesehen() {
    if (!stand.verpasst) return;
    stand.verpasst = 0;
    messenger.storage.local.set({ verpasst: 0 });
    messenger.notifications.clear("verpasst");
    raumAnzeigen();
    standMelden();
  },
  verlauf_leeren() {
    verlauf = [];
    messenger.storage.local.set({ verlauf });
    anAlle({ typ: "verlauf", verlauf });
  },
  /** Speichert Einstellungen. Das Kennwort geht nur an das Hilfsprogramm. */
  einstellen({ werte, kennwort }) {
    const alt = stand.einstellungen;
    const neu = stand.einstellungen = { ...alt, ...werte };
    messenger.storage.local.set({ einstellungen: neu });
    if (neu.land !== alt.land || neu.vorwahl !== alt.vorwahl) kontakteLaden();
    if (kennwort || neu.server !== alt.server || neu.nutzer !== alt.nutzer) kontoVerbinden(kennwort);
    else sagen({ typ: "ton", ...neu });
    standMelden();
  },
  trennen() {
    sagen({ typ: "vergessen", server: stand.einstellungen.server, nutzer: stand.einstellungen.nutzer });
    stand.einstellungen = { ...stand.einstellungen, nutzer: "" };
    messenger.storage.local.set({ einstellungen: stand.einstellungen });
    standMelden();
  }
};

messenger.runtime.onConnect.addListener(async seite => {
  seite.onMessage.addListener(async m => {
    await geladen;
    befehle[m.typ]?.(m);
  });
  seite.onDisconnect.addListener(() => seiten.delete(seite));
  await geladen;
  seiten.add(seite);
  seite.postMessage({ typ: "stand", stand });
  seite.postMessage({ typ: "verlauf", verlauf });
  seite.postMessage({ typ: "kontakte", liste: kontakte.liste });
});

/** Absender der angezeigten Nachricht und sein Kontakt. */
async function absender() {
  const [tab] = await messenger.tabs.query({ active: true, currentWindow: true });
  const { messages } = await messenger.messageDisplay.getDisplayedMessages(tab.id);
  if (!messages.length) return null;
  const mail = /<([^<>]+)>\s*$/.exec(messages[0].author)?.[1] ?? messages[0].author;
  return { mail, kontakt: kontakte.nachMail.get(mail.trim().toLowerCase()) ?? null };
}

// Nicht async: Sonst beantwortet dieser Zuhörer auch Nachrichten, die er nicht kennt.
messenger.runtime.onMessage.addListener(m => {
  if (m.typ === "tel") return geladen.then(() => vorschlagen(m.nummer));
  if (m.typ === "absender") return geladen.then(absender);
});

// ---- Menü und Hinweise ----------------------------------------------------

messenger.menus.onShown.addListener(async info => {
  const text = info.selectionText?.trim() ?? "";
  await messenger.menus.update("anrufen", { visible: istNummer(text), title: t("nummer_anrufen", text.replaceAll("&", "&&")) });
  messenger.menus.refresh();
});
messenger.menus.onClicked.addListener(async info => {
  await geladen;
  vorschlagen(info.selectionText);
});
messenger.notifications.onClicked.addListener(async id => {
  await geladen;
  if (id === "anruf") fensterZeigen();
  else if (id === "verpasst") messenger.spaces.open((await raum).id);
});

// ---- Start ----------------------------------------------------------------

// Ohne Zuhörer für den Programmstart lädt Thunderbird diese Seite erst später.
messenger.runtime.onStartup.addListener(() => {});
messenger.runtime.onInstalled.addListener(() => {});
// Ein Update beendet das Hilfsprogramm. Ein laufendes Gespräch geht vor.
messenger.runtime.onUpdateAvailable.addListener(() => {
  if (stand.ruf) updateWartet = true;
  else messenger.runtime.reload();
});

const geladen = (async () => {
  const g = await messenger.storage.local.get({ einstellungen: {}, verlauf: [], verpasst: 0 });
  stand.einstellungen = { ...VORGABEN, ...g.einstellungen };
  verlauf = g.verlauf;
  stand.verpasst = g.verpasst;
  messenger.menus.create({ id: "anrufen", title: t("anrufen"), contexts: ["selection"], visible: false },
    () => void messenger.runtime.lastError);
  await kontakteLaden().catch(console.error);
})();
geladen.then(() => {
  helferStarten();
  raumAnzeigen().catch(console.error);
});
