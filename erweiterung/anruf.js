import { FEHLER, Tafel, el, tastenfeld, verbinden } from "./gemeinsam.js";

let stand = null;
let zu = null;

const sagen = verbinden({
  stand(m) {
    const vorher = stand;
    stand = m.stand;
    const { ruf, vorschlag } = stand;
    if (ruf || vorschlag) {
      clearTimeout(zu);
      zu = null;
      tafel.zeigen(ruf, vorschlag);
      feld.hidden = ruf?.zustand !== "verbunden";
      document.title = ruf?.name || ruf?.nummer || vorschlag?.nummer || "Anruf";
      if (!vorher && vorschlag) tafel.element.querySelector(".annehmen")?.focus();
    } else if (!zu) {
      schliessen(vorher ? 2500 : 0);
    }
  },
  ende(m) {
    tafel.zeigen(m.ruf, null);
    feld.hidden = true;
    schliessen(2500);
  },
  fehler(m) {
    meldung.textContent = FEHLER[m.grund] ?? m.einzelheit;
    meldung.hidden = false;
    if (!stand?.ruf) tafel.zeigen(null, stand?.vorschlag);
  }
});

function schliessen(ms) {
  clearTimeout(zu);
  zu = setTimeout(async () => messenger.windows.remove((await messenger.windows.getCurrent()).id), ms);
}

const tafel = new Tafel(sagen);
const meldung = el("p", { className: "hinweis", role: "alert", hidden: true });
const feld = tastenfeld(z => sagen("ziffer", { ziffer: z }));
feld.hidden = true;
document.body.append(tafel.element, meldung, feld);

addEventListener("keydown", e => {
  if (stand?.ruf?.zustand === "verbunden" && /^[\d*#]$/.test(e.key)) {
    sagen("ziffer", { ziffer: e.key });
  } else if (e.key === "Escape" && stand?.vorschlag) {
    schliessen(0);
  }
});
