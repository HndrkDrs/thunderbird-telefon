import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { aelter, ausLink, istNummer, kanonisch, waehlbar } from "../erweiterung/nummern.js";
import { lesen } from "../erweiterung/vcard.js";
import { aufbauen, suchen } from "../erweiterung/kontakte.js";

const berlin = { land: "49", vorwahl: "030" };

test("verschiedene Schreibweisen ergeben dieselbe Nummer", () => {
  for (const s of ["+49 (0)30 / 1234-56", "0049 30 123456", "030 123456", "030/123456", "(030) 12 34 56", "tel:+4930123456", "+49-30-123456", "123456"]) {
    assert.equal(kanonisch(s, berlin), "+4930123456", s);
    assert.equal(waehlbar(s, berlin), "030123456", s);
  }
});

test("Ausland, Notruf und interne Nummern", () => {
  assert.equal(waehlbar("+43 1 234567", berlin), "00431234567");
  for (const s of ["110", "112", "115", "116117", "**620", "**9", "*21*0301#", "50"]) assert.equal(waehlbar(s, berlin), s);
  assert.equal(waehlbar("123456"), "123456", "ohne Ortsvorwahl unverändert");
  assert.equal(waehlbar("abc"), "");
  assert.equal(waehlbar(undefined), "");
});

test("Nummern im Text erkennen", () => {
  for (const s of ["030 123456", "+49 (0)170/123-45", "**620"]) assert.ok(istNummer(s), s);
  for (const s of ["", "Hallo", "am 12.3. um 8", "5", "DE12 3456", "1".repeat(60)]) assert.ok(!istNummer(s), s);
});

const oma = [
  "BEGIN:VCARD", "VERSION:4.0", "FN:Erna Müller\\, geb. Groß", "N:Müller;Erna;;;",
  "ORG:Bäckerei;Filiale", "item1.TEL;TYPE=\"cell,voice\";VALUE=URI:tel:+49-170-123", " 4567",
  "TEL;TYPE=home;TYPE=fax:030 999", "TEL;PREF=1:", "EMAIL;PREF=1:Erna@Example.org", "PHOTO:data:image/png;base64,TEL:123", "END:VCARD"
].join("\r\n");

test("vCard lesen", () => {
  assert.deepEqual(lesen(oma), {
    name: "Erna Müller, geb. Groß", firma: "Bäckerei", mails: ["erna@example.org"],
    nummern: [{ nummer: "+49-170-1234567", art: "mobil", fax: false }, { nummer: "030 999", art: "fax", fax: true }]
  });
  assert.equal(lesen("N:Schmidt;Jo\r\nTEL:1234").name, "Jo Schmidt");
  assert.deepEqual(lesen("").nummern, []);
});

test("suchen, zuordnen, Doppelte zusammenfassen", () => {
  const k = aufbauen([
    { id: "1", vCard: oma }, { id: "2", vCard: oma },
    { id: "3", vCard: "FN:Zoë Ähre\r\nTEL:0301111111" }, { id: "4", vCard: "FN:Ohne Nummer\r\nEMAIL:o@x.de" }
  ], berlin);
  assert.deepEqual(k.liste.map(e => e.id), ["1", "3"]);
  const ids = s => suchen(k.liste, s).map(e => e.id).join();
  assert.equal(ids("muller erna"), "1");
  assert.equal(ids("gross"), "1");
  assert.equal(ids("zoe ah"), "3");
  assert.equal(ids("+49 170 12"), "1");
  assert.equal(ids("0170 12"), "1");
  assert.equal(ids("Bäck"), "1");
  assert.equal(ids(""), "1,3");
  assert.equal(ids("xyz"), "");
  assert.equal(k.nachNummer.get(kanonisch("01701234567", berlin)).id, "1");
  assert.equal(k.nachMail.get("o@x.de").id, "4");
});

test("5000 Kontakte bleiben flott", () => {
  const viele = Array.from({ length: 5000 }, (_, i) => ({ id: String(i), vCard: `FN:Person ${i}\r\nTEL;TYPE=cell:0170${1000000 + i}` }));
  let t = performance.now();
  const k = aufbauen(viele, berlin);
  assert.ok(performance.now() - t < 1000);
  t = performance.now();
  suchen(k.liste, "person 49");
  assert.ok(performance.now() - t < 50);
});

test("Links aus Browser und E-Mail", () => {
  assert.equal(ausLink("tel:+49%2030%20123"), "+49 30 123");
  assert.equal(ausLink("callto://0301234"), "0301234");
  assert.equal(ausLink("tel:%2A%2A21%2A1%23"), "**21*1#");
  assert.equal(ausLink("TEL:0301;ext=5"), "0301");
  assert.equal(ausLink("tel:100%"), "100%");
  assert.equal(ausLink(null), "");
});

test("Texte sind in beiden Sprachen vollständig", () => {
  const ordner = join(import.meta.dirname, "..", "erweiterung");
  const lesen = s => JSON.parse(readFileSync(join(ordner, "_locales", s, "messages.json"), "utf8"));
  const [de, en] = ["de", "en"].map(lesen);
  assert.deepEqual(Object.keys(en), Object.keys(de));
  const luecken = text => (text.match(/\$\d/g) ?? []).sort().join();
  for (const k in de) {
    assert.ok(de[k].message.trim() && en[k].message.trim(), k);
    assert.equal(luecken(en[k].message), luecken(de[k].message), k);
  }
  const quellen = readdirSync(ordner).filter(d => /\.(js|html|json)$/.test(d)).map(d => readFileSync(join(ordner, d), "utf8")).join("\n");
  // Gründe aus dem Hilfsprogramm setzen den Schlüssel erst beim Lauf zusammen.
  const zusammengesetzt = /^(ende|fehler|konto|art)_/;
  const fest = [...quellen.matchAll(/__MSG_(\w+)__|data-(?:text|platzhalter)="(\w+)"|\bt\("(\w+)"(?! \+)/g)].map(m => m[1] ?? m[2] ?? m[3]);
  for (const k of fest) assert.ok(k in de, "fehlt: " + k);
  for (const k in de) assert.ok(zusammengesetzt.test(k) || quellen.includes(`"${k}"`) || fest.includes(k), "unbenutzt: " + k);
  const rust = readFileSync(join(ordner, "..", "helfer", "src", "telefon.rs"), "utf8");
  for (const [, grund] of rust.matchAll(/self\.fehler\("(\w+)"/g)) assert.ok("fehler_" + grund in de, grund);
  for (const [, grund] of rust.matchAll(/(?:kontostand\("fehler", |anmeldung_gescheitert\(|Err\()"(\w+)"/g)) assert.ok("konto_" + grund in de, grund);
  for (const art of ["mobil", "privat", "arbeit", "fax", "pager"]) assert.ok("art_" + art in de, art);
});

test("Fassungen vergleichen", () => {
  for (const [a, b] of [["0.1.0", "0.2.0"], ["0.9.0", "0.10.0"], ["1.2", "1.2.1"], [undefined, "0.1.0"]]) {
    assert.ok(aelter(a, b), `${a} < ${b}`);
    assert.ok(!aelter(b, a), `${b} > ${a}`);
  }
  assert.ok(!aelter("1.0.0", "1.0"));
});
