//! Sprachübertragung eines Gesprächs: RTP, Jitter-Puffer, Echounterdrückung.

use crate::klang::{self, BLOCK, Dekodierer, Kodierer, PAKET};
use crate::sdp::{Codec, Gegenseite};
use crate::ton::{self, Wahl};
use aec3::nodes::audio::AudioFormat;
use aec3::pipelines::linear::{self, LinearPipeline};
use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

#[derive(Default)]
pub struct Steuer {
    pub stumm: AtomicBool,
    pub gehalten: AtomicBool,
    pub gesendet: AtomicU64,
    pub empfangen: AtomicU64,
    gegenseite: Mutex<Option<Gegenseite>>,
    ziffern: Mutex<VecDeque<char>>,
}

pub struct Medien {
    pub port: u16,
    pub steuer: Arc<Steuer>,
    sock: Arc<UdpSocket>,
    stopp: Arc<AtomicBool>,
    mikrofon: Arc<Wahl>,
    lautsprecher: Arc<Wahl>,
    laeuft: bool,
}

pub struct Geraete {
    pub mikrofon: String,
    pub lautsprecher: String,
    pub echo: bool,
}

impl Medien {
    /// Reserviert den Port. Ton fließt erst nach [`Medien::verbinden`].
    pub fn neu() -> io::Result<Medien> {
        let mut fehler = None;
        for _ in 0..50 {
            let z = u16::from_str_radix(&crate::sip::zufall(4), 16).unwrap_or(0);
            let port = 16_384 + (z % 8_192) * 2;
            match UdpSocket::bind(("0.0.0.0", port)) {
                Ok(sock) => {
                    sock.set_read_timeout(Some(Duration::from_millis(200)))?;
                    return Ok(Medien {
                        port,
                        steuer: Arc::default(),
                        sock: Arc::new(sock),
                        stopp: Arc::default(),
                        mikrofon: Arc::default(),
                        lautsprecher: Arc::default(),
                        laeuft: false,
                    });
                }
                Err(e) => fehler = Some(e),
            }
        }
        Err(fehler.unwrap())
    }

    pub fn ziffer(&self, z: char) {
        self.steuer.ziffern.lock().unwrap().push_back(z);
    }

    pub fn codec(&self) -> Option<Codec> {
        self.steuer.gegenseite.lock().unwrap().as_ref().map(|g| g.codec)
    }

    /// Wechselt Mikrofon und Lautsprecher, auch mitten im Gespräch.
    pub fn geraete_setzen(&self, g: &Geraete) {
        self.mikrofon.setzen(&g.mikrofon);
        self.lautsprecher.setzen(&g.lautsprecher);
    }

