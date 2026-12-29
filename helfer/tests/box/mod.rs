//! Nachgebaute Fritz!Box: Anmeldung mit Kennwort, Vermittlung, Ton-Echo.
//!
//! Gewählte Nummern lösen festes Verhalten aus:
//! `1…` hebt ab, `2…` hebt mit Freiton der Gegenseite (183) ab, `3…` ist besetzt,
//! `4…` gibt es nicht, `5…` klingelt endlos. Alles andere hebt ab.
#![allow(dead_code)]

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use telefon_helfer::klang::Dekodierer;
use telefon_helfer::sdp::{self, Codec};
use telefon_helfer::sip::{self, Aufforderung, Nachricht, Start, parameter};

pub const NUTZER: &str = "thunderbird";
pub const KENNWORT: &str = "geheim-1234";

pub enum Auftrag {
    Anruf { nummer: String, name: String, codec: Codec },
    /// Der Anrufer legt vor dem Abheben auf, `true`: woanders abgehoben
    Abbruch(bool),
    Auflegen,
}

pub struct Testbox {
    pub adresse: SocketAddr,
    pub auftrag: mpsc::Sender<Auftrag>,
    pub protokoll: Arc<Mutex<Vec<String>>>,
    /// Jedes zweite Paket verschlucken, um Wiederholungen zu prüfen
    pub verlust: Arc<AtomicBool>,
    pub stumm: Arc<AtomicBool>,
    stopp: Arc<AtomicBool>,
}

struct Zweig {
    call_id: String,
    eigen: String,
    fremd: String,
    ziel: String,
    einladung: Nachricht,
    verbunden: bool,
}

impl Testbox {
    pub fn starten(port: u16) -> Testbox {
        let sock = UdpSocket::bind(("127.0.0.1", port)).unwrap();
        sock.set_read_timeout(Some(Duration::from_millis(10))).unwrap();
        let (auftrag, rx) = mpsc::channel();
        let b = Testbox {
            adresse: sock.local_addr().unwrap(),
            auftrag,
            protokoll: Arc::default(),
            verlust: Arc::default(),
            stumm: Arc::default(),
            stopp: Arc::default(),
        };
        let (p, v, s, stumm) = (b.protokoll.clone(), b.verlust.clone(), b.stopp.clone(), b.stumm.clone());
        std::thread::spawn(move || Lauf::neu(sock, p, v, stumm).schleife(rx, s));
        b
    }

