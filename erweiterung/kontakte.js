// Adressbuch von Thunderbird als durchsuchbare Liste mit Rufnummern.

import { kanonisch, waehlbar } from "./nummern.js";
import { lesen } from "./vcard.js";

export const vereinfacht = s =>
  s.toLowerCase().normalize("NFD").replace(/\p{M}/gu, "").replace(/ß/g, "ss");

const vergleich = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

/** Baut Liste und Verzeichnisse aus Thunderbird-Kontakten. */
export function aufbauen(knoten, ort) {
  const liste = [];
  const nachNummer = new Map();
  const nachMail = new Map();
  const bekannt = new Map();
  for (const { id, vCard } of knoten) {
    const k = lesen(vCard ?? "");
    for (const n of k.nummern) n.wahl = waehlbar(n.nummer, ort);
    // Derselbe Mensch steht oft in mehreren Adressbüchern.
    const schluessel = k.name + "|" + k.nummern.map(n => n.wahl).sort().join();
    const vorhanden = bekannt.get(schluessel);
    if (vorhanden) {
      for (const m of k.mails) if (!nachMail.has(m)) nachMail.set(m, vorhanden);
      continue;
    }
    const eintrag = {
      id, name: k.name, firma: k.firma === k.name ? "" : k.firma, nummern: k.nummern,
      suche: vereinfacht(`${k.name} ${k.firma}`)
    };
    bekannt.set(schluessel, eintrag);
    for (const m of k.mails) if (!nachMail.has(m)) nachMail.set(m, eintrag);
    if (!k.nummern.length) continue;
    liste.push(eintrag);
    for (const n of k.nummern) {
      const c = kanonisch(n.nummer, ort);
      if (c && !nachNummer.has(c)) nachNummer.set(c, eintrag);
    }
  }
  liste.sort((a, b) => vergleich.compare(a.name, b.name));
  return { liste, nachNummer, nachMail };
}

/** Alle Suchwörter müssen vorkommen. Ziffern suchen auch in den Nummern. */
export function suchen(liste, eingabe) {
  const text = vereinfacht(eingabe.trim());
  if (!text) return liste;
  const ziffern = text.replace(/^\+/, "00").replace(/\D/g, "");
  const nurNummer = /^[\d\s()+/.*#-]+$/.test(text);
  const worte = text.split(/\s+/);
  return liste.filter(k =>
    nurNummer
      ? ziffern && k.nummern.some(n => n.wahl.includes(ziffern) || n.nummer.replace(/^\+/, "00").replace(/\D/g, "").includes(ziffern))
      : worte.every(w => k.suche.includes(w)));
}