    /// Setzt die Gegenseite und startet beim ersten Mal die Übertragung.
    pub fn verbinden(&mut self, g: Gegenseite, geraete: &Geraete, melden: impl Fn(&str) + Send + Clone + 'static) {
        *self.steuer.gegenseite.lock().unwrap() = Some(g);
        if std::mem::replace(&mut self.laeuft, true) {
            return;
        }
        self.geraete_setzen(geraete);
        let puffer = Arc::new(Mutex::new(Jitter::default()));
        // Was der Lautsprecher spielt, braucht die Echounterdrückung als Vergleich.
        let (echo_tx, echo_rx) = mpsc::sync_channel::<[f32; BLOCK]>(64);

        let (sock, steuer, stopp, p) = (self.sock.clone(), self.steuer.clone(), self.stopp.clone(), puffer.clone());
        std::thread::spawn(move || empfangen(&sock, &steuer, &stopp, &p));

        let (steuer, stopp, id, m) =
            (self.steuer.clone(), self.stopp.clone(), self.lautsprecher.clone(), melden.clone());
        let mut echo_tx = geraete.echo.then_some(echo_tx);
        std::thread::spawn(move || {
            let mut quelle = Wiedergabe::neu(puffer);
            let mut block: Vec<f32> = Vec::with_capacity(BLOCK);
            ton::wiedergabe(&id, stopp, m, |aus| {
                quelle.fuellen(aus);
                if steuer.gehalten.load(Relaxed) {
                    aus.fill(0);
                }
                if let Some(tx) = &mut echo_tx {
                    for &s in aus.iter() {
                        block.push(s as f32 / 32_768.0);
                        if block.len() == BLOCK {
                            let _ = tx.try_send(block[..].try_into().unwrap());
                            block.clear();
                        }
                    }
                }
            });
        });

        let (steuer, stopp, sock, id) =
            (self.steuer.clone(), self.stopp.clone(), self.sock.clone(), self.mikrofon.clone());
        let echo = geraete.echo;
        std::thread::spawn(move || {
            let mut filter = if echo { Echofilter::neu() } else { None };
            let mut sender = Sender::neu(sock, steuer);
            let mut rest: Vec<i16> = Vec::new();
            ton::aufnahme(&id, stopp, melden, |ein| {
                rest.extend_from_slice(ein);
                let mut genutzt = 0;
                for block in rest.as_chunks_mut::<BLOCK>().0 {
                    if let Some(f) = &mut filter {
                        while let Ok(v) = echo_rx.try_recv() {
                            f.gespielt(&v);
                        }
                        f.bereinigen(block);
                    }
                    sender.block(block);
                    genutzt += BLOCK;
                }
                rest.drain(..genutzt);
            });
        });
    }
}

impl Drop for Medien {
    fn drop(&mut self) {
        self.stopp.store(true, Relaxed);
    }
}

/// WebRTC-Kette: Hochpass, Echo- und Rauschunterdrückung, Pegelanpassung.
struct Echofilter(LinearPipeline);

impl Echofilter {
    fn neu() -> Option<Echofilter> {
        let f = AudioFormat::ten_ms(klang::RATE as u32, 1);
        linear::builder(f, f).build().map(Echofilter).map_err(|e| eprintln!("Echounterdrückung: {e:?}")).ok()
    }

    fn gespielt(&mut self, block: &[f32]) {
        let _ = self.0.handle_render_frame(block);
    }

    fn bereinigen(&mut self, block: &mut [i16]) {
        let mut ein = [0.0f32; BLOCK];
        let mut aus = [0.0f32; BLOCK];
        ein.iter_mut().zip(block.iter()).for_each(|(e, b)| *e = *b as f32 / 32_768.0);
        if matches!(self.0.process_capture_frame(&ein, &mut aus), Ok(true)) {
            block.iter_mut().zip(&aus).for_each(|(b, a)| *b = (a * 32_768.0).clamp(-32_768.0, 32_767.0) as i16);
        }
    }
}

fn empfangen(sock: &UdpSocket, steuer: &Steuer, stopp: &AtomicBool, puffer: &Mutex<Jitter>) {
    let mut b = [0u8; 2048];
    while !stopp.load(Relaxed) {
        let Ok((n, von)) = sock.recv_from(&mut b) else { continue };
        // Nur Ton von der ausgehandelten Gegenseite annehmen.
        if steuer.gegenseite.lock().unwrap().as_ref().is_none_or(|g| g.ziel.ip() != von.ip()) {
            continue;
        }
        if let Some((codec, seq, daten)) = rtp_lesen(&b[..n]) {
            steuer.empfangen.fetch_add(1, Relaxed);
            puffer.lock().unwrap().hinein(seq, codec, daten.to_vec());
        }
    }
}

fn rtp_lesen(b: &[u8]) -> Option<(Codec, u16, &[u8])> {
    if b.len() < 12 || b[0] >> 6 != 2 {
        return None;
    }
    let codec = Codec::aus_pt(b[1] & 0x7f)?;
    let mut anfang = 12 + 4 * (b[0] & 0x0f) as usize;
    if b[0] & 0x10 != 0 {
        let laenge = b.get(anfang + 2..anfang + 4)?;
        anfang += 4 + 4 * u16::from_be_bytes([laenge[0], laenge[1]]) as usize;
    }
    let mut ende = b.len();
    if b[0] & 0x20 != 0 {
        ende = ende.checked_sub(*b.last()? as usize)?;
    }
    let daten = b.get(anfang..ende)?;
    (!daten.is_empty()).then(|| (codec, u16::from_be_bytes([b[2], b[3]]), daten))
}