    pub fn wartet_auf(&self, was: &str) -> bool {
        let ende = Instant::now() + Duration::from_secs(8);
        while Instant::now() < ende {
            if self.protokoll.lock().unwrap().iter().any(|z| z.contains(was)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        eprintln!("Protokoll: {:#?}", self.protokoll.lock().unwrap());
        false
    }

    pub fn anzahl(&self, was: &str) -> usize {
        self.protokoll.lock().unwrap().iter().filter(|z| z.contains(was)).count()
    }
}

impl Drop for Testbox {
    fn drop(&mut self) {
        self.stopp.store(true, Relaxed);
    }
}

struct Lauf {
    sock: UdpSocket,
    rtp: Arc<UdpSocket>,
    protokoll: Arc<Mutex<Vec<String>>>,
    verlust: Arc<AtomicBool>,
    stumm: Arc<AtomicBool>,
    zaehler: u32,
    telefon: Option<(SocketAddr, String)>,
    zweig: Option<Zweig>,
    letzte: HashMap<String, Vec<u8>>,
    spaeter: Vec<(Instant, Vec<u8>)>,
}

impl Lauf {
    fn neu(sock: UdpSocket, protokoll: Arc<Mutex<Vec<String>>>, verlust: Arc<AtomicBool>, stumm: Arc<AtomicBool>) -> Lauf {
        let rtp = Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap());
        let (r, p) = (rtp.clone(), protokoll.clone());
        // Schickt jedes Tonpaket zurück und notiert, was ankommt.
        std::thread::spawn(move || {
            let mut b = [0u8; 2048];
            let mut ton = 0u32;
            let mut dekodierer = Dekodierer::default();
            while let Ok((n, von)) = r.recv_from(&mut b).or_else(|_| Ok::<_, ()>((0, "0.0.0.0:0".parse().unwrap()))) {
                if n < 13 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let pt = b[1] & 0x7f;
                if pt == 101 {
                    if b[13] & 0x80 != 0 {
                        let z = b"0123456789*#"[b[12] as usize] as char;
                        let zeit = u32::from_be_bytes(b[4..8].try_into().unwrap());
                        let zeile = format!("ZIFFER {z} @{zeit}");
                        let mut p = p.lock().unwrap();
                        if !p.contains(&zeile) {
                            p.push(zeile);
                        }
                    }
                    continue;
                }
                ton += 1;
                let pcm = dekodierer.dekodieren(Codec::aus_pt(pt).unwrap(), &b[12..n]);
                let laut = pcm.iter().any(|s| s.unsigned_abs() > 300);
                if ton.is_multiple_of(25) {
                    p.lock().unwrap().push(format!("TON pt={pt} laenge={} {}", n - 12, if laut { "laut" } else { "still" }));
                }
                let _ = r.send_to(&b[..n], von);
            }
        });
        Lauf {
            sock,
            rtp,
            protokoll,
            verlust,
            stumm,
            zaehler: 0,
            telefon: None,
            zweig: None,
            letzte: HashMap::new(),
            spaeter: vec![],
        }
    }

    fn notiz(&self, s: impl Into<String>) {
        self.protokoll.lock().unwrap().push(s.into());
    }

    fn schleife(&mut self, rx: mpsc::Receiver<Auftrag>, stopp: Arc<AtomicBool>) {
        let mut b = [0u8; 65_536];
        while !stopp.load(Relaxed) {
            while let Ok(a) = rx.try_recv() {
                self.auftrag(a);
            }
            let jetzt = Instant::now();
            let (faellig, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.spaeter).into_iter().partition(|(t, _)| *t <= jetzt);
            self.spaeter = rest;
            for (_, d) in faellig {
                self.senden(&d);
            }
            let Ok((n, von)) = self.sock.recv_from(&mut b) else { continue };
            self.zaehler += 1;
            if self.stumm.load(Relaxed) || self.verlust.load(Relaxed) && self.zaehler % 2 == 1 {
                continue;
            }
            if let Some(n) = Nachricht::lesen(&b[..n]) {
                self.nachricht(n, von);
            }
        }
    }

    fn senden(&self, d: &[u8]) {
        if let Some((ziel, _)) = &self.telefon {
            let _ = self.sock.send_to(d, ziel);
        }
    }

    fn sdp(&self, codec: Codec, richtung: &str) -> String {
        sdp::schreiben("127.0.0.1".parse().unwrap(), self.rtp.local_addr().unwrap().port(), 1, &[codec], Some(101), richtung)
    }

    fn antwort(&self, n: &Nachricht, code: u16, text: &str, extra: &[(&str, String)], inhalt: &str) -> Vec<u8> {
        let mut k = Vec::new();
        for (f, w) in &n.kopf {
            if ["Via", "From", "Call-ID", "CSeq"].contains(&f.as_str()) {
                k.push((f.clone(), w.clone()));
            }
            if f == "To" {
                let ohne = parameter(w, "tag").is_none() && code > 100;
                k.push((f.clone(), if ohne { format!("{w};tag=box1") } else { w.clone() }));
            }
        }
        k.push(("Contact".into(), format!("<sip:box@{}>", self.sock.local_addr().unwrap())));
        k.extend(extra.iter().map(|(a, b)| (a.to_string(), b.clone())));
        sip::schreiben(&Start::Antwort { code, text: text.into() }, &k, inhalt)
    }

    fn darf(&self, n: &Nachricht, methode: &str, uri: &str) -> bool {
        let Some(a) = n.feld("Authorization").or(n.feld("Proxy-Authorization")) else { return false };
        let auf = Aufforderung { realm: "fritz.box".into(), nonce: "N1".into(), md5: true, ..Default::default() };
        let erwartet = auf.antwort(NUTZER, KENNWORT, methode, uri).1;
        let gut = a == erwartet;
        if !gut {
            self.notiz("KENNWORT FALSCH");
        }
        gut
    }

    fn nachricht(&mut self, n: Nachricht, von: SocketAddr) {
        let (methode, uri) = match n.start.clone() {
            Start::Antwort { code, .. } => return self.antwort_vom_telefon(&n, code),
            Start::Anfrage { methode, uri } => (methode, uri),
        };
        // Wiederholte Anfragen bekommen dieselbe Antwort noch einmal.
        let schluessel = format!("{methode}{}", n.branch().unwrap_or(""));
        if let Some(a) = self.letzte.get(&schluessel) {
            self.notiz(format!("WIEDERHOLT {methode}"));
            let _ = self.sock.send_to(&a.clone(), von);
            return;
        }
        let aufforderung = [("WWW-Authenticate", "Digest realm=\"fritz.box\", nonce=\"N1\"".to_string())];
        let a = match methode.as_str() {
            "REGISTER" | "INVITE" if parameter(n.feld("To").unwrap(), "tag").is_none() && !self.darf(&n, &methode, &uri) => {
                self.antwort(&n, 401, "Unauthorized", &aufforderung, "")
            }
            "REGISTER" => {
                let aus = n.feld("Expires") == Some("0");
                self.notiz(if aus { "ABGEMELDET" } else { "ANGEMELDET" });
                // Meldet sich ein altes Hilfsprogramm verspätet ab, bleibt das neue angemeldet.
                if !aus {
                    self.telefon = Some((von, sip::uri(n.feld("Contact").unwrap()).to_string()));
                } else if self.telefon.as_ref().is_some_and(|t| t.0 == von) {
                    self.telefon = None;
                }
                let k = n.feld("Contact").unwrap().to_string();
                self.antwort(&n, 200, "OK", &[("Contact", k)], "")
            }
            "INVITE" if parameter(n.feld("To").unwrap(), "tag").is_some() => {
                let g = sdp::lesen(&n.inhalt).unwrap();
                self.notiz(format!("NEU {}", g.richtung));
                let s = self.sdp(g.codec, sdp::gespiegelt(g.richtung));
                self.antwort(&n, 200, "OK", &[], &s)
            }
            "INVITE" => return self.gewaehlt(n, &uri, schluessel, von),
            "ACK" => return self.notiz("ACK"),
            "CANCEL" => {
                self.notiz("CANCEL");
                if let Some(z) = self.zweig.take() {
                    self.spaeter.clear();
                    let weg = self.antwort(&z.einladung, 487, "Request Terminated", &[], "");
                    self.senden(&weg);
                }
                self.antwort(&n, 200, "OK", &[], "")
            }
            "BYE" => {
                self.notiz("BYE");
                self.zweig = None;
                self.antwort(&n, 200, "OK", &[], "")
            }
            _ => self.antwort(&n, 200, "OK", &[], ""),
        };
        let _ = self.sock.send_to(&a, von);
        self.letzte.insert(schluessel, a);
    }

    fn gewaehlt(&mut self, n: Nachricht, uri: &str, schluessel: String, von: SocketAddr) {
        let (_, nummer) = sip::name_und_nummer(uri);
        self.notiz(format!("GEWAEHLT {nummer}"));
        let _ = self.sock.send_to(&self.antwort(&n, 100, "Trying", &[], ""), von);
        let codec = sdp::lesen(&n.inhalt).unwrap().codec;
        let s = self.sdp(codec, "sendrecv");
        let mut plan = |ms: u64, d: Vec<u8>| self.spaeter.push((Instant::now() + Duration::from_millis(ms), d));
        match nummer.as_bytes().first() {
            Some(b'3') => plan(100, Lauf::antwort_fuer(&self.sock, &n, 486, "Busy Here", "")),
            Some(b'4') => plan(100, Lauf::antwort_fuer(&self.sock, &n, 404, "Not Found", "")),
            Some(b'5') => plan(100, Lauf::antwort_fuer(&self.sock, &n, 180, "Ringing", "")),
            erste => {
                if erste == Some(&b'2') {
                    plan(100, Lauf::antwort_fuer(&self.sock, &n, 183, "Session Progress", &s));
                } else {
                    plan(100, Lauf::antwort_fuer(&self.sock, &n, 180, "Ringing", ""));
                }
                let ok = Lauf::antwort_fuer(&self.sock, &n, 200, "OK", &s);
                plan(700, ok.clone());
                self.letzte.insert(schluessel, ok);
            }
        }
        let ziel = self.telefon.as_ref().map(|t| t.1.clone()).unwrap_or_default();
        self.zweig = Some(Zweig {
            call_id: n.feld("Call-ID").unwrap().into(),
            eigen: format!("{};tag=box1", n.feld("To").unwrap()),
            fremd: n.feld("From").unwrap().into(),
            ziel,
            einladung: n,
            verbunden: true,
        });
    }

    fn antwort_fuer(sock: &UdpSocket, n: &Nachricht, code: u16, text: &str, inhalt: &str) -> Vec<u8> {
        let mut k: Vec<(String, String)> =
            n.kopf.iter().filter(|(f, _)| ["Via", "From", "Call-ID", "CSeq"].contains(&f.as_str())).cloned().collect();
        k.push(("To".into(), format!("{};tag=box1", n.feld("To").unwrap())));
        k.push(("Contact".into(), format!("<sip:box@{}>", sock.local_addr().unwrap())));
        sip::schreiben(&Start::Antwort { code, text: text.into() }, &k, inhalt)
    }

    fn auftrag(&mut self, a: Auftrag) {
        self.zaehler += 1;
        let via = |b: &str| ("Via".to_string(), format!("SIP/2.0/UDP {};branch={b}", self.sock.local_addr().unwrap()));
        match a {
            Auftrag::Anruf { nummer, name, codec } => {
                let Some((_, ziel)) = self.telefon.clone() else { return self.notiz("NIEMAND ANGEMELDET") };
                let call_id = format!("ruf{}@box", self.zaehler);
                let eigen = format!("\"{name}\" <sip:{nummer}@fritz.box>;tag=box1");
                let fremd = format!("<{ziel}>");
                let inhalt = self.sdp(codec, "sendrecv");
                let start = Start::Anfrage { methode: "INVITE".into(), uri: ziel.clone() };
                let k = vec![
                    via(&format!("z9hG4bKbox{}", self.zaehler)),
                    ("From".into(), eigen.clone()),
                    ("To".into(), fremd.clone()),
                    ("Call-ID".into(), call_id.clone()),
                    ("CSeq".into(), "1 INVITE".into()),
                    ("Contact".into(), format!("<sip:box@{}>", self.sock.local_addr().unwrap())),
                ];
                let b = sip::schreiben(&start, &k, &inhalt);
                self.senden(&b);
                // Eine besetzte Leitung soll das laufende Gespräch der Box nicht ersetzen.
                if self.zweig.is_none() {
                    let einladung = Nachricht::lesen(&b).unwrap();
                    self.zweig = Some(Zweig { call_id, eigen, fremd, ziel, einladung, verbunden: false });
                }
            }
            Auftrag::Abbruch(woanders) => {
                let Some(z) = &self.zweig else { return };
                let Start::Anfrage { uri, .. } = z.einladung.start.clone() else { return };
                let mut k: Vec<_> = z.einladung.kopf.iter().filter(|(f, _)| f != "CSeq" && f != "Content-Length").cloned().collect();
                k.push(("CSeq".into(), "1 CANCEL".into()));
                if woanders {
                    k.push(("Reason".into(), "SIP;cause=200;text=\"Call completed elsewhere\"".into()));
                }
                self.senden(&sip::schreiben(&Start::Anfrage { methode: "CANCEL".into(), uri }, &k, ""));
            }
            Auftrag::Auflegen => {
                let Some(z) = self.zweig.take() else { return };
                let k = vec![
                    via(&format!("z9hG4bKbye{}", self.zaehler)),
                    ("From".into(), z.eigen),
                    ("To".into(), z.fremd),
                    ("Call-ID".into(), z.call_id),
                    ("CSeq".into(), "9 BYE".into()),
                ];
                self.senden(&sip::schreiben(&Start::Anfrage { methode: "BYE".into(), uri: z.ziel }, &k, ""));
            }
        }
    }

    fn antwort_vom_telefon(&mut self, n: &Nachricht, code: u16) {
        let Some((_, methode)) = n.cseq() else { return };
        self.notiz(format!("TELEFON {code} {methode}"));
        if methode != "INVITE" || code < 200 {
            return;
        }
        let mut k: Vec<_> =
            n.kopf.iter().filter(|(f, _)| ["Via", "From", "To", "Call-ID"].contains(&f.as_str())).cloned().collect();
        k.push(("CSeq".into(), "1 ACK".into()));
        let uri = self.telefon.as_ref().unwrap().1.clone();
        self.senden(&sip::schreiben(&Start::Anfrage { methode: "ACK".into(), uri }, &k, ""));
        let dieser = self.zweig.as_ref().is_some_and(|z| n.feld("Call-ID") == Some(&z.call_id));
        if !dieser {
            return;
        }
        if code >= 300 {
            self.zweig = None;
            return;
        }
        let z = self.zweig.as_mut().unwrap();
        z.fremd = n.feld("To").unwrap().into();
        if let (Some(g), false) = (sdp::lesen(&n.inhalt), std::mem::replace(&mut z.verbunden, true)) {
            // Ein stilles Paket stößt das Echo an.
            let mut p = vec![0x80, g.codec.pt(), 0, 1, 0, 0, 0, 0, 0, 0, 0, 7];
            p.extend([0xd5; 160]);
            let _ = self.rtp.send_to(&p, g.ziel);
        }
    }
}
