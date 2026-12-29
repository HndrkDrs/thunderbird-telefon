//! Ganze Gespräche gegen die nachgebaute Box, mit künstlichem Mikrofon.

mod r#box;
use r#box::{Auftrag, KENNWORT, NUTZER, Testbox};
use serde_json::{Value, json};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use telefon_helfer::sdp::Codec;
use telefon_helfer::telefon::{self, Ereignis};

struct Pruefling {
    tx: mpsc::Sender<Ereignis>,
    rx: mpsc::Receiver<Value>,
    faden: Option<std::thread::JoinHandle<()>>,
}

impl Pruefling {
    fn neu() -> Pruefling {
        // Vor dem ersten Thread, der die Variable liest
        unsafe { std::env::set_var("TELEFON_TON", "virtuell") };
        let (a, rx) = mpsc::channel();
        let a = std::sync::Mutex::new(a);
        let (tx, faden) = telefon::starten(Arc::new(move |v| drop(a.lock().unwrap().send(v)))).unwrap();
        Pruefling { tx, rx, faden: Some(faden) }
    }

    fn sagt(&self, v: Value) {
        self.tx.send(Ereignis::Befehl(v)).unwrap();
    }

    fn verbinden(&self, b: &Testbox, kennwort: &str) {
        self.sagt(json!({"typ":"verbinden","server":b.adresse.to_string(),"nutzer":NUTZER,"kennwort":kennwort}));
    }

    /// Wartet auf eine Meldung mit genau diesen Feldern.
    fn meldet(&self, felder: Value) -> Value {
        let mut gesehen = vec![];
        while let Ok(v) = self.rx.recv_timeout(Duration::from_secs(12)) {
            if felder.as_object().unwrap().iter().all(|(k, w)| &v[k] == w) {
                return v;
            }
            gesehen.push(v);
        }
        panic!("{felder} kam nicht, stattdessen {gesehen:#?}");
    }

    fn angemeldet(b: &Testbox) -> Pruefling {
        let p = Pruefling::neu();
        p.verbinden(b, KENNWORT);
        p.meldet(json!({"typ":"konto","zustand":"angemeldet"}));
        p
    }
}

fn anruf(b: &Testbox, codec: Codec) {
    b.auftrag.send(Auftrag::Anruf { nummer: "030123456".into(), name: "Oma".into(), codec }).unwrap();
}

#[test]
fn anmelden_und_sauber_beenden() {
    let b = Testbox::starten(0);
    let mut p = Pruefling::angemeldet(&b);
    p.tx.send(Ereignis::Ende).unwrap();
    p.faden.take().unwrap().join().unwrap();
    assert!(b.wartet_auf("ABGEMELDET"));
}

#[test]
fn konto_entfernen_und_wechseln_meldet_ab() {
    let (alt, neu) = (Testbox::starten(0), Testbox::starten(0));
    let p = Pruefling::angemeldet(&alt);
    p.verbinden(&neu, KENNWORT);
    p.meldet(json!({"typ":"konto","zustand":"angemeldet"}));
    assert!(alt.wartet_auf("ABGEMELDET"), "alte Box beim Wechsel");
    assert_eq!(neu.anzahl("ABGEMELDET"), 0);
    p.sagt(json!({"typ":"trennen"}));
    p.meldet(json!({"typ":"konto","zustand":"aus"}));
    assert!(neu.wartet_auf("ABGEMELDET"), "beim Entfernen");
}

#[test]
fn neues_hilfsprogramm_bleibt_erreichbar_wenn_das_alte_geht() {
    let b = Testbox::starten(0);
    let alt = Pruefling::angemeldet(&b);
    let neu = Pruefling::angemeldet(&b);
    alt.sagt(json!({"typ":"trennen"}));
    assert!(b.wartet_auf("ABGEMELDET"));
    anruf(&b, Codec::G722);
    neu.meldet(json!({"typ":"anruf","zustand":"klingelt"}));
}

#[test]
fn falsches_kennwort_wird_nicht_wiederholt() {
    let b = Testbox::starten(0);
    let p = Pruefling::neu();
    p.verbinden(&b, "falsch");
    p.meldet(json!({"typ":"konto","zustand":"fehler","grund":"kennwort"}));
    std::thread::sleep(Duration::from_secs(6));
    assert_eq!(b.anzahl("KENNWORT FALSCH"), 1);
}

#[test]
fn box_nicht_da_dann_doch() {
    let b = Testbox::starten(0);
    b.stumm.store(true, std::sync::atomic::Ordering::Relaxed);
    let p = Pruefling::neu();
    p.verbinden(&b, KENNWORT);
    p.meldet(json!({"zustand":"fehler","grund":"nicht_erreichbar"}));
    b.stumm.store(false, std::sync::atomic::Ordering::Relaxed);
    p.meldet(json!({"zustand":"angemeldet"}));
}