#[derive(Debug, PartialEq)]
enum Naechstes {
    Paket(Codec, Vec<u8>),
    Verloren,
    Leer,
}

/// Gleicht schwankende Laufzeiten aus. Die Tiefe wächst bei Aussetzern und
/// schrumpft wieder, wenn die Leitung ruhig ist.
struct Jitter {
    pakete: BTreeMap<i64, (Codec, Vec<u8>)>,
    hoechste: Option<i64>,
    naechste: i64,
    fuellt: bool,
    tiefe: usize,
    ruhig: u32,
}

impl Default for Jitter {
    fn default() -> Self {
        Jitter { pakete: BTreeMap::new(), hoechste: None, naechste: 0, fuellt: true, tiefe: Self::MIN, ruhig: 0 }
    }
}

impl Jitter {
    const MIN: usize = 2;
    const MAX: usize = 8;

    fn hinein(&mut self, seq: u16, codec: Codec, daten: Vec<u8>) {
        let n = match self.hoechste {
            None => seq as i64,
            Some(h) => h + seq.wrapping_sub(h as u16) as i16 as i64,
        };
        // Großer Sprung: Die Gegenseite hat neu angefangen.
        if self.hoechste.is_none_or(|h| (n - h).abs() > 500) {
            self.pakete.clear();
            self.hoechste = Some(n);
            self.naechste = n;
            self.fuellt = true;
        } else if n < self.naechste {
            if !self.fuellt || !self.pakete.is_empty() {
                return; // zu spät
            }
            self.naechste = n;
        }
        self.hoechste = self.hoechste.max(Some(n));
        self.pakete.insert(n, (codec, daten));
    }

    fn heraus(&mut self) -> Naechstes {
        if self.fuellt {
            if self.pakete.len() < self.tiefe {
                return Naechstes::Leer;
            }
            self.fuellt = false;
            self.naechste = *self.pakete.keys().next().unwrap();
        }
        // Stau oder ungleiche Uhren: aufholen statt immer später werden.
        while self.pakete.len() > self.tiefe + 4 {
            let (n, _) = self.pakete.pop_first().unwrap();
            self.naechste = n + 1;
        }
        if let Some((codec, daten)) = self.pakete.remove(&self.naechste) {
            self.naechste += 1;
            self.ruhig += 1;
            if self.ruhig > 1_000 && self.tiefe > Self::MIN {
                self.tiefe -= 1;
                self.ruhig = 0;
            }
            return Naechstes::Paket(codec, daten);
        }
        if self.pakete.is_empty() {
            self.fuellt = true;
            self.ruhig = 0;
            self.tiefe = (self.tiefe + 1).min(Self::MAX);
            return Naechstes::Leer;
        }
        self.naechste += 1;
        Naechstes::Verloren
    }
}

struct Wiedergabe {
    puffer: Arc<Mutex<Jitter>>,
    dekodierer: Dekodierer,
    vorrat: VecDeque<i16>,
    letztes: Vec<i16>,
    ersatz: u32,
}

impl Wiedergabe {
    fn neu(puffer: Arc<Mutex<Jitter>>) -> Self {
        Wiedergabe { puffer, dekodierer: Dekodierer::default(), vorrat: VecDeque::new(), letztes: vec![], ersatz: 0 }
    }

