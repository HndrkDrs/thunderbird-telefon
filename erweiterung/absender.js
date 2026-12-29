import { el, symbol, t } from "./gemeinsam.js";

const a = await messenger.runtime.sendMessage({ typ: "absender" });
const nummern = a?.kontakt?.nummern.filter(n => !n.fax) ?? [];
if (!nummern.length) {
  document.body.append(
    el("h1", {}, t("keine_rufnummer")),
    el("p", {}, a ? t("keine_rufnummer_text", a.mail) : t("keine_nachricht")));
} else {
  document.body.append(
    el("h1", {}, a.kontakt.name),
    ...nummern.map(n => el("button", {
      type: "button",
      onclick: async () => {
        await messenger.runtime.sendMessage({ typ: "tel", nummer: n.nummer });
        window.close();
      }
    }, symbol("hoerer"), n.nummer, n.art && el("small", {}, t("art_" + n.art)))));
  document.querySelector("button").focus();
}