#[test]
fn anrufen_sprechen_tasten_halten_auflegen() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    p.sagt(json!({"typ":"waehlen","nummer":"0123 456","name":"Test"}));
    p.meldet(json!({"zustand":"waehlt","nummer":"0123456"}));
    p.meldet(json!({"zustand":"klingelt"}));
    p.meldet(json!({"zustand":"verbunden","hd":true}));
    assert!(b.wartet_auf("GEWAEHLT 0123456"));
    assert!(b.wartet_auf("TON pt=9 laenge=160 laut"));
    p.sagt(json!({"typ":"ziffer","ziffer":"1"}));
    p.sagt(json!({"typ":"ziffer","ziffer":"1"}));
    p.sagt(json!({"typ":"ziffer","ziffer":"#"}));
    assert!(b.wartet_auf("ZIFFER #"));
    assert_eq!(b.anzahl("ZIFFER 1"), 2, "gleiche Tasten müssen getrennt ankommen");
    p.sagt(json!({"typ":"stumm","an":true}));
    p.meldet(json!({"stumm":true}));
    assert!(b.wartet_auf("still"));
    p.sagt(json!({"typ":"stumm","an":false}));
    p.sagt(json!({"typ":"halten","an":true}));
    p.meldet(json!({"gehalten":true}));
    assert!(b.wartet_auf("NEU sendonly"));
    p.sagt(json!({"typ":"halten","an":false}));
    p.meldet(json!({"gehalten":false,"zustand":"verbunden"}));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
    assert!(b.wartet_auf("BYE"));
}

#[test]
fn mikrofon_im_gespraech_wechseln() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    p.sagt(json!({"typ":"waehlen","nummer":"0123456"}));
    p.meldet(json!({"zustand":"verbunden"}));
    assert!(b.wartet_auf("laut"));
    p.sagt(json!({"typ":"ton","mikrofon":"stille"}));
    assert!(b.wartet_auf("still"), "das neue Mikrofon gilt sofort");
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
}

#[test]
fn freiton_der_gegenseite_und_gegenseite_legt_auf() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    p.sagt(json!({"typ":"waehlen","nummer":"200"}));
    p.meldet(json!({"zustand":"klingelt","hd":true}));
    p.meldet(json!({"zustand":"verbunden"}));
    b.auftrag.send(Auftrag::Auflegen).unwrap();
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
    assert!(b.wartet_auf("TELEFON 200 BYE"));
}

#[test]
fn besetzt_falsch_und_abgebrochen() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    p.sagt(json!({"typ":"waehlen","nummer":"300"}));
    p.meldet(json!({"zustand":"beendet","grund":"besetzt"}));
    p.sagt(json!({"typ":"waehlen","nummer":"400"}));
    p.meldet(json!({"zustand":"beendet","grund":"falsche_nummer"}));
    p.sagt(json!({"typ":"waehlen","nummer":"500"}));
    p.meldet(json!({"zustand":"klingelt"}));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
    assert!(b.wartet_auf("CANCEL"));
    // Sofort wieder aufgelegt, noch bevor die Box geantwortet hat
    p.sagt(json!({"typ":"waehlen","nummer":"500"}));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet"}));
    // Danach muss das Telefon wieder frei sein.
    p.sagt(json!({"typ":"waehlen","nummer":"100"}));
    p.meldet(json!({"zustand":"verbunden"}));
}

#[test]
fn angerufen_werden() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    anruf(&b, Codec::Pcma);
    p.meldet(json!({"eingehend":true,"zustand":"klingelt","nummer":"030123456","name":"Oma"}));
    p.sagt(json!({"typ":"annehmen"}));
    p.meldet(json!({"zustand":"verbunden","hd":false}));
    assert!(b.wartet_auf("TON pt=8 laenge=160 laut"));
    // Zweiter Anrufer während des Gesprächs
    anruf(&b, Codec::Pcma);
    p.meldet(json!({"zustand":"beendet","grund":"anderes_gespraech"}));
    assert!(b.wartet_auf("TELEFON 486 INVITE"));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
    assert!(b.wartet_auf("BYE"));
}

#[test]
fn verpasst_woanders_und_abgelehnt() {
    let b = Testbox::starten(0);
    let p = Pruefling::angemeldet(&b);
    for (woanders, grund) in [(false, "verpasst"), (true, "woanders")] {
        anruf(&b, Codec::G722);
        p.meldet(json!({"zustand":"klingelt"}));
        b.auftrag.send(Auftrag::Abbruch(woanders)).unwrap();
        p.meldet(json!({"zustand":"beendet","grund":grund}));
        assert!(b.wartet_auf("TELEFON 487 INVITE"));
        std::thread::sleep(Duration::from_millis(100));
    }
    anruf(&b, Codec::G722);
    p.meldet(json!({"zustand":"klingelt"}));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"abgelehnt"}));
    assert!(b.wartet_auf("TELEFON 486 INVITE"));
}

/// Jedes zweite Paket geht verloren, trotzdem muss alles klappen.
#[test]
fn paketverlust() {
    let b = Testbox::starten(0);
    b.verlust.store(true, std::sync::atomic::Ordering::Relaxed);
    let p = Pruefling::angemeldet(&b);
    p.sagt(json!({"typ":"waehlen","nummer":"100"}));
    p.meldet(json!({"zustand":"verbunden"}));
    p.sagt(json!({"typ":"auflegen"}));
    p.meldet(json!({"zustand":"beendet","grund":"aufgelegt"}));
    assert!(b.wartet_auf("BYE"));
}

#[test]
fn ohne_anmeldung_kein_anruf() {
    let p = Pruefling::neu();
    p.sagt(json!({"typ":"waehlen","nummer":"100"}));
    p.meldet(json!({"typ":"fehler","grund":"nicht_angemeldet"}));
    p.sagt(json!({"typ":"verbinden","server":"box\r\nX: y","nutzer":"a","kennwort":"b"}));
    p.meldet(json!({"typ":"konto","zustand":"fehler","grund":"eingaben"}));
}
