//! Das Telefon: Anmeldung an der Box und genau ein Gespräch zur Zeit.
//!
//! Alles läuft in einer Schleife, die nur aufwacht, wenn ein Paket oder ein
//! Befehl kommt oder eine Frist abläuft.

use crate::klang;
use crate::medien::{Geraete, Medien};
use crate::sdp::{self, Codec, Gegenseite};
use crate::sip::{self, Aufforderung, Nachricht, Start, parameter, zufall};
use crate::ton::{self, Dauerton};
use serde_json::{Value, json};
use std::net::{IpAddr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const T1: Duration = Duration::from_millis(500);
const T2: Duration = Duration::from_secs(4);
const FRIST: Duration = Duration::from_secs(32);
const LEBENSZEICHEN: Duration = Duration::from_secs(15);
const ERLAUBT: &str = "INVITE, ACK, CANCEL, BYE, OPTIONS, INFO, UPDATE, NOTIFY";
const KENNUNG: &str = concat!("Thunderbird-Telefon/", env!("CARGO_PKG_VERSION"));
const CODECS: [Codec; 3] = [Codec::G722, Codec::Pcma, Codec::Pcmu];
const DTMF_PT: u8 = 101;

pub enum Ereignis {
    Paket(Vec<u8>, SocketAddr),
    Befehl(Value),
    Geraetefehler(String),
    Ende,
}

pub type Ausgabe = Arc<dyn Fn(Value) + Send + Sync>;

struct Konto {
    server: String,
    nutzer: String,
    kennwort: String,
    /// Aufgelöste Adresse der Box und die eigene Adresse in ihrem Netz
    netz: Option<(SocketAddr, IpAddr)>,
    call_id: String,
    tag: String,
    angemeldet: bool,
    /// Zeitpunkt der nächsten Anmeldung, `None` nach falschem Kennwort
    naechste: Option<Instant>,
    versuche: u32,
    laufzeit: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Art {
    Anmelden,
    Abmelden,
    Einladen(u64),
    Halten(u64, bool),
    Sonstiges,
}

/// Eine gestellte Anfrage, auf deren Antwort wir warten.
struct Vorgang {
    art: Art,
    methode: &'static str,
    uri: String,
    kopf: Vec<(String, String)>,
    inhalt: String,
    branch: String,
    cseq: u32,
    mit_kennwort: bool,
    vorlaeufig: bool,
    bytes: Vec<u8>,
    naechste: Instant,
    abstand: Duration,
    ende: Instant,
}

/// Endgültige Antwort auf ein INVITE, bis das ACK kommt.
struct Antwort {
    call_id: String,
    bytes: Vec<u8>,
    naechste: Instant,
    abstand: Duration,
    ende: Instant,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Zustand {
    Waehlt,
    Klingelt,
    Verbunden,
}

struct Ruf {
    nr: u64,
    eingehend: bool,
    zustand: Zustand,
    nummer: String,
    name: String,
    call_id: String,
    /// Eigene und fremde Seite des Dialogs, samt tag
    eigen: String,
    fremd: String,
    ziel: String,
    route: Vec<String>,
    einladung: Option<Nachricht>,
    ack: Option<Vec<u8>>,
    medien: Option<Medien>,
    fassung: u32,
    stumm: bool,
    gehalten: bool,
    ton: Option<Dauerton>,
    seit: Option<Instant>,
}

pub struct Telefon {
    sock: Arc<UdpSocket>,
    aus: Ausgabe,
    tx: mpsc::Sender<Ereignis>,
    konto: Option<Konto>,
    /// Das vorige Konto, solange seine Abmeldung läuft: Die Box fragt dabei
    /// noch einmal nach dem Kennwort.
    abschied: Option<Konto>,
    geraete: Geraete,
    klingelgeraet: String,
    klingeln: bool,
    vorgaenge: Vec<Vorgang>,
    antworten: Vec<Antwort>,
    ruf: Option<Ruf>,
    /// Abgebrochene eigene Anrufe, deren letzte Antwort noch aussteht
    abgebrochen: Vec<Ruf>,
    cseq: u32,
    zaehler: u64,
    lebenszeichen: Instant,
    ende: Option<Instant>,
}

fn text<'a>(v: &'a Value, feld: &str) -> &'a str {
    v[feld].as_str().unwrap_or("")
}

fn kopf(name: &str, wert: impl Into<String>) -> (String, String) {
    (name.to_string(), wert.into())
}

/// Startet das Telefon in eigenen Threads. Der Rückgabekanal nimmt Befehle an.
pub fn starten(aus: Ausgabe) -> std::io::Result<(mpsc::Sender<Ereignis>, std::thread::JoinHandle<()>)> {
    let sock = Arc::new(UdpSocket::bind("0.0.0.0:0")?);
    let (tx, rx) = mpsc::channel();
    let (s, t) = (sock.clone(), tx.clone());
    std::thread::spawn(move || {
        let mut b = vec![0u8; 65_536];
        loop {
            match s.recv_from(&mut b) {
                Ok((n, von)) => {
                    if t.send(Ereignis::Paket(b[..n].to_vec(), von)).is_err() {
                        return;
                    }
                }
                // Windows meldet hier auch „Port nicht erreichbar“ früherer Pakete.
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    let mut telefon = Telefon {
        sock,
        aus,
        tx: tx.clone(),
        konto: None,
        abschied: None,
        geraete: Geraete { mikrofon: String::new(), lautsprecher: String::new(), echo: true },
        klingelgeraet: String::new(),
        klingeln: true,
        vorgaenge: vec![],
        antworten: vec![],
        ruf: None,
        abgebrochen: vec![],
        cseq: 1,
        zaehler: 0,
        lebenszeichen: Instant::now(),
        ende: None,
    };
    let faden = std::thread::spawn(move || telefon.schleife(rx));
    Ok((tx, faden))
}

impl Telefon {
    fn schleife(&mut self, rx: mpsc::Receiver<Ereignis>) {
        loop {
            let warten = self.naechste_frist().saturating_duration_since(Instant::now());
            match rx.recv_timeout(warten) {
                Ok(Ereignis::Paket(daten, von)) => self.paket(&daten, von),
                Ok(Ereignis::Befehl(b)) => self.befehl(&b),
                Ok(Ereignis::Geraetefehler(g)) => self.fehler(&g, ""),
                Ok(Ereignis::Ende) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if self.ende.is_none() {
                        self.auflegen("aufgelegt");
                        self.abmelden();
                        // Kurz auf die Bestätigung warten, dann ist Schluss.
                        self.ende = Some(Instant::now() + Duration::from_secs(1));
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            self.fristen();
            if self.ende.is_some_and(|e| self.vorgaenge.is_empty() || Instant::now() >= e) {
                return;
            }
        }
    }

    fn naechste_frist(&self) -> Instant {
        let jetzt = Instant::now();
        let mut t = jetzt + Duration::from_secs(3600);
        for v in &self.vorgaenge {
            t = t.min(v.ende);
            if !v.vorlaeufig {
                t = t.min(v.naechste);
            }
        }
        for a in &self.antworten {
            t = t.min(a.naechste).min(a.ende);
        }
        if let Some(k) = &self.konto {
            t = k.naechste.map_or(t, |n| t.min(n));
            if k.angemeldet {
                t = t.min(self.lebenszeichen);
            }
        }
        self.ende.map_or(t, |e| t.min(e))
    }

    fn fristen(&mut self) {
        let jetzt = Instant::now();
        if self.ende.is_none() && self.konto.as_ref().is_some_and(|k| k.naechste.is_some_and(|n| n <= jetzt)) {
            self.anmelden();
        }
        if self.lebenszeichen <= jetzt {
            self.lebenszeichen = jetzt + LEBENSZEICHEN;
            // Hält die Freigabe in der Windows-Firewall offen.
            if self.konto.as_ref().is_some_and(|k| k.angemeldet) {
                self.senden(b"\r\n\r\n");
            }
        }
        let mut wiederholen = Vec::new();
        let mut abmeldungen = Vec::new();
        for v in self.vorgaenge.iter_mut().filter(|v| !v.vorlaeufig && v.naechste <= jetzt && v.ende > jetzt) {
            v.abstand = if v.methode == "INVITE" { v.abstand * 2 } else { (v.abstand * 2).min(T2) };
            v.naechste = jetzt + v.abstand;
            if v.art == Art::Abmelden { &mut abmeldungen } else { &mut wiederholen }.push(v.bytes.clone());
        }
        self.antworten.retain(|a| a.ende > jetzt);
        for a in self.antworten.iter_mut().filter(|a| a.naechste <= jetzt) {
            a.abstand = (a.abstand * 2).min(T2);
            a.naechste = jetzt + a.abstand;
            wiederholen.push(a.bytes.clone());
        }
        for b in wiederholen {
            self.senden(&b);
        }
        for b in abmeldungen {
            self.senden_an(self.konto_fuer(Art::Abmelden), &b);
        }
        while let Some(i) = self.vorgaenge.iter().position(|v| v.ende <= jetzt) {
            let v = self.vorgaenge.remove(i);
            self.ohne_antwort(v);
        }
        if self.vorgaenge.is_empty() {
            self.abschied = None;
        }
    }

    fn ohne_antwort(&mut self, v: Vorgang) {
        match v.art {
            Art::Anmelden => self.anmeldung_gescheitert("nicht_erreichbar"),
            Art::Einladen(nr) => {
                self.abgebrochen.retain(|r| r.nr != nr);
                if self.ruf.as_ref().is_some_and(|r| r.nr == nr) {
                    if v.vorlaeufig {
                        self.auflegen("keine_antwort");
                    } else {
                        self.ruf_beenden("nicht_erreichbar");
                    }
                }
            }
            Art::Halten(..) => self.fehler("halten", ""),
            _ => {}
        }
    }

    // ---- Befehle aus Thunderbird ------------------------------------------

    fn befehl(&mut self, b: &Value) {
        let an = b["an"].as_bool().unwrap_or(false);
        match text(b, "typ") {
            "verbinden" => self.verbinden(b),
            "ton" => self.toneinstellungen(b),
            "trennen" => {
                self.auflegen("aufgelegt");
                self.abmelden();
                self.abschied = self.konto.take();
                self.kontostand("aus", "");
            }
            "waehlen" => self.waehlen(text(b, "nummer"), text(b, "name")),
            "annehmen" => self.annehmen(),
            "auflegen" => self.auflegen("aufgelegt"),
            "stumm" => {
                if let Some(r) = &mut self.ruf {
                    r.stumm = an;
                    if let Some(m) = &r.medien {
                        m.steuer.stumm.store(an, Relaxed);
                    }
                }
                self.rufstand("");
            }
            "halten" => self.halten(an),
            "ziffer" => {
                if let Some(m) = self.ruf.as_ref().and_then(|r| r.medien.as_ref()) {
                    text(b, "ziffer").chars().filter(|z| "0123456789*#".contains(*z)).for_each(|z| m.ziffer(z));
                }
            }
            "klingeln_aus" => {
                if let Some(r) = self.ruf.as_mut().filter(|r| r.eingehend && r.zustand == Zustand::Klingelt) {
                    r.ton = None;
                }
            }
            "geraete" => {
                let aus = self.aus.clone();
                std::thread::spawn(move || aus(ton::geraete()));
            }
            "probe" => {
                let id = text(b, "geraet").to_string();
                std::thread::spawn(move || {
                    let _ton = Dauerton::neu(id, klang::klingelton);
                    std::thread::sleep(Duration::from_millis(1700));
                });
            }
            "stand" => {
                match &self.konto {
                    Some(k) if k.angemeldet => self.kontostand("angemeldet", ""),
                    Some(_) => {}
                    None => self.kontostand("aus", ""),
                }
                self.rufstand("");
            }
            anderes => eprintln!("Unbekannter Befehl: {anderes}"),
        }
    }

    fn toneinstellungen(&mut self, b: &Value) {
        self.geraete = Geraete {
            mikrofon: text(b, "mikrofon").into(),
            lautsprecher: text(b, "lautsprecher").into(),
            echo: b["echo"].as_bool().unwrap_or(true),
        };
        if let Some(m) = self.ruf.as_ref().and_then(|r| r.medien.as_ref()) {
            m.geraete_setzen(&self.geraete);
        }
        self.klingelgeraet = text(b, "klingel").into();
        self.klingeln = b["klingeln"].as_bool().unwrap_or(true);
    }

    fn verbinden(&mut self, b: &Value) {
        self.toneinstellungen(b);
        let (server, nutzer, kennwort) = (text(b, "server").trim(), text(b, "nutzer").trim(), text(b, "kennwort"));
        if let Some(k) = &self.konto {
            if k.angemeldet && k.server == server && k.nutzer == nutzer && k.kennwort == kennwort {
                return self.kontostand("angemeldet", "");
            }
            self.auflegen("aufgelegt");
            self.abmelden();
            self.abschied = self.konto.take();
        }
        // Zeichen, die eine SIP-Zeile sprengen könnten, kommen in keinem gültigen Konto vor.
        let gueltig = |s: &str| !s.is_empty() && !s.contains(|c: char| c.is_control() || " <>\"@;".contains(c));
        if !gueltig(server) || !gueltig(nutzer) {
            return self.kontostand("fehler", "eingaben");
        }
        self.konto = Some(Konto {
            server: server.into(),
            nutzer: nutzer.into(),
            kennwort: kennwort.into(),
            netz: None,
            call_id: zufall(24),
            tag: zufall(10),
            angemeldet: false,
            naechste: None,
            versuche: 0,
            laufzeit: 300,
        });
        self.kontostand("verbindet", "");
        self.anmelden();
    }

    // ---- Anmeldung --------------------------------------------------------

    fn anmelden(&mut self) {
        let Some(k) = &mut self.konto else { return };
        k.naechste = None;
        if !k.angemeldet || k.netz.is_none() {
            match aufloesen(&k.server) {
                Ok(netz) => k.netz = Some(netz),
                Err(grund) => return self.anmeldung_gescheitert(grund),
            }
        } else if let Some((box_, eigene)) = &mut k.netz {
            // Nach einem Netzwechsel gilt eine andere eigene Adresse.
            if let Some(neu) = eigene_adresse(*box_) {
                *eigene = neu;
            }
        }
        let laufzeit = k.laufzeit;
        self.registrieren(Art::Anmelden, laufzeit);
    }

    fn registrieren(&mut self, art: Art, laufzeit: u32) {
        let Some(k) = &self.konto else { return };
        let ich = format!("<sip:{}@{}>", k.nutzer, k.server);
        let uri = format!("sip:{}", k.server);
        let felder = vec![
            kopf("From", format!("{ich};tag={}", k.tag)),
            kopf("To", ich),
            kopf("Call-ID", k.call_id.clone()),
            kopf("Contact", format!("{};expires={laufzeit}", self.kontakt())),
            kopf("Expires", laufzeit.to_string()),
            kopf("Allow", ERLAUBT),
        ];
        let frist = Duration::from_secs(if art == Art::Abmelden { 2 } else { 10 });
        self.anfrage(art, "REGISTER", uri, felder, String::new(), None, frist);
    }

    fn abmelden(&mut self) {
        self.vorgaenge.retain(|v| v.art != Art::Anmelden);
        if self.konto.as_ref().is_some_and(|k| k.angemeldet) {
            self.registrieren(Art::Abmelden, 0);
        }
        if let Some(k) = &mut self.konto {
            k.angemeldet = false;
            k.naechste = None;
        }
    }

    fn anmeldung_gescheitert(&mut self, grund: &str) {
        let Some(k) = &mut self.konto else { return };
        k.angemeldet = false;
        k.versuche += 1;
        // Bei falschem Kennwort nicht weiter probieren, sonst sperrt die Box.
        k.naechste = (grund != "kennwort").then(|| {
            Instant::now() + Duration::from_secs([5, 10, 20, 40, 60][(k.versuche as usize - 1).min(4)])
        });
        self.kontostand("fehler", grund);
    }

    fn anmeldung_beantwortet(&mut self, n: &Nachricht, code: u16) {
        let eigener = self.kontakt();
        let eigener = sip::uri(&eigener).to_string();
        let Some(k) = &mut self.konto else { return };
        match code {
            200..=299 => {
                let s = n
                    .felder("Contact")
                    .flat_map(|c| c.split(','))
                    .find(|c| c.contains(&eigener))
                    .and_then(|c| parameter(c, "expires"))
                    .or(n.feld("Expires"))
                    .and_then(|e| e.parse::<u64>().ok())
                    .unwrap_or(k.laufzeit as u64)
                    .clamp(20, 3600);
                k.naechste = Some(Instant::now() + Duration::from_secs(s * 8 / 10));
                k.versuche = 0;
                if !std::mem::replace(&mut k.angemeldet, true) {
                    self.lebenszeichen = Instant::now() + LEBENSZEICHEN;
                    self.kontostand("angemeldet", "");
                }
            }
            401 | 403 | 404 | 407 => self.anmeldung_gescheitert("kennwort"),
            423 => {
                k.laufzeit = n.feld("Min-Expires").and_then(|e| e.parse().ok()).unwrap_or(1800).max(k.laufzeit + 1);
                if k.laufzeit > 86_400 {
                    return self.anmeldung_gescheitert("abgewiesen");
                }
                self.anmelden();
            }
            _ => self.anmeldung_gescheitert("abgewiesen"),
        }
    }

    // ---- Senden -----------------------------------------------------------

    /// Das Konto, zu dem eine Anfrage gehört. Eine Abmeldung gilt dem vorigen.
    fn konto_fuer(&self, art: Art) -> Option<&Konto> {
        let (eins, zwei) = (self.konto.as_ref(), self.abschied.as_ref());
        if art == Art::Abmelden { zwei.or(eins) } else { eins.or(zwei) }
    }

    fn senden(&self, daten: &[u8]) {
        self.senden_an(self.konto_fuer(Art::Sonstiges), daten);
    }

    fn senden_an(&self, konto: Option<&Konto>, daten: &[u8]) {
        if let Some((box_, _)) = konto.and_then(|k| k.netz)
            && let Err(e) = self.sock.send_to(daten, box_) {
                eprintln!("Senden: {e}");
            }
    }

    fn eigene(&self) -> IpAddr {
        self.konto_fuer(Art::Sonstiges).and_then(|k| k.netz).map_or(IpAddr::from([127, 0, 0, 1]), |(_, e)| e)
    }

    fn eigener_ort(&self) -> SocketAddr {
        SocketAddr::new(self.eigene(), self.sock.local_addr().map_or(5060, |a| a.port()))
    }

    fn kontakt(&self) -> String {
        let nutzer = self.konto_fuer(Art::Sonstiges).map_or("", |k| &k.nutzer);
        format!("<sip:{nutzer}@{}>", self.eigener_ort())
    }

    fn via(&self, branch: &str) -> (String, String) {
        kopf("Via", format!("SIP/2.0/UDP {};rport;branch={branch}", self.eigener_ort()))
    }

    #[allow(clippy::too_many_arguments)]
    fn anfrage(
        &mut self,
        art: Art,
        methode: &'static str,
        uri: String,
        felder: Vec<(String, String)>,
        inhalt: String,
        anmeldung: Option<(String, String)>,
        frist: Duration,
    ) {
        self.cseq += 1;
        let branch = format!("z9hG4bK{}", zufall(16));
        let mit_kennwort = anmeldung.is_some();
        let mut k = vec![self.via(&branch), kopf("Max-Forwards", "70"), kopf("CSeq", format!("{} {methode}", self.cseq))];
        k.extend(felder.iter().cloned());
        k.extend(anmeldung);
        k.push(kopf("User-Agent", KENNUNG));
        if !inhalt.is_empty() {
            k.push(kopf("Content-Type", "application/sdp"));
        }
        let bytes = sip::schreiben(&Start::Anfrage { methode: methode.into(), uri: uri.clone() }, &k, &inhalt);
        self.senden_an(self.konto_fuer(art), &bytes);
        let jetzt = Instant::now();
        self.vorgaenge.push(Vorgang {
            art,
            methode,
            uri,
            kopf: felder,
            inhalt,
            branch,
            cseq: self.cseq,
            mit_kennwort,
            vorlaeufig: false,
            bytes,
            naechste: jetzt + T1,
            abstand: T1,
            ende: jetzt + frist,
        });
    }

    /// Anfrage innerhalb eines bestehenden Gesprächs.
    fn im_gespraech(&mut self, art: Art, methode: &'static str, r: &Ruf, inhalt: String) {
        let mut felder = dialogfelder(r);
        felder.push(kopf("Contact", self.kontakt()));
        self.anfrage(art, methode, r.ziel.clone(), felder, inhalt, None, FRIST);
    }

    fn antworten(&mut self, an: &Nachricht, code: u16, grund: &str, tag: &str, inhalt: String) -> Vec<u8> {
        let mut k: Vec<(String, String)> = Vec::new();
        for (n, w) in &an.kopf {
            if ["Via", "Record-Route", "From", "Call-ID", "CSeq"].iter().any(|x| n.eq_ignore_ascii_case(x)) {
                k.push((n.clone(), w.clone()));
            } else if n.eq_ignore_ascii_case("To") {
                let ohne = parameter(w, "tag").is_none() && !tag.is_empty();
                k.push((n.clone(), if ohne { format!("{w};tag={tag}") } else { w.clone() }));
            }
        }
        k.push(kopf("Contact", self.kontakt()));
        k.push(kopf("Allow", ERLAUBT));
        k.push(kopf("User-Agent", KENNUNG));
        if !inhalt.is_empty() {
            k.push(kopf("Content-Type", "application/sdp"));
        }
        let bytes = sip::schreiben(&Start::Antwort { code, text: grund.into() }, &k, &inhalt);
        self.senden(&bytes);
        let ist_invite = matches!(&an.start, Start::Anfrage { methode, .. } if methode == "INVITE");
        if code >= 200 && ist_invite {
            let jetzt = Instant::now();
            self.antworten.push(Antwort {
                call_id: an.feld("Call-ID").unwrap_or("").into(),
                bytes: bytes.clone(),
                naechste: jetzt + T1,
                abstand: T1,
                ende: jetzt + FRIST,
            });
        }
        bytes
    }

    // ---- Empfangen --------------------------------------------------------

    fn paket(&mut self, daten: &[u8], von: SocketAddr) {
        // Anrufe und Antworten nur von der eigenen Box, nicht von irgendwem im Netz
        let bekannt = [&self.konto, &self.abschied].into_iter().flatten().filter_map(|k| k.netz).any(|(b, _)| b.ip() == von.ip());
        if !bekannt {
            return;
        }
        let Some(n) = Nachricht::lesen(daten) else { return };
        match n.start.clone() {
            Start::Antwort { code, .. } => self.antwort(&n, code),
            Start::Anfrage { methode, .. } => self.eingehend(&n, &methode),
        }
    }

    fn antwort(&mut self, n: &Nachricht, code: u16) {
        let Some(i) = self.vorgaenge.iter().position(|v| {
            Some(v.branch.as_str()) == n.branch() && n.cseq() == Some((v.cseq, v.methode))
        }) else {
            // Wiederholtes 200 auf unser INVITE: Das ACK ging verloren.
            if (200..300).contains(&code) && n.cseq().is_some_and(|(_, m)| m == "INVITE") {
                let ack = self.ruf.as_ref().filter(|r| n.feld("Call-ID") == Some(&r.call_id)).and_then(|r| r.ack.clone());
                if let Some(a) = ack {
                    self.senden(&a);
                }
            }
            return;
        };
        if code < 200 {
            let v = &mut self.vorgaenge[i];
            if v.methode == "INVITE" {
                if !std::mem::replace(&mut v.vorlaeufig, true) {
                    v.ende = Instant::now() + Duration::from_secs(180);
                }
                if let Art::Einladen(nr) = v.art {
                    self.vorlaeufig(nr, n, code);
                }
            }
            return;
        }
        let v = self.vorgaenge.remove(i);
        if v.methode == "INVITE" && code >= 300 {
            self.ack_ablehnung(&v, n);
        }
        if (code == 401 || code == 407) && !v.mit_kennwort {
            let abgebrochen = matches!(v.art, Art::Einladen(nr) if self.abgebrochen.iter().any(|r| r.nr == nr));
            if let (Some(a), Some(k), false) = (Aufforderung::aus(n), self.konto_fuer(v.art), abgebrochen) {
                let feld = a.antwort(&k.nutzer, &k.kennwort, v.methode, &v.uri);
                let frist = if v.art == Art::Anmelden { Duration::from_secs(10) } else { FRIST };
                return self.anfrage(v.art, v.methode, v.uri, v.kopf, v.inhalt, Some(feld), frist);
            }
        }
        match v.art {
            Art::Anmelden => self.anmeldung_beantwortet(n, code),
            Art::Einladen(nr) => self.einladung_beantwortet(nr, &v, n, code),
            Art::Halten(nr, an) => self.halten_beantwortet(nr, an, &v, n, code),
            Art::Abmelden | Art::Sonstiges => {}
        }
    }

    fn ack_ablehnung(&mut self, v: &Vorgang, n: &Nachricht) {
        let mut k = vec![self.via(&v.branch), kopf("Max-Forwards", "70"), kopf("CSeq", format!("{} ACK", v.cseq))];
        k.extend(v.kopf.iter().filter(|(n, _)| ["From", "Call-ID", "Route"].contains(&n.as_str())).cloned());
        k.push(kopf("To", n.feld("To").unwrap_or("")));
        self.senden(&sip::schreiben(&Start::Anfrage { methode: "ACK".into(), uri: v.uri.clone() }, &k, ""));
    }

    fn ack_annahme(&mut self, r: &Ruf, cseq: u32) -> Vec<u8> {
        let mut k = vec![
            self.via(&format!("z9hG4bK{}", zufall(16))),
            kopf("Max-Forwards", "70"),
            kopf("CSeq", format!("{cseq} ACK")),
        ];
        k.extend(dialogfelder(r));
        let b = sip::schreiben(&Start::Anfrage { methode: "ACK".into(), uri: r.ziel.clone() }, &k, "");
        self.senden(&b);
        b
    }

    // ---- Ausgehende Anrufe ------------------------------------------------

    fn waehlen(&mut self, nummer: &str, name: &str) {
        let nummer: String = nummer.chars().filter(|c| c.is_ascii_digit() || "*#+".contains(*c)).collect();
        if nummer.is_empty() {
            return self.fehler("nummer", "");
        }
        if self.ruf.is_some() {
            return self.fehler("besetzt", "");
        }
        let Some(k) = self.konto.as_ref().filter(|k| k.angemeldet) else {
            return self.fehler("nicht_angemeldet", "");
        };
        let ziel = format!("sip:{}@{}", nummer.replace('#', "%23"), k.server);
        let eigen = format!("<sip:{}@{}>;tag={}", k.nutzer, k.server, zufall(10));
        let medien = match Medien::neu() {
            Ok(m) => m,
            Err(e) => return self.fehler("netz", &e.to_string()),
        };
        self.zaehler += 1;
        let r = Ruf {
            nr: self.zaehler,
            eingehend: false,
            zustand: Zustand::Waehlt,
            nummer,
            name: name.into(),
            call_id: zufall(24),
            eigen,
            fremd: format!("<{ziel}>"),
            ziel,
            route: vec![],
            einladung: None,
            ack: None,
            medien: Some(medien),
            fassung: 1,
            stumm: false,
            gehalten: false,
            ton: None,
            seit: None,
        };
        let angebot = self.angebot(&r, "sendrecv");
        self.im_gespraech(Art::Einladen(r.nr), "INVITE", &r, angebot);
        // Antwortet die Box nicht, soll das nicht 32 Sekunden dauern.
        if let Some(v) = self.vorgaenge.last_mut() {
            v.ende = Instant::now() + Duration::from_secs(8);
        }
        self.ruf = Some(r);
        self.rufstand("");
    }

    fn angebot(&self, r: &Ruf, richtung: &str) -> String {
        let port = r.medien.as_ref().map_or(0, |m| m.port);
        sdp::schreiben(self.eigene(), port, r.fassung, &CODECS, Some(DTMF_PT), richtung)
    }

    fn vorlaeufig(&mut self, nr: u64, n: &Nachricht, code: u16) {
        if self.abgebrochen.iter().any(|r| r.nr == nr) {
            return self.abbrechen(nr);
        }
        let Some(mut r) = self.ruf.take_if(|r| r.nr == nr) else { return };
        if code > 100 {
            if let Some(g) = sdp::lesen(&n.inhalt) {
                r.ton = None;
                self.ton_verbinden(&mut r, g);
            } else if code == 180 && r.ton.is_none() && r.medien.as_ref().is_some_and(|m| m.codec().is_none()) {
                r.ton = Some(Dauerton::neu(self.geraete.lautsprecher.clone(), klang::freiton));
            }
            r.zustand = Zustand::Klingelt;
        }
        self.ruf = Some(r);
        self.rufstand("");
    }

    fn einladung_beantwortet(&mut self, nr: u64, v: &Vorgang, n: &Nachricht, code: u16) {
        let uebernehmen = |r: &mut Ruf| {
            r.fremd = n.feld("To").unwrap_or(&r.fremd).to_string();
            r.ziel = n.feld("Contact").map_or(r.ziel.clone(), |c| sip::uri(c).to_string());
            r.route = n.felder("Record-Route").map(String::from).collect();
            r.route.reverse();
        };
        if let Some(i) = self.abgebrochen.iter().position(|r| r.nr == nr) {
            // Abgehoben, während wir schon aufgelegt haben: annehmen und gleich beenden.
            let mut r = self.abgebrochen.remove(i);
            if code < 300 {
                uebernehmen(&mut r);
                self.ack_annahme(&r, v.cseq);
                self.im_gespraech(Art::Sonstiges, "BYE", &r, String::new());
            }
            return;
        }
        let Some(mut r) = self.ruf.take_if(|r| r.nr == nr) else { return };
        if code >= 300 {
            self.ruf = Some(r);
            let grund = match code {
                486 | 600 => "besetzt",
                603 => "abgelehnt",
                404 | 484 | 604 => "falsche_nummer",
                408 | 480 | 487 => "keine_antwort",
                401 | 403 | 407 => "nicht_erlaubt",
                488 | 606 => "codec",
                _ => "fehler",
            };
            eprintln!("Anruf abgewiesen mit {code}");
            self.ruf_beenden(grund);
            return;
        }
        uebernehmen(&mut r);
        r.ack = Some(self.ack_annahme(&r, v.cseq));
        r.ton = None;
        r.zustand = Zustand::Verbunden;
        r.seit = Some(Instant::now());
        if let Some(g) = sdp::lesen(&n.inhalt) {
            self.ton_verbinden(&mut r, g);
        }
        let hat_ton = r.medien.as_ref().is_some_and(|m| m.codec().is_some());
        self.ruf = Some(r);
        if hat_ton { self.rufstand("") } else { self.auflegen("codec") }
    }

    fn abbrechen(&mut self, nr: u64) {
        let Some(v) = self.vorgaenge.iter_mut().find(|v| v.art == Art::Einladen(nr)) else { return };
        v.ende = Instant::now() + FRIST;
        // Dieselbe Kennung wie das INVITE, sonst ordnet die Box es nicht zu.
        let (uri, cseq, branch) = (v.uri.clone(), v.cseq, v.branch.clone());
        let felder: Vec<_> =
            v.kopf.iter().filter(|(n, _)| ["From", "To", "Call-ID", "Route"].contains(&n.as_str())).cloned().collect();
        if self.vorgaenge.iter().any(|v| v.methode == "CANCEL" && v.branch == branch) {
            return;
        }
        let mut k = vec![self.via(&branch), kopf("Max-Forwards", "70"), kopf("CSeq", format!("{cseq} CANCEL"))];
        k.extend(felder);
        let bytes = sip::schreiben(&Start::Anfrage { methode: "CANCEL".into(), uri: uri.clone() }, &k, "");
        self.senden(&bytes);
        let jetzt = Instant::now();
        self.vorgaenge.push(Vorgang {
            art: Art::Sonstiges,
            methode: "CANCEL",
            uri,
            kopf: vec![],
            inhalt: String::new(),
            branch,
            cseq,
            mit_kennwort: true,
            vorlaeufig: false,
            bytes,
            naechste: jetzt + T1,
            abstand: T1,
            ende: jetzt + FRIST,
        });
    }

    // ---- Eingehende Anfragen ----------------------------------------------

    fn eingehend(&mut self, n: &Nachricht, methode: &str) {
        let call_id = n.feld("Call-ID").unwrap_or("").to_string();
        if call_id.is_empty() || n.feld("From").is_none() || n.feld("To").is_none() || n.cseq().is_none() {
            return;
        }
        let gehoert_dazu = self.ruf.as_ref().is_some_and(|r| r.call_id == call_id);
        let im_dialog = n.feld("To").is_some_and(|t| parameter(t, "tag").is_some());
        match methode {
            "INVITE" if gehoert_dazu && im_dialog => self.neu_verhandeln(n),
            "INVITE" if im_dialog => {
                self.antworten(n, 481, "Call/Transaction Does Not Exist", "", String::new());
            }
            "INVITE" => self.anruf_kommt(n, call_id, gehoert_dazu),
            "ACK" => {
                self.antworten.retain(|a| a.call_id != call_id);
                // Angebot erst in unserem 200, dann steht die Antwort im ACK.
                if gehoert_dazu
                    && let Some(g) = sdp::lesen(&n.inhalt) {
                        let mut r = self.ruf.take().unwrap();
                        self.ton_verbinden(&mut r, g);
                        self.ruf = Some(r);
                    }
            }
            "BYE" => {
                self.antworten(n, if gehoert_dazu { 200 } else { 481 }, if gehoert_dazu { "OK" } else { "Unknown Call" }, "", String::new());
                if gehoert_dazu {
                    self.ruf_beenden("aufgelegt");
                }
            }
            "CANCEL" => {
                self.antworten(n, 200, "OK", "", String::new());
                let klingelt = self.ruf.as_ref().is_some_and(|r| r.eingehend && r.zustand == Zustand::Klingelt);
                if gehoert_dazu && klingelt {
                    self.einladung_ablehnen(487, "Request Terminated");
                    // „Call completed elsewhere“: Jemand hat an einem anderen Telefon abgehoben.
                    let woanders = n.felder("Reason").any(|r| {
                        parameter(r, "cause") == Some("200") || r.to_ascii_lowercase().contains("elsewhere")
                    });
                    self.ruf_beenden(if woanders { "woanders" } else { "verpasst" });
                }
            }
            "UPDATE" if gehoert_dazu && !n.inhalt.is_empty() => self.neu_verhandeln(n),
            "OPTIONS" | "NOTIFY" | "INFO" | "UPDATE" | "MESSAGE" => {
                self.antworten(n, 200, "OK", &zufall(10), String::new());
            }
            _ => {
                self.antworten(n, 405, "Method Not Allowed", &zufall(10), String::new());
            }
        }
    }

    fn anruf_kommt(&mut self, n: &Nachricht, call_id: String, wiederholt: bool) {
        if let Some(a) = self.antworten.iter().find(|a| a.call_id == call_id) {
            return self.senden(&a.bytes.clone());
        }
        if wiederholt {
            let tag = self.ruf.as_ref().and_then(|r| parameter(&r.eigen, "tag")).unwrap_or("").to_string();
            self.antworten(n, 180, "Ringing", &tag, String::new());
            return;
        }
        let von = n.feld("From").unwrap_or("").to_string();
        let (name, nummer) = sip::name_und_nummer(&von);
        self.zaehler += 1;
        if self.ruf.is_some() {
            // Besetzt. Andere Telefone an der Box klingeln trotzdem weiter.
            self.antworten(n, 486, "Busy Here", &zufall(10), String::new());
            (self.aus)(json!({ "typ": "anruf", "id": self.zaehler, "eingehend": true, "zustand": "beendet",
                "grund": "anderes_gespraech", "nummer": nummer, "name": name, "dauer": 0 }));
            return;
        }
        if !n.inhalt.is_empty() && sdp::lesen(&n.inhalt).is_none() {
            self.antworten(n, 488, "Not Acceptable Here", &zufall(10), String::new());
            return;
        }
        let tag = zufall(10);
        self.antworten(n, 180, "Ringing", &tag, String::new());
        self.ruf = Some(Ruf {
            nr: self.zaehler,
            eingehend: true,
            zustand: Zustand::Klingelt,
            nummer,
            name,
            call_id,
            eigen: format!("{};tag={tag}", n.feld("To").unwrap_or("")),
            ziel: n.feld("Contact").map_or(sip::uri(&von), sip::uri).to_string(),
            fremd: von,
            route: n.felder("Record-Route").map(String::from).collect(),
            einladung: Some(n.clone()),
            ack: None,
            medien: None,
            fassung: 1,
            stumm: false,
            gehalten: false,
            ton: self.klingeln.then(|| Dauerton::neu(self.klingelgeraet.clone(), klang::klingelton)),
            seit: None,
        });
        self.rufstand("");
    }

    fn annehmen(&mut self) {
        let Some(mut r) = self.ruf.take_if(|r| r.eingehend && r.zustand == Zustand::Klingelt) else { return };
        r.ton = None;
        let einladung = r.einladung.take().expect("eingehender Ruf hat ein INVITE");
        let medien = Medien::neu();
        let tag = parameter(&r.eigen, "tag").unwrap_or("").to_string();
        match medien {
            Ok(m) => r.medien = Some(m),
            Err(e) => {
                self.antworten(&einladung, 500, "Server Internal Error", &tag, String::new());
                self.ruf = Some(r);
                self.fehler("netz", &e.to_string());
                self.ruf_beenden("fehler");
                return;
            }
        }
        let inhalt = match sdp::lesen(&einladung.inhalt) {
            Some(g) => {
                let s = self.sdp_antwort(&r, &g);
                self.ton_verbinden(&mut r, g);
                s
            }
            None => self.angebot(&r, "sendrecv"),
        };
        self.antworten(&einladung, 200, "OK", &tag, inhalt);
        r.zustand = Zustand::Verbunden;
        r.seit = Some(Instant::now());
        self.ruf = Some(r);
        self.rufstand("");
    }

    fn sdp_antwort(&self, r: &Ruf, g: &Gegenseite) -> String {
        let port = r.medien.as_ref().map_or(0, |m| m.port);
        let mut richtung = sdp::gespiegelt(g.richtung);
        if r.gehalten {
            richtung = if richtung == "sendrecv" { "sendonly" } else { "inactive" };
        }
        sdp::schreiben(self.eigene(), port, r.fassung, &[g.codec], g.dtmf_pt, richtung)
    }

    fn neu_verhandeln(&mut self, n: &Nachricht) {
        let Some(mut r) = self.ruf.take() else { return };
        r.fassung += 1;
        if let Some(c) = n.feld("Contact") {
            r.ziel = sip::uri(c).to_string();
        }
        if n.inhalt.is_empty() {
            let a = self.angebot(&r, if r.gehalten { "sendonly" } else { "sendrecv" });
            self.antworten(n, 200, "OK", "", a);
        } else if let Some(g) = sdp::lesen(&n.inhalt) {
            let a = self.sdp_antwort(&r, &g);
            self.antworten(n, 200, "OK", "", a);
            self.ton_verbinden(&mut r, g);
        } else {
            self.antworten(n, 488, "Not Acceptable Here", "", String::new());
        }
        self.ruf = Some(r);
        self.rufstand("");
    }

    fn einladung_ablehnen(&mut self, code: u16, grund: &str) {
        let Some(r) = &mut self.ruf else { return };
        let tag = parameter(&r.eigen, "tag").unwrap_or("").to_string();
        if let Some(e) = r.einladung.take() {
            self.antworten(&e, code, grund, &tag, String::new());
        }
    }

    // ---- Gespräch ---------------------------------------------------------

    fn ton_verbinden(&self, r: &mut Ruf, g: Gegenseite) {
        let tx = self.tx.clone();
        if let Some(m) = &mut r.medien {
            m.verbinden(g, &self.geraete, move |geraet| {
                let _ = tx.send(Ereignis::Geraetefehler(geraet.to_string()));
            });
        }
    }

    fn halten(&mut self, an: bool) {
        let Some(mut r) = self.ruf.take_if(|r| r.zustand == Zustand::Verbunden) else { return };
        let laeuft = self.vorgaenge.iter().any(|v| matches!(v.art, Art::Halten(..)));
        if r.gehalten != an && !laeuft {
            r.fassung += 1;
            let angebot = self.angebot(&r, if an { "sendonly" } else { "sendrecv" });
            self.im_gespraech(Art::Halten(r.nr, an), "INVITE", &r, angebot);
        }
        self.ruf = Some(r);
    }

    fn halten_beantwortet(&mut self, nr: u64, an: bool, v: &Vorgang, n: &Nachricht, code: u16) {
        let Some(mut r) = self.ruf.take_if(|r| r.nr == nr) else { return };
        if code < 300 {
            r.ack = Some(self.ack_annahme(&r, v.cseq));
            r.gehalten = an;
            if let Some(m) = &r.medien {
                m.steuer.gehalten.store(an, Relaxed);
            }
            if let Some(g) = sdp::lesen(&n.inhalt) {
                self.ton_verbinden(&mut r, g);
            }
        }
        self.ruf = Some(r);
        if code >= 300 {
            self.fehler("halten", "");
        }
        self.rufstand("");
    }

    /// Beendet von unserer Seite, egal in welchem Zustand das Gespräch ist.
    fn auflegen(&mut self, grund: &str) {
        let Some(r) = &self.ruf else { return };
        match (r.zustand, r.eingehend) {
            (Zustand::Verbunden, _) => {
                let r = self.ruf.take().unwrap();
                self.im_gespraech(Art::Sonstiges, "BYE", &r, String::new());
                self.ruf = Some(r);
                self.ruf_beenden(grund);
            }
            (_, true) => {
                self.einladung_ablehnen(486, "Busy Here");
                self.ruf_beenden(if grund == "aufgelegt" { "abgelehnt" } else { grund });
            }
            (_, false) => {
                let nr = r.nr;
                let beantwortet = self.vorgaenge.iter().any(|v| v.art == Art::Einladen(nr) && v.vorlaeufig);
                if let Some(mut r) = self.ruf_beenden(grund) {
                    r.medien = None;
                    self.abgebrochen.push(r);
                }
                // Vor der ersten Antwort darf noch kein CANCEL kommen, dann holt es `vorlaeufig` nach.
                if beantwortet {
                    self.abbrechen(nr);
                }
            }
        }
    }

    fn ruf_beenden(&mut self, grund: &str) -> Option<Ruf> {
        self.rufstand(grund);
        let mut r = self.ruf.take()?;
        r.ton = None;
        if let Some(m) = &r.medien {
            let s = &m.steuer;
            eprintln!("Gespräch beendet: {grund}, RTP {} gesendet, {} empfangen", s.gesendet.load(Relaxed), s.empfangen.load(Relaxed));
        }
        Some(r)
    }

    // ---- Meldungen an Thunderbird -----------------------------------------

    fn kontostand(&self, zustand: &str, grund: &str) {
        (self.aus)(json!({ "typ": "konto", "zustand": zustand, "grund": grund }));
    }

    fn fehler(&self, grund: &str, einzelheit: &str) {
        (self.aus)(json!({ "typ": "fehler", "grund": grund, "einzelheit": einzelheit }));
    }

    /// Meldet das laufende Gespräch. Mit `grund` gilt es als beendet.
    fn rufstand(&self, grund: &str) {
        let Some(r) = &self.ruf else { return };
        let zustand = match r.zustand {
            _ if !grund.is_empty() => "beendet",
            Zustand::Waehlt => "waehlt",
            Zustand::Klingelt => "klingelt",
            Zustand::Verbunden => "verbunden",
        };
        (self.aus)(json!({
            "typ": "anruf", "id": r.nr, "eingehend": r.eingehend, "zustand": zustand, "grund": grund,
            "nummer": r.nummer, "name": r.name, "stumm": r.stumm, "gehalten": r.gehalten,
            "hd": r.medien.as_ref().and_then(|m| m.codec()) == Some(Codec::G722),
            "dauer": r.seit.map_or(0, |s| s.elapsed().as_secs()),
        }));
    }
}

fn dialogfelder(r: &Ruf) -> Vec<(String, String)> {
    let mut k = vec![kopf("From", r.eigen.clone()), kopf("To", r.fremd.clone()), kopf("Call-ID", r.call_id.clone())];
    k.extend(r.route.iter().map(|w| kopf("Route", w.clone())));
    k
}

fn eigene_adresse(box_: SocketAddr) -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect(box_).ok()?;
    Some(s.local_addr().ok()?.ip())
}

fn aufloesen(server: &str) -> Result<(SocketAddr, IpAddr), &'static str> {
    let (host, port) = match server.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "eingaben")?),
        None => (server, 5060),
    };
    let adresse =
        (host, port).to_socket_addrs().ok().and_then(|mut a| a.find(SocketAddr::is_ipv4)).ok_or("name_unbekannt")?;
    // fritz.box gibt es auch als fremde Adresse im Internet. Ohne die Box als
    // DNS-Server (VPN, privates DNS) ginge die Anmeldung sonst an Unbekannte.
    let IpAddr::V4(ip) = adresse.ip() else { return Err("name_unbekannt") };
    let box_name = host.eq_ignore_ascii_case("fritz.box") || host.to_ascii_lowercase().ends_with(".fritz.box");
    if box_name && !(ip.is_private() || ip.is_loopback() || ip.is_link_local()) {
        return Err("fremde_box");
    }
    Ok((adresse, eigene_adresse(adresse).ok_or("nicht_erreichbar")?))
}
