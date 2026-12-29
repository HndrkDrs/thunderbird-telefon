import { ENDE, FEHLER, Tafel, el, symbol, tastenfeld, uhr, verbinden } from "./gemeinsam.js";
import { suchen } from "./kontakte.js";
import { istNummer } from "./nummern.js";

const $ = id => document.getElementById(id);
const STUFE = 100;
const KONTO = {
  kennwort: "Benutzername oder Kennwort stimmt nicht", kennwort_fehlt: "Kennwort fehlt",
  nicht_erreichbar: "Fritz!Box antwortet nicht, neuer Versuch läuft",
  name_unbekannt: "Fritz!Box nicht gefunden, neuer Versuch läuft",
  fremde_box: "„fritz.box“ führt ins Internet statt zu Ihrer Box. Tragen Sie die IP-Adresse der Box ein.",
  abgewiesen: "Die Fritz!Box lehnt die Anmeldung ab", eingaben: "Server oder Benutzername ist ungültig",
  tresor: "Windows konnte das Kennwort nicht speichern"
};

let stand = null, kontakte = [], verlauf = [], geraete = null, standard = null, letzter = null;
let ansicht = new URLSearchParams(location.search).get("ansicht") ?? "kontakte";
let auswahl = 0;

const sagen = verbinden({
  stand(m) {
    const erster = !stand;
    stand = m.stand;
    if (stand.ruf) letzter = null;
    // Ohne Konto hilft die Kontaktliste nicht weiter.
    if (erster && !stand.einstellungen.nutzer) ansicht = "einstellungen";
    kopfZeichnen();
    tafel.zeigen(stand.ruf ?? letzter, null);
    if (erster || ansicht !== "einstellungen") zeichnen(erster);
  },
  kontakte(m) { kontakte = m.liste; if (ansicht === "kontakte") zeichnen(); },
  verlauf(m) { verlauf = m.verlauf; if (ansicht === "verlauf") zeichnen(); },
  geraete(m) { geraete = m; if (ansicht === "einstellungen") geraeteFuellen(); },
  standard(m) { standard = m.ist; if (ansicht === "einstellungen") standardZeigen(); },
  fehler(m) { melden(FEHLER[m.grund] ?? m.einzelheit); },
  ende(m) {
    letzter = m.ruf;
    tafel.zeigen(letzter, null);
    setTimeout(() => {
      if (letzter !== m.ruf) return;
      letzter = null;
      tafel.zeigen(stand.ruf, null);
    }, 4000);
  }
});

const tafel = new Tafel(sagen);
const meldung = el("p", { className: "hinweis", role: "alert", hidden: true });
const feld = tastenfeld(z => {
  if (stand?.ruf?.zustand === "verbunden") return sagen("ziffer", { ziffer: z });
  const e = $("eingabe");
  e.setRangeText(z, e.selectionStart, e.selectionEnd, "end");
  e.focus();
  e.dispatchEvent(new Event("input"));
});
$("seite").append(tafel.element, meldung, feld);
$("anrufen").prepend(symbol("hoerer"));

let meldungsuhr;
function melden(text) {
  if (!text) return;
  meldung.textContent = text;
  meldung.hidden = false;
  clearTimeout(meldungsuhr);
  meldungsuhr = setTimeout(() => meldung.hidden = true, 8000);
}

const waehlen = (nummer, name = "") => {
  if (stand.konto.zustand !== "angemeldet") return melden(FEHLER.nicht_angemeldet);
  if (stand.ruf) return melden(FEHLER.besetzt);
  sagen("waehlen", { nummer, name, imTab: true });
  $("eingabe").value = "";
  eingabeGeaendert();
};

// ---- Kopfzeile ------------------------------------------------------------

