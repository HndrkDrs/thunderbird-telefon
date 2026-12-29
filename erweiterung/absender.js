import { el, symbol } from "./gemeinsam.js";

const a = await messenger.runtime.sendMessage({ typ: "absender" });
const nummern = a?.kontakt?.nummern.filter(n => !n.fax) ?? [];
if (!nummern.length) {
  document.body.append(
    el("h1", {}, "Keine Rufnummer bekannt"),
    el("p", {}, a ? `Tragen Sie zu ${a.mail} im Adressbuch eine Rufnummer ein.` : "Öffnen Sie zuerst eine einzelne Nachricht."));
} else {
  document.body.append(
    el("h1", {}, a.kontakt.name),
    ...nummern.map(n => el("button", {
      type: "button",
      onclick: async () => {
        await messenger.runtime.sendMessage({ typ: "tel", nummer: n.nummer });
        window.close();
      }
    }, symbol("hoerer"), n.nummer, n.art && el("small", {}, n.art))));
  document.querySelector("button").focus();
}
