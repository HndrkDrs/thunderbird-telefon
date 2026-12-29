// Bausteine, die alle Seiten der Erweiterung benutzen.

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

export const ENDE = {
  aufgelegt: "Aufgelegt", besetzt: "Besetzt", abgelehnt: "Abgelehnt", verpasst: "Verpasst",
  woanders: "An einem anderen Telefon angenommen", keine_antwort: "Niemand geht ran",
  falsche_nummer: "Diese Nummer gibt es nicht", nicht_erreichbar: "Fritz!Box antwortet nicht",
  nicht_erlaubt: "Die Fritz!Box erlaubt diesen Anruf nicht", codec: "Keine passende Sprachübertragung",
  anderes_gespraech: "Verpasst, Sie haben gerade telefoniert", helfer: "Das Hilfsprogramm wurde beendet",
  fehler: "Verbindung nicht möglich"
};

export const FEHLER = {
  nicht_angemeldet: "Nicht mit der Fritz!Box verbunden. Prüfen Sie das Konto in den Einstellungen.",
  besetzt: "Es läuft schon ein Gespräch.",
  nummer: "Das ist keine Rufnummer.",
  halten: "Die Fritz!Box hat das Halten abgelehnt.",
  mikrofon: "Kein Mikrofon gefunden. Die Gegenseite hört Sie nicht.",
  lautsprecher: "Kein Lautsprecher gefunden.",
  netz: "Das Netzwerk ist nicht verfügbar."
};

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
  return el("div", { className: "tastenfeld", role: "group", "aria-label": "Zifferntasten" },
    TASTEN.map(([z, b]) => el("button", { type: "button", "data-ziffer": z, onclick: () => gedrueckt(z) },
      el("span", {}, z), b && el("small", { "aria-hidden": "true" }, b))));
}

/** Die gelbe Gesprächstafel, im Telefon wie im Anruffenster dieselbe. */
export class Tafel {
  #sagen; #wurzel; #uhr; #schluessel = "";
  constructor(sagen) {
    this.#sagen = sagen;
    this.#wurzel = el("section", { className: "tafel", hidden: true, "aria-live": "polite", "aria-label": "Gespräch" });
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
      el("h2", {}, wer.name || wer.nummer || "Unbekannte Nummer"),
      el("p", { className: "nummer" }, [wer.firma, wer.name && wer.nummer].filter(Boolean).join(", ") || "\u00a0")
    ];
  }

  #knopf(id, klasse, bild, text, aktion, an) {
    return el("button", { type: "button", className: klasse, "data-id": id, "aria-pressed": an ?? null, onclick: aktion },
      symbol(bild, id === "auflegen" ? "liegend" : ""), el("span", {}, text));
  }

  #ruf(ruf) {
    const s = this.#sagen;
    if (ruf.zustand === "beendet") return this.#kopf(ruf, ENDE[ruf.grund] ?? "Beendet");
    if (ruf.zustand !== "verbunden") {
      const lage = ruf.eingehend ? "Ruft an" : ruf.zustand === "klingelt" ? "Es klingelt" : "Wird gewählt";
      return [
        ...this.#kopf(ruf, lage),
        el("div", { className: "gross" },
          ruf.eingehend && this.#knopf("annehmen", "annehmen", "hoerer", "Annehmen", () => s("annehmen")),
          this.#knopf("auflegen", "auflegen", "hoerer", ruf.eingehend ? "Ablehnen" : "Auflegen", () => s("auflegen")))
      ];
    }
    const zeit = el("span", { className: "uhr" });
    this.#uhr = { zeit, seit: ruf.seit };
    zeit.textContent = uhr((Date.now() - ruf.seit) / 1000);
    const lage = el("span", {}, ruf.gehalten ? "Gehalten " : "Verbunden ", zeit, ruf.hd && el("abbr", { title: "Hohe Sprachqualität" }, "HD"));
    return [
      ...this.#kopf(ruf, lage),
      el("div", { className: "klein" },
        this.#knopf("stumm", "", "mikro", ruf.stumm ? "Ton an" : "Stumm", () => s("stumm", { an: !ruf.stumm }), ruf.stumm),
        this.#knopf("halten", "", "pause", ruf.gehalten ? "Weiter" : "Halten", () => s("halten", { an: !ruf.gehalten }), ruf.gehalten)),
      el("div", { className: "gross" }, this.#knopf("auflegen", "auflegen", "hoerer", "Auflegen", () => s("auflegen")))
    ];
  }

  #vorschlag(v) {
    const code = /[*#]/.test(v.nummer);
    return [
      ...this.#kopf(v, "Diese Nummer anrufen?"),
      code && el("p", { className: "warnung" }, "Das ist ein Steuercode. Er kann Einstellungen der Fritz!Box ändern, etwa eine Rufumleitung."),
      el("div", { className: "gross" },
        this.#knopf("annehmen", "annehmen", "hoerer", "Anrufen", () => this.#sagen("waehlen", { nummer: v.nummer, name: v.name })))
    ].filter(Boolean);
  }
}