    fn fuellen(&mut self, aus: &mut [i16]) {
        while self.vorrat.len() < aus.len() {
            let naechstes = self.puffer.lock().unwrap().heraus();
            match naechstes {
                Naechstes::Paket(codec, daten) => {
                    self.letztes = self.dekodierer.dekodieren(codec, &daten);
                    self.ersatz = 0;
                    self.vorrat.extend(&self.letztes);
                }
                // Lücke mit dem leiser werdenden letzten Stück überbrücken
                _ if self.ersatz < 3 && !self.letztes.is_empty() => {
                    self.ersatz += 1;
                    self.letztes.iter_mut().for_each(|s| *s /= 2);
                    self.vorrat.extend(&self.letztes);
                }
                Naechstes::Verloren => self.vorrat.extend([0; PAKET]),
                // Nur so viel Stille wie nötig, damit der Ton danach nicht später kommt
                Naechstes::Leer => self.vorrat.resize(aus.len(), 0),
            }
        }
        aus.iter_mut().for_each(|a| *a = self.vorrat.pop_front().unwrap());
    }
}

struct Taste {
    code: u8,
    zeichen: char,
    schritt: u16,
    zeit: u32,
}

struct Sender {
    sock: Arc<UdpSocket>,
    steuer: Arc<Steuer>,
    kodierer: Kodierer,
    pcm: Vec<i16>,
    seq: u16,
    zeit: u32,
    ssrc: u32,
    taste: Option<Taste>,
    pause: u8,
}

impl Sender {
    fn neu(sock: Arc<UdpSocket>, steuer: Arc<Steuer>) -> Self {
        let z = u64::from_str_radix(&crate::sip::zufall(16), 16).unwrap_or(1);
        Sender {
            sock,
            steuer,
            kodierer: Kodierer::neu(Codec::Pcma),
            pcm: Vec::with_capacity(PAKET),
            seq: (z >> 48) as u16 & 0x7fff,
            zeit: (z >> 32) as u32,
            ssrc: z as u32,
            taste: None,
            pause: 0,
        }
    }

    fn block(&mut self, block: &[i16]) {
        self.pcm.extend_from_slice(block);
        if self.pcm.len() >= PAKET {
            self.paket();
            self.pcm.clear();
        }
    }

    fn paket(&mut self) {
        let Some(g) = self.steuer.gegenseite.lock().unwrap().clone() else { return };
        self.zeit = self.zeit.wrapping_add(160);
        if g.richtung == "inactive" || g.richtung == "sendonly" {
            return;
        }
        if self.kodierer.codec() != g.codec {
            self.kodierer = Kodierer::neu(g.codec);
        }
        if self.taste.is_none() && self.pause == 0 {
            self.taste = self.steuer.ziffern.lock().unwrap().pop_front().and_then(|zeichen| {
                let code = "0123456789*#".find(zeichen)? as u8;
                Some(Taste { code, zeichen, schritt: 0, zeit: self.zeit })
            });
        }
        self.pause = self.pause.saturating_sub(1);
        if let Some(mut t) = self.taste.take() {
            t.schritt += 1;
            let fertig = match g.dtmf_pt {
                Some(pt) => {
                    // RFC 4733: acht Pakete Ton, dann dreimal das Ende
                    let ende = t.schritt > 8;
                    let dauer = t.schritt.min(8) * 160;
                    let daten = [t.code, if ende { 0x8a } else { 0x0a }, (dauer >> 8) as u8, dauer as u8];
                    self.senden(&g, pt, t.schritt == 1, t.zeit, &daten);
                    t.schritt >= 11
                }
                None => {
                    let n = (t.schritt as u64 - 1) * PAKET as u64;
                    let pcm: Vec<i16> = (0..PAKET as u64).map(|i| klang::mfv(t.zeichen, n + i)).collect();
                    let daten = self.kodierer.kodieren(&pcm);
                    self.senden(&g, g.codec.pt(), false, self.zeit, &daten);
                    t.schritt >= 8
                }
            };
            if fertig {
                self.pause = 4;
            } else {
                self.taste = Some(t);
            }
            return;
        }
        if self.steuer.stumm.load(Relaxed) || self.steuer.gehalten.load(Relaxed) {
            self.pcm.fill(0);
        }
        let daten = self.kodierer.kodieren(&self.pcm);
        self.senden(&g, g.codec.pt(), false, self.zeit, &daten);
    }