function kopfZeichnen() {
  const { konto, einstellungen, helfer } = stand;
  const k = $("konto");
  k.dataset.lage = helfer === "fehlt" ? "fehler" : konto.zustand;
  k.textContent =
    helfer === "fehlt" ? "Hilfsprogramm fehlt"
    : konto.zustand === "angemeldet" ? "Mit der Fritz!Box verbunden"
    : konto.zustand === "fehler" ? KONTO[konto.grund] ?? "Nicht verbunden"
    : einstellungen.nutzer ? "Verbindet mit der Fritz!Box" : "Noch nicht eingerichtet";
  for (const b of document.querySelectorAll("[data-ansicht]")) {
    b.setAttribute("aria-selected", b.dataset.ansicht === ansicht);
    if (b.dataset.ansicht === "verlauf") {
      b.replaceChildren("Anrufliste", ...(stand.verpasst ? [el("span", { className: "zahl" }, stand.verpasst)] : []));
    }
  }
}

document.querySelector(".reiter").addEventListener("click", e => {
  const ziel = e.target.closest("[data-ansicht]")?.dataset.ansicht;
  if (ziel) wechseln(ziel);
});

function wechseln(ziel) {
  ansicht = ziel;
  kopfZeichnen();
  zeichnen(true);
}

function eingabeGeaendert() {
  auswahl = 0;
  if (ansicht !== "kontakte") wechseln("kontakte");
  else zeichnen(true);
}
$("eingabe").addEventListener("input", eingabeGeaendert);

$("eingabe").addEventListener("keydown", e => {
  if (e.key === "Escape") {
    e.target.value = "";
    eingabeGeaendert();
  }
  const schritt = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (!schritt || ansicht !== "kontakte") return;
  e.preventDefault();
  const knoepfe = wahlknoepfe();
  auswahl = Math.max(0, Math.min(knoepfe.length - 1, auswahl + schritt));
  auswahlZeigen();
  knoepfe[auswahl]?.scrollIntoView({ block: "nearest" });
});

$("waehlen").addEventListener("submit", e => {
  e.preventDefault();
  const text = $("eingabe").value.trim();
  if (istNummer(text) && auswahl === 0) waehlen(text);
  else if (text) wahlknoepfe()[auswahl]?.click();
});

const wahlknoepfe = () => [...$("ansicht").querySelectorAll(".nummern button")];

function auswahlZeigen() {
  const text = $("eingabe").value.trim();
  // Eine getippte Nummer wird selbst gewählt, erst Pfeil nach unten nimmt einen Treffer.
  const nummer = istNummer(text);
  wahlknoepfe().forEach((b, i) => b.classList.toggle("gewaehlt", !!text && i === auswahl && !(nummer && !auswahl)));
  $("anrufen").disabled = !text || !(nummer || wahlknoepfe().length);
}

// ---- Ansichten ------------------------------------------------------------

function zeichnen(nachOben = false) {
  if (!stand) return;
  const ziel = $("ansicht");
  const hoehe = nachOben ? 0 : ziel.scrollTop;
  const teile = { kontakte: kontakteZeichnen, verlauf: verlaufZeichnen, einstellungen: einstellungenZeichnen }[ansicht]();
  ziel.replaceChildren(...(stand.helfer === "fehlt" ? [helferFehlt()] : []), ...teile);
  ziel.scrollTop = hoehe;
  auswahlZeigen();
}

const helferFehlt = () => el("div", { className: "hinweis meldung" },
  el("strong", {}, "Das Hilfsprogramm fehlt oder startet nicht."),
  el("p", {}, "Führen Sie im Projektordner installieren.ps1 aus, dann verbinden Sie neu."),
  el("button", { type: "button", onclick: () => sagen("helfer") }, "Neu verbinden"));

/** Zeigt erst einen Teil und lädt beim Blättern nach, damit große Listen schnell bleiben. */
function stufenweise(eintraege, zeile) {
  const liste = el("ul", { className: "liste" });
  let n = 0;
  const mehr = () => {
    liste.append(...eintraege.slice(n, n + STUFE).map(zeile));
    n += STUFE;
    if (n < eintraege.length) waechter.observe(liste.lastElementChild);
  };
  const waechter = new IntersectionObserver(sicht => {
    if (!sicht.some(s => s.isIntersecting)) return;
    waechter.disconnect();
    mehr();
  }, { root: $("ansicht"), rootMargin: "600px" });
  mehr();
  return liste;
}

const nummernknopf = (n, name) => el("button", { type: "button", title: `${n.nummer} anrufen`, onclick: () => waehlen(n.wahl ?? n.nummer, name) },
  n.art && el("small", {}, n.art), n.nummer);

