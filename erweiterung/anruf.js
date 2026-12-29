import { Tafel, Tonwahl, el, fehlerText, t, tastenfeld, verbinden } from "./gemeinsam.js";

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
      tonwahl.zeigen(ruf, stand.einstellungen);
      wachsen();
      document.title = ruf?.name || ruf?.nummer || vorschlag?.nummer || t("anruf");
      if (!vorher && vorschlag) tafel.element.querySelector(".annehmen")?.focus();
    } else if (!zu) {
      schliessen(vorher ? 2500 : 0);
    }
  },
  ende(m) {
    tafel.zeigen(m.ruf, null);
    feld.hidden = true;
    tonwahl.zeigen(null);
    schliessen(2500);
  },
  geraete(m) { tonwahl.geraete = m; },
  fehler(m) {
    meldung.textContent = fehlerText(m);
    meldung.hidden = false;
    wachsen();
    if (!stand?.ruf) tafel.zeigen(null, stand?.vorschlag);
  }
});

function schliessen(ms) {
  clearTimeout(zu);
  zu = setTimeout(async () => messenger.windows.remove((await messenger.windows.getCurrent()).id), ms);
}

/** Im Gespräch kommen Tasten und Tongeräte dazu. Das Fenster wächst nach oben, damit alles zu sehen ist. */
async function wachsen() {
  const fehlt = document.documentElement.scrollHeight - innerHeight;
  if (fehlt <= 0) return;
  const { id, top, height } = await messenger.windows.getCurrent();
  const neu = Math.min(height + fehlt, screen.availHeight);
  await messenger.windows.update(id, { height: neu, top: Math.max(screen.availTop, top - (neu - height)) });
}

const tafel = new Tafel(sagen);
const tonwahl = new Tonwahl(sagen, () => meldung.hidden = true);
const meldung = el("p", { className: "hinweis", role: "alert", hidden: true });
const feld = tastenfeld(z => sagen("ziffer", { ziffer: z }));
feld.hidden = true;
document.body.append(tafel.element, meldung, tonwahl.element, feld);

addEventListener("keydown", e => {
  if (stand?.ruf?.zustand === "verbunden" && /^[\d*#]$/.test(e.key)) {
    e.preventDefault(); // Sonst sucht eine Geräteauswahl nach der Ziffer und schaltet um.
    sagen("ziffer", { ziffer: e.key });
  } else if (e.key === "Escape" && stand?.vorschlag) {
    schliessen(0);
  }
});