    fn senden(&mut self, g: &Gegenseite, pt: u8, marke: bool, zeit: u32, daten: &[u8]) {
        let mut b = Vec::with_capacity(12 + daten.len());
        b.extend([0x80, pt | if marke { 0x80 } else { 0 }]);
        b.extend(self.seq.to_be_bytes());
        b.extend(zeit.to_be_bytes());
        b.extend(self.ssrc.to_be_bytes());
        b.extend(daten);
        self.seq = self.seq.wrapping_add(1);
        if self.sock.send_to(&b, g.ziel).is_ok() {
            self.steuer.gesendet.fetch_add(1, Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(n: u8) -> Vec<u8> {
        vec![n]
    }

    #[test]
    fn jitter_sortiert_und_erkennt_verlust() {
        let mut j = Jitter::default();
        assert_eq!(j.heraus(), Naechstes::Leer);
        j.hinein(65_535, Codec::Pcma, p(1));
        j.hinein(1, Codec::Pcma, p(3)); // Überlauf und vertauscht
        j.hinein(0, Codec::Pcma, p(2));
        j.hinein(3, Codec::Pcma, p(5)); // Nr. 2 fehlt
        for erwartet in [1, 2, 3] {
            assert_eq!(j.heraus(), Naechstes::Paket(Codec::Pcma, p(erwartet)));
        }
        assert_eq!(j.heraus(), Naechstes::Verloren);
        assert_eq!(j.heraus(), Naechstes::Paket(Codec::Pcma, p(5)));
        assert_eq!(j.heraus(), Naechstes::Leer);
    }

    #[test]
    fn jitter_holt_stau_auf_und_uebersteht_neustart() {
        let mut j = Jitter::default();
        for n in 0..50 {
            j.hinein(n, Codec::Pcma, p(n as u8));
        }
        assert_eq!(j.heraus(), Naechstes::Paket(Codec::Pcma, p(44)));
        j.hinein(30_000, Codec::G722, p(200));
        j.hinein(30_001, Codec::G722, p(201));
        assert_eq!(j.heraus(), Naechstes::Paket(Codec::G722, p(200)));
    }

    #[test]
    fn kaputte_rtp_pakete() {
        assert!(rtp_lesen(&[]).is_none());
        assert!(rtp_lesen(&[0x80; 12]).is_none());
        assert!(rtp_lesen(&[0x9f, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]).is_none());
        assert!(rtp_lesen(&[0xa0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255]).is_none());
        assert_eq!(rtp_lesen(&[0x80, 8, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 1]), Some((Codec::Pcma, 7, &[1u8][..])));
    }

    /// Rauschen als Gegenstimme, 60 ms später leiser im Mikrofon.
    #[test]
    fn echo_wird_unterdrueckt() {
        let mut f = Echofilter::neu().unwrap();
        let mut z = 1u32;
        let mut gespielt: VecDeque<f32> = VecDeque::from(vec![0.0; 960]);
        let (mut vorher, mut nachher) = (0.0f64, 0.0f64);
        for n in 0..1000 {
            let block: [f32; BLOCK] = std::array::from_fn(|_| {
                z = z.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (z >> 16) as f32 / 65_536.0 * 0.4 - 0.2
            });
            f.gespielt(&block);
            gespielt.extend(block);
            let mut mikro: Vec<i16> = (0..BLOCK).map(|_| (gespielt.pop_front().unwrap() * 0.3 * 32_768.0) as i16).collect();
            let e = |b: &[i16]| b.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
            let v = e(&mikro);
            f.bereinigen(&mut mikro);
            if n >= 500 {
                vorher += v;
                nachher += e(&mikro);
            }
        }
        let db = 10.0 * (vorher / nachher.max(1.0)).log10();
        println!("Echo um {db:.1} dB gesenkt");
        assert!(db > 20.0, "nur {db:.1} dB");
    }
}
