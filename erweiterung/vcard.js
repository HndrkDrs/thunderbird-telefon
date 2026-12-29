// Liest aus einer vCard nur, was das Telefon braucht.

// Die Oberfläche übersetzt sie als art_….
const ARTEN = { cell: "mobil", mobile: "mobil", home: "privat", work: "arbeit", fax: "fax", pager: "pager" };

const klartext = s => s.replace(/\\n/gi, " ").replace(/\\([,;:\\])/g, "$1").trim();

/** Zerlegt „TEL;TYPE=cell:0170“ am ersten Doppelpunkt außerhalb von Anführungszeichen. */
function zerlegen(zeile) {
  let inText = false;
  for (let i = 0; i < zeile.length; i++) {
    if (zeile[i] === '"') inText = !inText;
    else if (zeile[i] === ":" && !inText) return [zeile.slice(0, i), zeile.slice(i + 1)];
  }
  return [zeile, ""];
}

export function lesen(vCard) {
  const k = { name: "", firma: "", nummern: [], mails: [] };
  let ersatz = "";
  for (const zeile of vCard.replace(/\r?\n[ \t]/g, "").split(/\r?\n/)) {
    const feld = /^(?:[\w-]+\.)?(FN|N|ORG|TEL|EMAIL)[;:]/i.exec(zeile)?.[1].toUpperCase();
    if (!feld) continue;
    const [kopf, wert] = zerlegen(zeile);
    if (feld === "FN") k.name ||= klartext(wert);
    else if (feld === "N") {
      const [nach = "", vor = ""] = wert.split(/(?<!\\);/);
      ersatz = klartext(`${vor} ${nach}`);
    } else if (feld === "ORG") k.firma ||= klartext(wert.split(/(?<!\\);/)[0]);
    else if (feld === "EMAIL") k.mails.push(klartext(wert).toLowerCase());
    else {
      const arten = [...kopf.toLowerCase().matchAll(/[a-z]+/g)].map(m => m[0]).filter(a => ARTEN[a]);
      const nummer = klartext(wert).replace(/^tel:/i, "").split(";")[0];
      // Ein privates Fax ist zuerst ein Fax, ein dienstliches Handy zuerst ein Handy.
      const art = ["fax", "cell", "mobile", "pager", "work", "home"].find(a => arten.includes(a));
      if (/\d/.test(nummer)) k.nummern.push({ nummer, art: ARTEN[art] ?? "", fax: art === "fax" });
    }
  }
  k.name ||= ersatz || k.firma || k.mails[0] || "";
  return k;
}
