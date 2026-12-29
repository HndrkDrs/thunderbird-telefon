// Sammelt die Lizenztexte aller Rust-Bibliotheken im Hilfsprogramm.
//   node werkzeuge/lizenzen.mjs <Zieldatei>
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const cargo = join(resolve(import.meta.dirname, ".."), "helfer", "Cargo.toml");
const { packages } = JSON.parse(execFileSync("cargo", ["metadata", "--format-version", "1", "--locked",
  "--filter-platform", "x86_64-pc-windows-msvc", "--manifest-path", cargo], { maxBuffer: 1 << 28 }));

const MIT = readFileSync(join(import.meta.dirname, "..", "LICENSE"), "utf8").split("\n").slice(4).join("\n").trim();
const texte = new Map();
for (const p of packages.filter(p => p.source)) {
  const ordner = dirname(p.manifest_path);
  const dateien = readdirSync(ordner).filter(d => /^(licen[cs]e|copying|unlicense|notice|patent)/i.test(d) && statSync(join(ordner, d)).isFile());
  const gefunden = dateien.map(d => readFileSync(join(ordner, d), "utf8").replaceAll("\r\n", "\n").trim());
  if (!gefunden.length) {
    if (!/MIT/.test(p.license ?? "")) throw new Error(`Kein Lizenztext für ${p.name}`);
    gefunden.push(`MIT License\n\nCopyright (c) ${p.authors.join(", ") || `the ${p.name} authors`}\n\n${MIT}`);
  }
  const wer = `${p.name} ${p.version} (${p.license})${p.repository ? ` ${p.repository}` : ""}`;
  for (const t of gefunden) texte.set(t, [...texte.get(t) ?? [], wer]);
}
writeFileSync(process.argv[2], [
  "Das Hilfsprogramm enthält die folgenden Bibliotheken und Teile der Rust-Standardbibliothek\n(MIT oder Apache-2.0, https://github.com/rust-lang/rust).\nVielen Dank an alle, die daran mitgearbeitet haben.",
  ...[...texte].map(([t, wer]) => `${wer.join("\n")}\n\n${t}`)
].join(`\n\n${"=".repeat(78)}\n\n`) + "\n");
