//! Hilfsprogramm für Thunderbird. Spricht über die Standardein- und -ausgabe
//! das Native-Messaging-Protokoll: vier Byte Länge, dann JSON.
//! Mit einem Telefonlink als Argument gibt es diesen nur weiter.

// Ohne Konsolenfenster, wenn Windows das Programm für einen Link startet
#![windows_subsystem = "windows"]

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::sync::Arc;
use telefon_helfer::telefon::{self, Ereignis};
use telefon_helfer::{erneuern, verknuepfung};

fn eintrag(b: &Value) -> Option<keyring::Entry> {
    let konto = format!("{}@{}", b["nutzer"].as_str()?.trim(), b["server"].as_str()?.trim());
    keyring::Entry::new("Thunderbird Telefon", &konto).map_err(|e| eprintln!("Anmeldeinformationen: {e}")).ok()
}

/// Kennwörter liegen nur in der Windows-Anmeldeinformationsverwaltung.
/// Ein neu eingegebenes wird dort abgelegt, sonst wird das gespeicherte ergänzt.
fn kennwort_ergaenzen(b: &mut Value) -> Result<(), &'static str> {
    let e = eintrag(b).ok_or("tresor")?;
    match b["kennwort"].as_str().filter(|k| !k.is_empty()) {
        Some(neu) => e.set_password(neu).map_err(|e| {
            eprintln!("Kennwort speichern: {e}");
            "tresor"
        }),
        None => {
            b["kennwort"] = json!(e.get_password().map_err(|_| "kennwort_fehlt")?);
            Ok(())
        }
    }
}

fn lesen(ein: &mut impl Read) -> Option<Value> {
    let mut l = [0u8; 4];
    ein.read_exact(&mut l).ok()?;
    let l = u32::from_ne_bytes(l) as usize;
    // Reicht für das neue Hilfsprogramm bei „erneuern“.
    if l > 32 << 20 {
        return None;
    }
    let mut b = vec![0u8; l];
    ein.read_exact(&mut b).ok()?;
    serde_json::from_slice(&b).ok()
}

fn main() {
    if let Some(link) = std::env::args().nth(1).as_deref().and_then(verknuepfung::als_link) {
        return verknuepfung::link_oeffnen(&link);
    }
    let aus: telefon::Ausgabe = Arc::new(|v: Value| {
        let b = v.to_string();
        let mut o = std::io::stdout().lock();
        let _ = o.write_all(&(b.len() as u32).to_ne_bytes()).and_then(|_| o.write_all(b.as_bytes())).and_then(|_| o.flush());
    });
    let (tx, faden) = match telefon::starten(aus.clone()) {
        Ok(t) => t,
        Err(e) => {
            aus(json!({ "typ": "fehler", "grund": "netz", "einzelheit": e.to_string() }));
            return;
        }
    };
    aus(json!({ "typ": "bereit", "version": env!("CARGO_PKG_VERSION") }));
    erneuern::aufraeumen();
    verknuepfung::mailprogramm_merken();
    verknuepfung::zuhoeren(aus.clone());
    let mut ein = std::io::stdin().lock();
    while let Some(mut b) = lesen(&mut ein) {
        match b["typ"].as_str() {
            Some("verbinden") => {
                if let Err(grund) = kennwort_ergaenzen(&mut b) {
                    aus(json!({ "typ": "konto", "zustand": "fehler", "grund": grund }));
                    continue;
                }
            }
            Some("vergessen") => {
                if let Some(e) = eintrag(&b) {
                    let _ = e.delete_credential();
                }
                b = json!({ "typ": "trennen" });
            }
            Some("erneuern") => {
                let r = erneuern::erneuern(b["daten"].as_str().unwrap_or(""));
                aus(json!({ "typ": "erneuert", "ok": r.is_ok(), "einzelheit": r.err() }));
                continue;
            }
            Some("standard") => {
                aus(json!({ "typ": "standard", "ist": verknuepfung::ist_standard() }));
                continue;
            }
            Some("standard_waehlen") => {
                verknuepfung::standard_waehlen();
                continue;
            }
            _ => {}
        }
        if tx.send(Ereignis::Befehl(b)).is_err() {
            break;
        }
    }
    // Thunderbird hat die Verbindung geschlossen: auflegen, abmelden, beenden.
    let _ = tx.send(Ereignis::Ende);
    let _ = faden.join();
}
