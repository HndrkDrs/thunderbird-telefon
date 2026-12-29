// Bausteine, die alle Seiten der Erweiterung benutzen.

/** Text aus _locales in der Sprache des Mailprogramms. Unbekannte Schlüssel ergeben "". */
export const t = (schluessel, ...werte) => messenger.i18n.getMessage(schluessel, werte.map(String));

document.documentElement.lang = t("sprache");
for (const e of document.querySelectorAll("[data-text]")) e.append(t(e.dataset.text));
for (const e of document.querySelectorAll("[data-platzhalter]")) e.placeholder = e.ariaLabel = t(e.dataset.platzhalter);

const PFADE = {
  hoerer: "M6.6 10.8a15.1 15.1 0 0 0 6.6 6.6l2.2-2.2a1 1 0 0 1 1-.25 11.4 11.4 0 0 0 3.6.57 1 1 0 0 1 1 1V20a1 1 0 0 1-1 1A17 17 0 0 1 3 4a1 1 0 0 1 1-1h3.5a1 1 0 0 1 1 1c0 1.25.2 2.45.57 3.57a1 1 0 0 1-.25 1.02z",
  mikro: "M12 15a3.5 3.5 0 0 0 3.5-3.5v-5a3.5 3.5 0 0 0-7 0v5A3.5 3.5 0 0 0 12 15zm6-3.5a6 6 0 0 1-12 0H4a8 8 0 0 0 7 7.93V22h2v-2.57a8 8 0 0 0 7-7.93z",
  pause: "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z",
  tasten: "M5 4h3v3H5zm5.5 0h3v3h-3zM16 4h3v3h-3zM5 10h3v3H5zm5.5 0h3v3h-3zM16 10h3v3h-3zM10.5 16h3v3h-3z"
};

/** Baut ein Element. Text wird nie als HTML gelesen. */
export function el(name, eigenschaften = {}, ...kinder) {
  const e = document.createElement(name);
  for (const [k, w] of Object.entries(eigenschaften)) {
    if (k.startsWith("on")) e.addEventListener(k.slice(2), w);
    else if (k in e && !k.includes("-")) e[k] = w;
    else if (w !== false && w != null) e.setAttribute(k, w);
  }
  e.append(...kinder.flat().filter(k => k != null && k !== false));
  return e;
}

export function symbol(name, klasse = "") {
  const NS = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  if (klasse) svg.setAttribute("class", klasse);
  const p = document.createElementNS(NS, "path");
  p.setAttribute("d", PFADE[name]);
  svg.append(p);
  return svg;
}