const leer = (titel, text) => el("p", { className: "leer" }, el("strong", {}, titel), text);

function kontakteZeichnen() {
  const text = $("eingabe").value.trim();
  if (!kontakte.length) {
    return [leer("Keine Kontakte mit Rufnummer", "Tragen Sie im Adressbuch von Thunderbird Rufnummern ein. Sie erscheinen dann hier.")];
  }
  const treffer = suchen(kontakte, text);
  if (!treffer.length) {
    return [istNummer(text)
      ? leer("Nummer nicht im Adressbuch", "Mit der Eingabetaste rufen Sie sie trotzdem an.")
      : leer(`Kein Kontakt zu „${text}“`, "Suchen Sie nach Name, Firma oder Rufnummer.")];
  }
  return [stufenweise(treffer, k => el("li", {},
    el("div", {}, el("div", { className: "name" }, k.name), k.firma && el("div", { className: "neben" }, k.firma)),
    el("div", { className: "nummern" }, k.nummern.filter(n => !n.fax).map(n => nummernknopf(n, k.name)))))];
}

const tagForm = new Intl.DateTimeFormat("de", { weekday: "long", day: "numeric", month: "long" });
const zeitForm = new Intl.DateTimeFormat("de", { hour: "2-digit", minute: "2-digit" });

function verlaufZeichnen() {
  if (stand.verpasst && document.visibilityState === "visible") sagen("gesehen");
  if (!verlauf.length) return [leer("Noch keine Anrufe", "Hier stehen alle Anrufe, die über Thunderbird laufen.")];
  let tag = "";
  const zeile = a => {
    const neu = tagForm.format(a.zeit);
    const lage = a.dauer != null
      ? `${a.eingehend ? "Eingehend" : "Ausgehend"}, ${uhr(a.dauer)}`
      : a.grund === "aufgelegt" ? "Ausgehend, abgebrochen" : ENDE[a.grund] ?? "";
    const li = el("li", { className: a.verpasst ? "verpasst" : "" },
      neu !== tag && el("h3", { style: "grid-column: 1 / -1; margin-left: 0" }, neu),
      el("div", {},
        el("div", { className: "name" }, a.name || a.nummer || "Unbekannte Nummer"),
        el("div", { className: "neben" }, `${zeitForm.format(a.zeit)}, ${lage}`)),
      el("div", { className: "nummern" }, a.nummer && nummernknopf({ nummer: a.nummer }, a.name)));
    tag = neu;
    return li;
  };
  return [
    stufenweise(verlauf, zeile),
    el("div", { className: "fuss" }, el("button", { type: "button", className: "einfach", onclick: () => sagen("verlauf_leeren") }, "Anrufliste leeren"))
  ];
}
document.addEventListener("visibilitychange", () => ansicht === "verlauf" && zeichnen());

// ---- Einstellungen --------------------------------------------------------

