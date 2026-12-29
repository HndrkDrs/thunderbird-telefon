// Rufnummern vergleichen und wählbar machen.

export const STANDARD_ORT = { land: "49", vorwahl: "" };

/** Kurze Nummern wie 110, 112 oder 116117 haben nie eine Vorwahl. */
const istKurzwahl = z => z.length < 5 || /^11[068]\d*$/.test(z) || /^115$/.test(z);

/** Einheitliche Form zum Vergleichen: +4930123456, oder unverändert bei internen Nummern. */
export function kanonisch(text, ort = STANDARD_ORT) {
  let s = String(text ?? "").trim().replace(/^(tel|callto|sip):/i, "").split(/[;,]|ext\.?|@/i)[0];
  // +49 (0)30 … : Die eingeklammerte Null entfällt.
  if (/^\s*(\+|00)/.test(s)) s = s.replace(/\(\s*0\s*\)/, "");
  const plus = /^\s*\(?\+/.test(s);
  const z = s.replace(/[^\d*#]/g, "");
  if (!z) return "";
  if (/[*#]/.test(z)) return z;
  if (plus) return "+" + z;
  if (z.startsWith("00")) return "+" + z.slice(2);
  if (z.startsWith("0")) return "+" + ort.land + z.slice(1);
  const vorwahl = (ort.vorwahl ?? "").replace(/\D/g, "").replace(/^0/, "");
  if (vorwahl && !istKurzwahl(z)) return "+" + ort.land + vorwahl + z;
  return z;
}

/** Was die Fritz!Box wählen soll: im Inland mit 0, ins Ausland mit 00. */
export function waehlbar(text, ort = STANDARD_ORT) {
  const k = kanonisch(text, ort);
  if (!k.startsWith("+")) return k;
  return k.startsWith("+" + ort.land) ? "0" + k.slice(1 + ort.land.length) : "00" + k.slice(1);
}

/** Sieht der Text als Ganzes nach einer Rufnummer aus? */
export function istNummer(text) {
  const s = String(text ?? "").trim().replace(/^tel:/i, "");
  return s.length <= 40 && /^[+(*#\d][\d\s()/.\-–*#]*$/.test(s) && s.replace(/\D/g, "").length >= 2;
}

/** Ist Fassung a älter als b? */
export function aelter(a, b) {
  const [x, y] = [a, b].map(v => String(v ?? "").split(".").map(Number));
  for (let i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) < (y[i] || 0);
  return false;
}

/** Die Nummer aus einem tel:- oder callto:-Link. */
export function ausLink(link) {
  let s = String(link ?? "");
  try {
    s = decodeURIComponent(s);
  } catch { /* enthält ein einzelnes Prozentzeichen */ }
  return s.replace(/^(tel|callto):(\/\/)?/i, "").split(/[;?]/)[0];
}
