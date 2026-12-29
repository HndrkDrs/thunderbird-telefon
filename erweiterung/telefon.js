import { Tafel, Tonwahl, el, endeText, fehlerText, geraeteZeigen, symbol, t, tastenfeld, uhr, verbinden } from "./gemeinsam.js";
import { suchen } from "./kontakte.js";
import { istNummer } from "./nummern.js";

const $ = id => document.getElementById(id);
const STUFE = 100;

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
    tonwahl.zeigen(stand.ruf, stand.einstellungen);
    if (erster || ansicht !== "einstellungen") zeichnen(erster);
  },
  kontakte(m) { kontakte = m.liste; if (ansicht === "kontakte") zeichnen(); },
  verlauf(m) { verlauf = m.verlauf; if (ansicht === "verlauf") zeichnen(); },
  geraete(m) { geraete = tonwahl.geraete = m; if (ansicht === "einstellungen") geraeteFuellen(); },
  standard(m) { standard = m.ist; if (ansicht === "einstellungen") standardZeigen(); },
  fehler(m) { melden(fehlerText(m)); },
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
// Sind die Einstellungen offen, zeigen sie dieselbe Wahl. Sonst stellte Speichern sie zurück.
const tonwahl = new Tonwahl(sagen, (name, wert) => {
  meldung.hidden = true;
  if ($(name)) $(name).value = wert;
});
const meldung = el("p", { className: "hinweis", role: "alert", hidden: true });
const feld = tastenfeld(z => {
  if (stand?.ruf?.zustand === "verbunden") return sagen("ziffer", { ziffer: z });
  const e = $("eingabe");
  e.setRangeText(z, e.selectionStart, e.selectionEnd, "end");
  e.focus();
  e.dispatchEvent(new Event("input"));
});
$("seite").append(tafel.element, meldung, tonwahl.element, feld);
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
  if (stand.konto.zustand !== "angemeldet") return melden(t("fehler_nicht_angemeldet"));
  if (stand.ruf) return melden(t("fehler_besetzt"));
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
    helfer === "fehlt" ? t("helfer_fehlt")
    : konto.zustand === "angemeldet" ? t("konto_angemeldet")
    : konto.zustand === "fehler" ? t("konto_" + konto.grund) || t("konto_sonst")
    : t(einstellungen.nutzer ? "konto_verbindet" : "konto_fehlt");
  for (const b of document.querySelectorAll("[data-ansicht]")) {
    b.setAttribute("aria-selected", b.dataset.ansicht === ansicht);
    if (b.dataset.ansicht === "verlauf") {
      b.replaceChildren(t("reiter_verlauf"), ...(stand.verpasst ? [el("span", { className: "zahl" }, stand.verpasst)] : []));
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
  el("strong", {}, t("helfer_fehlt_titel")),
  el("p", {}, t("helfer_fehlt_text")),
  el("button", { type: "button", onclick: () => sagen("helfer") }, t("neu_verbinden")));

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

const nummernknopf = (n, name) => el("button", { type: "button", title: t("nummer_anrufen", n.nummer), onclick: () => waehlen(n.wahl ?? n.nummer, name) },
  n.art && el("small", {}, t("art_" + n.art)), n.nummer);

const leer = (titel, text) => el("p", { className: "leer" }, el("strong", {}, titel), text);

function kontakteZeichnen() {
  const text = $("eingabe").value.trim();
  if (!kontakte.length) {
    return [leer(t("keine_kontakte"), t("keine_kontakte_text"))];
  }
  const treffer = suchen(kontakte, text);
  if (!treffer.length) {
    return [istNummer(text)
      ? leer(t("nicht_im_adressbuch"), t("nicht_im_adressbuch_text"))
      : leer(t("kein_treffer", text), t("kein_treffer_text"))];
  }
  return [stufenweise(treffer, k => el("li", {},
    el("div", {}, el("div", { className: "name" }, k.name), k.firma && el("div", { className: "neben" }, k.firma)),
    el("div", { className: "nummern" }, k.nummern.filter(n => !n.fax).map(n => nummernknopf(n, k.name)))))];
}

// Etwa en-GB statt en, damit die Uhrzeit zum Land passt. Ohne passende Texte zählt deren Sprache.
const oberflaeche = messenger.i18n.getUILanguage();
const region = oberflaeche.split("-")[0] === t("sprache") ? oberflaeche : t("sprache");
const tagForm = new Intl.DateTimeFormat(region, { weekday: "long", day: "numeric", month: "long" });
const zeitForm = new Intl.DateTimeFormat(region, { timeStyle: "short" });

function verlaufZeichnen() {
  if (stand.verpasst && document.visibilityState === "visible") sagen("gesehen");
  if (!verlauf.length) return [leer(t("keine_anrufe"), t("keine_anrufe_text"))];
  let tag = "";
  const zeile = a => {
    const neu = tagForm.format(a.zeit);
    const lage = a.dauer != null
      ? t(a.eingehend ? "eingehend" : "ausgehend", uhr(a.dauer))
      : a.grund === "aufgelegt" ? t("ausgehend_abgebrochen") : endeText(a.grund);
    const li = el("li", { className: a.verpasst ? "verpasst" : "" },
      neu !== tag && el("h3", { style: "grid-column: 1 / -1; margin-left: 0" }, neu),
      el("div", {},
        el("div", { className: "name" }, a.name || a.nummer || t("unbekannte_nummer")),
        el("div", { className: "neben" }, `${zeitForm.format(a.zeit)}, ${lage}`)),
      el("div", { className: "nummern" }, a.nummer && nummernknopf({ nummer: a.nummer }, a.name)));
    tag = neu;
    return li;
  };
  return [
    stufenweise(verlauf, zeile),
    el("div", { className: "fuss" }, el("button", { type: "button", className: "einfach", onclick: () => sagen("verlauf_leeren") }, t("verlauf_leeren")))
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
        el("li", {}, t("schritt_1")),
        el("li", {}, t("schritt_2")),
        el("li", {}, t("schritt_3"))),
      feld("server", t("server"), t("server_hinweis"), { required: true }),
      feld("nutzer", t("nutzer"), "", { required: true }),
      feld("kennwort", t("kennwort"), t("kennwort_hinweis"),
        { type: "password", value: "", autocomplete: "new-password", placeholder: w.nutzer ? t("kennwort_da") : "", required: !w.nutzer }),
      feld("vorwahl", t("vorwahl"), t("vorwahl_hinweis"), { inputMode: "tel", placeholder: t("vorwahl_beispiel") }),
      feld("land", t("land"), "", { inputMode: "numeric", pattern: "[1-9][0-9]{0,2}", required: true })),
    el("fieldset", {}, el("legend", {}, t("ton")),
      wahl("mikrofon", t("mikrofon")),
      wahl("lautsprecher", t("lautsprecher")),
      wahl("klingel", t("klingel"), el("button", {
        type: "button", className: "einfach", onclick: () => sagen("probe", { geraet: formular.elements.klingel.value })
      }, t("anhoeren"))),
      haken("klingeln", t("klingeln"), t("klingeln_hinweis")),
      haken("echo", t("echo"), t("echo_hinweis"))),
    el("fieldset", {}, el("legend", {}, t("browser")),
      el("p", { id: "standard" }),
      el("div", {}, el("button", { type: "button", className: "einfach", onclick: () => sagen("standard_waehlen") }, t("browser_waehlen")))),
    el("fieldset", {}, el("legend", {}, t("adresszeile")),
      el("p", {}, t("adresszeile_text")),
      el("div", {}, el("button", { type: "button", className: "einfach", onclick: () => messenger.windows.openDefaultBrowser(t("adresszeile_adresse")) }, t("adresszeile_lesen")))),
    el("fieldset", {}, el("legend", {}, t("datenschutz")),
      el("p", {}, t("datenschutz_text")),
      el("div", {}, el("button", { type: "button", className: "einfach", onclick: () => messenger.windows.openDefaultBrowser(t("datenschutz_adresse")) }, t("datenschutz_lesen")))),
    el("div", { className: "knoepfe" },
      el("button", { className: "wichtig" }, t("speichern")),
      w.nutzer && el("button", { type: "button", className: "einfach", onclick: () => { sagen("trennen"); setTimeout(() => zeichnen(true), 200); } }, t("konto_entfernen"))));
  formular.addEventListener("submit", e => {
    e.preventDefault();
    const d = new FormData(formular);
    const werte = Object.fromEntries(["server", "nutzer", "vorwahl", "land", "mikrofon", "lautsprecher", "klingel"]
      .map(n => [n, (d.get(n) ?? w[n]).trim()]));
    sagen("einstellen", { werte: { ...werte, klingeln: d.has("klingeln"), echo: d.has("echo") }, kennwort: d.get("kennwort") });
    formular.elements.kennwort.value = "";
    formular.elements.kennwort.placeholder = t("kennwort_da");
    formular.elements.kennwort.required = false;
    melden(t("gespeichert"));
  });
  sagen("geraete");
  sagen("standard");
  queueMicrotask(() => { geraeteFuellen(); standardZeigen(); });
  return [formular];
}

function standardZeigen() {
  const p = $("standard");
  if (p) p.textContent = standard
    ? t("browser_ja")
    : t("browser_nein");
}
// Nach der Rückkehr aus den Windows-Einstellungen kann die Wahl anders sein.
addEventListener("focus", () => ansicht === "einstellungen" && sagen("standard"));

function geraeteFuellen() {
  for (const name of ["mikrofon", "lautsprecher", "klingel"]) {
    const s = $(name);
    if (!s) return;
    const wert = s.value || stand.einstellungen[name];
    geraeteZeigen(s, geraete?.[name === "mikrofon" ? "ein" : "aus"] ?? [], wert);
  }
}
