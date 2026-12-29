//! Fritz!Box zum Ausprobieren ohne Fritz!Box.
//!
//!     cargo run --example testbox
//!
//! Server `127.0.0.1:5070`, Benutzer `thunderbird`, Kennwort `geheim-1234`.
//! Befehle: `ruf 03012345 Oma`, `abbruch`, `woanders`, `ende`.

#[path = "../tests/box/mod.rs"]
mod testbox;
use telefon_helfer::sdp::Codec;
use testbox::{Auftrag, Testbox};

fn main() {
    let b = Testbox::starten(std::env::args().nth(1).and_then(|p| p.parse().ok()).unwrap_or(5070));
    println!("Testbox auf {}, Benutzer {}, Kennwort {}", b.adresse, testbox::NUTZER, testbox::KENNWORT);
    let p = b.protokoll.clone();
    std::thread::spawn(move || {
        let mut n = 0;
        let mut ton = String::new();
        loop {
            let neu: Vec<_> = p.lock().unwrap()[n..].to_vec();
            n += neu.len();
            for z in neu {
                // Vom Ton nur die Wechsel zwischen laut und still
                if !z.starts_with("TON") || z != std::mem::replace(&mut ton, z.clone()) {
                    println!("  {z}");
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
    for zeile in std::io::stdin().lines().map_while(Result::ok) {
        let mut t = zeile.trim().splitn(3, ' ');
        let a = match t.next() {
            Some("ruf") => Auftrag::Anruf {
                nummer: t.next().unwrap_or("anonymous").into(),
                name: t.next().unwrap_or("").into(),
                codec: Codec::G722,
            },
            Some("abbruch") => Auftrag::Abbruch(false),
            Some("woanders") => Auftrag::Abbruch(true),
            Some("ende") => Auftrag::Auflegen,
            _ => continue,
        };
        b.auftrag.send(a).unwrap();
    }
}