function einstellungenZeichnen() {
  const w = stand.einstellungen;
  const feld = (name, titel, hinweis, extra = {}) => el("div", { className: "feld" },
    el("label", { htmlFor: name }, titel), el("input", { id: name, name, value: w[name] ?? "", ...extra }), hinweis && el("small", {}, hinweis));
  const wahl = (name, titel, knopf) => el("div", { className: "feld" },
    el("label", { htmlFor: name }, titel), el("div", { className: "mit-knopf" }, el("select", { id: name, name }), knopf));
  const haken = (name, titel, hinweis) => el("label", { className: "haken" },
    el("input", { type: "checkbox", name, checked: w[name] }), el("span", {}, titel, el("small", {}, hinweis)));
  const formular = el("form", { className: "einstellungen", autocomplete: "off" },
    el("fieldset", {}, el("legend", {}, "Fritz!Box"),
      !w.nutzer && el("ol", { className: "anleitung" },
        el("li", {}, "Öffnen Sie fritz.box und dort Telefonie, Telefoniegeräte, Neues Gerät einrichten."),
        el("li", {}, "Wählen Sie Telefon und dann LAN/WLAN (IP-Telefon)."),
        el("li", {}, "Vergeben Sie einen Benutzernamen und ein Kennwort und tragen Sie beides hier ein.")),
      feld("server", "Adresse", "Meist fritz.box, sonst die IP-Adresse der Box", { required: true }),
      feld("nutzer", "Benutzername", "", { required: true }),
      feld("kennwort", "Kennwort", "Wird in der Windows-Anmeldeinformationsverwaltung gespeichert.",
        { type: "password", value: "", autocomplete: "new-password", placeholder: w.nutzer ? "Gespeichert" : "", required: !w.nutzer }),
      feld("vorwahl", "Eigene Ortsvorwahl", "Ergänzt Kontakte, die ohne Vorwahl gespeichert sind.", { inputMode: "tel", placeholder: "z. B. 030" }),
      feld("land", "Landesvorwahl", "", { inputMode: "numeric", pattern: "[1-9][0-9]{0,2}", required: true })),
    el("fieldset", {}, el("legend", {}, "Ton"),
      wahl("mikrofon", "Mikrofon"),
      wahl("lautsprecher", "Gespräch hören über"),
      wahl("klingel", "Klingeln über", el("button", {
        type: "button", className: "einfach", onclick: () => sagen("probe", { geraet: formular.elements.klingel.value })
      }, "Anhören")),
      haken("klingeln", "Bei Anrufen klingeln", "Das Anruffenster erscheint auch ohne Klingeln."),
      haken("echo", "Echo und Rauschen unterdrücken", "Nötig, wenn Sie ohne Headset sprechen.")),
    el("fieldset", {}, el("legend", {}, "Telefonnummern im Webbrowser"),
      el("p", { id: "standard" }),
      el("div", {}, el("button", { type: "button", className: "einfach", onclick: () => sagen("standard_waehlen") }, "Standard-App in Windows wählen"))),
    el("div", { className: "knoepfe" },
      el("button", { className: "wichtig" }, "Speichern"),
      w.nutzer && el("button", { type: "button", className: "einfach", onclick: () => { sagen("trennen"); setTimeout(() => zeichnen(true), 200); } }, "Konto entfernen")));
  formular.addEventListener("submit", e => {
    e.preventDefault();
    const d = new FormData(formular);
    const werte = Object.fromEntries(["server", "nutzer", "vorwahl", "land", "mikrofon", "lautsprecher", "klingel"]
      .map(n => [n, (d.get(n) ?? w[n]).trim()]));
    sagen("einstellen", { werte: { ...werte, klingeln: d.has("klingeln"), echo: d.has("echo") }, kennwort: d.get("kennwort") });
    formular.elements.kennwort.value = "";
    formular.elements.kennwort.placeholder = "Gespeichert";
    formular.elements.kennwort.required = false;
    melden("Einstellungen gespeichert.");
  });
  sagen("geraete");
  sagen("standard");
  queueMicrotask(() => { geraeteFuellen(); standardZeigen(); });
  return [formular];
}

function standardZeigen() {
  const p = $("standard");
  if (p) p.textContent = standard
    ? "Ein Klick auf eine Telefonnummer im Webbrowser öffnet dieses Telefon. Gewählt wird erst, wenn Sie zustimmen."
    : "Zurzeit öffnet Windows Telefonnummern mit einem anderen Programm. Wählen Sie dort bei TEL „Telefon für Thunderbird“ aus.";
}
// Nach der Rückkehr aus den Windows-Einstellungen kann die Wahl anders sein.
addEventListener("focus", () => ansicht === "einstellungen" && sagen("standard"));

function geraeteFuellen() {
  for (const name of ["mikrofon", "lautsprecher", "klingel"]) {
    const s = $(name);
    if (!s) return;
    const wert = s.value || stand.einstellungen[name];
    const liste = geraete?.[name === "mikrofon" ? "ein" : "aus"] ?? [];
    s.replaceChildren(el("option", { value: "" }, "Standard von Windows"), ...liste.map(g => el("option", { value: g.id }, g.name)));
    if (wert && !liste.some(g => g.id === wert)) s.append(el("option", { value: wert }, "Nicht angeschlossenes Gerät"));
    s.value = wert;
  }
}