export const uhr = s => {
  s = Math.max(0, Math.floor(s));
  const zwei = n => String(n).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${zwei(Math.floor(s / 60) % 60)}:${zwei(s % 60)}`
    : `${Math.floor(s / 60)}:${zwei(s % 60)}`;
};

export const endeText = grund => t("ende_" + grund) || t("ende_sonst");
export const fehlerText = m => t("fehler_" + m.grund) || m.einzelheit;

/** Hält die Verbindung zum Hintergrund und verteilt dessen Meldungen. */
export function verbinden(zuhoerer) {
  let port;
  const start = () => {
    port = messenger.runtime.connect({ name: "seite" });
    port.onMessage.addListener(m => zuhoerer[m.typ]?.(m));
    port.onDisconnect.addListener(() => setTimeout(start, 500));
  };
  start();
  return (typ, werte = {}) => port.postMessage({ typ, ...werte });
}

const TASTEN = [
  ["1", ""], ["2", "abc"], ["3", "def"], ["4", "ghi"], ["5", "jkl"], ["6", "mno"],
  ["7", "pqrs"], ["8", "tuv"], ["9", "wxyz"], ["*", ""], ["0", "+"], ["#", ""]
];

export function tastenfeld(gedrueckt) {
  return el("div", { className: "tastenfeld", role: "group", "aria-label": t("zifferntasten") },
    TASTEN.map(([z, b]) => el("button", { type: "button", "data-ziffer": z, onclick: () => gedrueckt(z) },
      el("span", {}, z), b && el("small", { "aria-hidden": "true" }, b))));
}

/** Füllt eine Geräteauswahl. Ein gewähltes, aber abgezogenes Gerät bleibt darin stehen. */
export function geraeteZeigen(auswahl, liste, wert) {
  auswahl.replaceChildren(el("option", { value: "" }, t("geraet_standard")), ...liste.map(g => el("option", { value: g.id }, g.name)));
  if (wert && !liste.some(g => g.id === wert)) auswahl.append(el("option", { value: wert }, t("geraet_fehlt")));
  auswahl.value = wert;
}

/** Mikrofon und Lautsprecher während des Gesprächs. Die Wahl gilt sofort und bleibt gespeichert. */
export class Tonwahl {
  #sagen; #wurzel; #felder; #geraete = { ein: [], aus: [] }; #schluessel = "";
  constructor(sagen, gewechselt = () => {}) {
    this.#sagen = sagen;
    const feld = name => el("select", { "data-geraet": name, onchange: e => {
      sagen("einstellen", { werte: { [name]: e.target.value } });
      gewechselt(name, e.target.value);
    } });
    this.#felder = { mikrofon: feld("mikrofon"), lautsprecher: feld("lautsprecher") };
    // Ein Headset kann mitten im Gespräch dazukommen, deshalb beim Hingehen neu nachsehen.
    const nachsehen = () => sagen("geraete");
    this.#wurzel = el("section", { className: "tonwahl", hidden: true, "aria-label": t("ton"), onpointerenter: nachsehen, onfocusin: nachsehen },
      el("label", {}, el("span", {}, t("mikrofon")), this.#felder.mikrofon),
      el("label", {}, el("span", {}, t("lautsprecher_kurz")), this.#felder.lautsprecher));
  }

  get element() { return this.#wurzel; }

  set geraete(g) {
    this.#geraete = g;
    this.#zeichnen();
  }

  zeigen(ruf, einstellungen) {
    const an = ruf?.zustand === "verbunden";
    if (an && this.#wurzel.hidden) this.#sagen("geraete");
    this.#wurzel.hidden = !an;
    this.#zeichnen(einstellungen);
  }

  #werte = {};
  #zeichnen({ mikrofon, lautsprecher } = this.#werte) {
    this.#werte = { mikrofon, lautsprecher };
    // Nur bei Änderungen, sonst klappt eine geöffnete Liste zu.
    const schluessel = JSON.stringify([this.#geraete.ein, this.#geraete.aus, this.#werte]);
    if (schluessel === this.#schluessel) return;
    this.#schluessel = schluessel;
    geraeteZeigen(this.#felder.mikrofon, this.#geraete.ein, mikrofon ?? "");
    geraeteZeigen(this.#felder.lautsprecher, this.#geraete.aus, lautsprecher ?? "");
  }
}

/** Die gelbe Gesprächstafel, im Telefon wie im Anruffenster dieselbe. */
export class Tafel {
  #sagen; #wurzel; #uhr; #schluessel = "";
  constructor(sagen) {
    this.#sagen = sagen;
    this.#wurzel = el("section", { className: "tafel", hidden: true, "aria-live": "polite", "aria-label": t("gespraech") });
    setInterval(() => {
      if (this.#uhr) this.#uhr.zeit.textContent = uhr((Date.now() - this.#uhr.seit) / 1000);
    }, 500);
  }

  get element() { return this.#wurzel; }

  zeigen(ruf, vorschlag) {
    // Nur neu zeichnen, wenn sich etwas ändert: Sonst verliert der Knopf den Fokus.
    const schluessel = JSON.stringify([ruf, vorschlag]);
    if (schluessel === this.#schluessel) return;
    this.#schluessel = schluessel;
    const fokus = this.#wurzel.contains(document.activeElement) ? document.activeElement.dataset.id : null;
    this.#uhr = null;
    this.#wurzel.hidden = !ruf && !vorschlag;
    this.#wurzel.classList.toggle("klingelt", !!ruf?.eingehend && ruf.zustand === "klingelt");
    this.#wurzel.classList.toggle("beendet", ruf?.zustand === "beendet");
    this.#wurzel.replaceChildren(...(ruf ? this.#ruf(ruf) : vorschlag ? this.#vorschlag(vorschlag) : []));
    if (fokus) this.#wurzel.querySelector(`[data-id="${fokus}"]`)?.focus();
  }

  #kopf(wer, lage) {
    return [
      el("p", { className: "lage" }, lage),
      el("h2", {}, wer.name || wer.nummer || t("unbekannte_nummer")),
      el("p", { className: "nummer" }, [wer.firma, wer.name && wer.nummer].filter(Boolean).join(", ") || "\u00a0")
    ];
  }

  #knopf(id, klasse, bild, text, aktion, an) {
    return el("button", { type: "button", className: klasse, "data-id": id, "aria-pressed": an ?? null, onclick: aktion },
      symbol(bild, id === "auflegen" ? "liegend" : ""), el("span", {}, text));
  }

  #ruf(ruf) {
    const s = this.#sagen;
    if (ruf.zustand === "beendet") return this.#kopf(ruf, endeText(ruf.grund));
    if (ruf.zustand !== "verbunden") {
      const lage = t(ruf.eingehend ? "lage_ruft_an" : ruf.zustand === "klingelt" ? "lage_klingelt" : "lage_waehlt");
      return [
        ...this.#kopf(ruf, lage),
        el("div", { className: "gross" },
          ruf.eingehend && this.#knopf("annehmen", "annehmen", "hoerer", t("annehmen"), () => s("annehmen")),
          this.#knopf("auflegen", "auflegen", "hoerer", t(ruf.eingehend ? "ablehnen" : "auflegen"), () => s("auflegen")))
      ];
    }
    const zeit = el("span", { className: "uhr" });
    this.#uhr = { zeit, seit: ruf.seit };
    zeit.textContent = uhr((Date.now() - ruf.seit) / 1000);
    const lage = el("span", {}, t(ruf.gehalten ? "lage_gehalten" : "lage_verbunden"), " ", zeit, ruf.hd && el("abbr", { title: t("hd") }, "HD"));
    return [
      ...this.#kopf(ruf, lage),
      el("div", { className: "klein" },
        this.#knopf("stumm", "", "mikro", t(ruf.stumm ? "ton_an" : "stumm"), () => s("stumm", { an: !ruf.stumm }), ruf.stumm),
        this.#knopf("halten", "", "pause", t(ruf.gehalten ? "weiter" : "halten"), () => s("halten", { an: !ruf.gehalten }), ruf.gehalten)),
      el("div", { className: "gross" }, this.#knopf("auflegen", "auflegen", "hoerer", t("auflegen"), () => s("auflegen")))
    ];
  }

  #vorschlag(v) {
    const code = /[*#]/.test(v.nummer);
    return [
      ...this.#kopf(v, t("frage_anrufen")),
      code && el("p", { className: "warnung" }, t("steuercode")),
      el("div", { className: "gross" },
        this.#knopf("annehmen", "annehmen", "hoerer", t("anrufen"), () => this.#sagen("waehlen", { nummer: v.nummer, name: v.name })))
    ].filter(Boolean);
  }
}
