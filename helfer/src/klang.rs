//! Signalverarbeitung: Codecs, Umrechnung der Abtastrate, Ruftöne.
//! Intern läuft alles mit 16 kHz mono.

use crate::sdp::Codec;
use ezk_g722::libg722::{Bitrate, decoder::Decoder, encoder::Encoder};
use std::f32::consts::PI;

pub const RATE: usize = 16_000;
/// 10 ms, die Einheit der Echounterdrückung
pub const BLOCK: usize = 160;
/// 20 ms, ein RTP-Paket
pub const PAKET: usize = 320;

fn alaw(s: i16) -> u8 {
    let vorzeichen = if s >= 0 { 0x80 } else { 0 };
    let b = (if s < 0 { !s } else { s }) as u16 >> 3; // 12 Bit Betrag
    let b = b.min(0xfff);
    let wert = if b < 32 {
        b >> 1
    } else {
        let e = 15 - b.leading_zeros() as u16 - 4; // 1..=7
        (e << 4) | ((b >> e) & 0x0f)
    };
    (wert as u8 | vorzeichen) ^ 0x55
}

fn alaw_zurueck(c: u8) -> i16 {
    let c = c ^ 0x55;
    let e = (c >> 4) & 7;
    let m = (c & 0x0f) as i32;
    let b = if e == 0 { (m << 4) + 8 } else { ((m << 4) + 0x108) << (e - 1) };
    (if c & 0x80 != 0 { b } else { -b }) as i16
}

fn ulaw(s: i16) -> u8 {
    let vorzeichen = if s < 0 { 0x80 } else { 0 };
    let b = (s as i32).abs().min(32_635) + 0x84;
    let e = 31 - b.leading_zeros() as i32 - 7;
    let m = (b >> (e + 3)) & 0x0f;
    !(vorzeichen | ((e as u8) << 4) | m as u8)
}

fn ulaw_zurueck(c: u8) -> i16 {
    let c = !c;
    let e = (c >> 4) & 7;
    let b = (((((c & 0x0f) as i32) << 3) + 0x84) << e) - 0x84;
    (if c & 0x80 != 0 { -b } else { b }) as i16
}

const FIR: usize = 47;

/// Tiefpass bei 3,6 kHz für den Wechsel zwischen 8 und 16 kHz.
struct Tiefpass {
    h: [f32; FIR],
    z: [f32; FIR],
    i: usize,
}

impl Tiefpass {
    fn neu() -> Self {
        let mut h = [0.0; FIR];
        let mitte = (FIR / 2) as f32;
        let g = 3_600.0 / RATE as f32;
        for (n, w) in h.iter_mut().enumerate() {
            let x = n as f32 - mitte;
            let sinc = if x == 0.0 { 2.0 * g } else { (2.0 * PI * g * x).sin() / (PI * x) };
            *w = sinc * (0.54 - 0.46 * (2.0 * PI * n as f32 / (FIR - 1) as f32).cos());
        }
        let summe: f32 = h.iter().sum();
        h.iter_mut().for_each(|w| *w /= summe);
        Tiefpass { h, z: [0.0; FIR], i: 0 }
    }

    fn hinein(&mut self, x: f32) {
        self.i = (self.i + FIR - 1) % FIR;
        self.z[self.i] = x;
    }

    fn wert(&self) -> f32 {
        let (a, b) = self.z.split_at(self.i);
        b.iter().chain(a).zip(&self.h).map(|(z, h)| z * h).sum()
    }
}

fn i16_aus(x: f32) -> i16 {
    x.round().clamp(-32_768.0, 32_767.0) as i16
}

pub struct Kodierer {
    codec: Codec,
    tp: Tiefpass,
    g722: Encoder,
}

impl Kodierer {
    pub fn neu(codec: Codec) -> Self {
        Kodierer { codec, tp: Tiefpass::neu(), g722: Encoder::new(Bitrate::Mode1_64000, false, false) }
    }

    pub fn codec(&self) -> Codec {
        self.codec
    }

    pub fn kodieren(&mut self, pcm: &[i16]) -> Vec<u8> {
        if self.codec == Codec::G722 {
            return self.g722.encode(pcm);
        }
        let f = if self.codec == Codec::Pcma { alaw } else { ulaw };
        let mut aus = Vec::with_capacity(pcm.len() / 2);
        for paar in pcm.as_chunks::<2>().0 {
            self.tp.hinein(paar[0] as f32);
            aus.push(f(i16_aus(self.tp.wert())));
            self.tp.hinein(paar[1] as f32);
        }
        aus
    }
}

pub struct Dekodierer {
    tp: Tiefpass,
    g722: Decoder,
}

impl Default for Dekodierer {
    fn default() -> Self {
        Dekodierer { tp: Tiefpass::neu(), g722: Decoder::new(Bitrate::Mode1_64000, false, false) }
    }
}

impl Dekodierer {
    pub fn dekodieren(&mut self, codec: Codec, daten: &[u8]) -> Vec<i16> {
        if codec == Codec::G722 {
            return self.g722.decode(daten);
        }
        let f = if codec == Codec::Pcma { alaw_zurueck } else { ulaw_zurueck };
        let mut aus = Vec::with_capacity(daten.len() * 2);
        for &c in daten {
            self.tp.hinein(f(c) as f32 * 2.0);
            aus.push(i16_aus(self.tp.wert()));
            self.tp.hinein(0.0);
            aus.push(i16_aus(self.tp.wert()));
        }
        aus
    }
}

fn sinus(freq: f32, n: u64) -> f32 {
    // Phase in doppelter Genauigkeit, damit lange Töne sauber bleiben
    let p = (freq as f64 * n as f64 / RATE as f64).fract();
    (p as f32 * 2.0 * PI).sin()
}

/// Deutscher Freiton: 425 Hz, eine Sekunde an, vier aus.
pub fn freiton(n: u64) -> i16 {
    if n % (5 * RATE as u64) < RATE as u64 { (sinus(425.0, n) * 3_000.0) as i16 } else { 0 }
}

/// Eigener Klingelton: ein aufsteigender Dreiklang, zweimal, dann Pause.
pub fn klingelton(n: u64) -> i16 {
    const NOTEN: [f32; 4] = [659.26, 783.99, 987.77, 1318.51];
    const NOTE: u64 = RATE as u64 * 13 / 100;
    let n = n % (RATE as u64 * 3);
    let durchlauf = n % (RATE as u64 * 8 / 10);
    if n >= RATE as u64 * 16 / 10 {
        return 0;
    }
    let mut s = 0.0;
    for (i, f) in NOTEN.iter().enumerate() {
        let beginn = i as u64 * NOTE;
        if durchlauf >= beginn {
            let t = (durchlauf - beginn) as f32 / RATE as f32;
            let huelle = (t * 200.0).min(1.0) * (-t * 7.0).exp();
            // zum Ende des Durchlaufs ausblenden, sonst knackt es
            let rest = ((RATE as u64 * 8 / 10 - durchlauf) as f32 / 800.0).min(1.0);
            let k = durchlauf - beginn;
            s += huelle * rest * (sinus(*f, k) + 0.25 * sinus(*f * 2.0, k));
        }
    }
    (s * 6_500.0).clamp(-32_000.0, 32_000.0) as i16
}

/// Zwei Töne einer Wähltaste, für Gegenstellen ohne RFC 4733.
pub fn mfv(ziffer: char, n: u64) -> i16 {
    let (r, s) = match ziffer {
        '1' => (697.0, 1209.0),
        '2' => (697.0, 1336.0),
        '3' => (697.0, 1477.0),
        '4' => (770.0, 1209.0),
        '5' => (770.0, 1336.0),
        '6' => (770.0, 1477.0),
        '7' => (852.0, 1209.0),
        '8' => (852.0, 1336.0),
        '9' => (852.0, 1477.0),
        '*' => (941.0, 1209.0),
        '0' => (941.0, 1336.0),
        '#' => (941.0, 1477.0),
        _ => return 0,
    };
    ((sinus(r, n) + sinus(s, n)) * 6_000.0) as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g711_bekannte_werte() {
        assert_eq!((alaw(0), ulaw(0)), (0xd5, 0xff));
        assert_eq!((alaw(32_767), alaw(-32_768)), (0xaa, 0x2a));
        assert_eq!((ulaw(32_767), ulaw(-32_768)), (0x80, 0x00));
        // Jeder Codewert muss sich selbst wieder ergeben.
        for c in 0..=255u8 {
            assert_eq!(alaw(alaw_zurueck(c)), c, "A-law {c:#x}");
            if c != 0x7f {
                assert_eq!(ulaw(ulaw_zurueck(c)), c, "µ-law {c:#x}");
            }
        }
    }

    /// Ein Ton muss nach Hin- und Rückweg gleich laut und kaum verrauscht sein.
    #[test]
    fn codecs_erhalten_den_ton() {
        for codec in [Codec::Pcma, Codec::Pcmu, Codec::G722] {
            let (mut k, mut d) = (Kodierer::neu(codec), Dekodierer::default());
            let mut aus = Vec::new();
            for p in 0..50u64 {
                let ein: Vec<i16> = (0..PAKET as u64).map(|i| (sinus(1000.0, p * PAKET as u64 + i) * 8000.0) as i16).collect();
                let b = k.kodieren(&ein);
                assert_eq!(b.len(), 160);
                aus.extend(d.dekodieren(codec, &b));
            }
            assert_eq!(aus.len(), 50 * PAKET);
            // Anteil bei 1 kHz gegen die Gesamtleistung
            let teil = &aus[RATE / 2..RATE / 2 + 8000];
            let (mut re, mut im, mut ges) = (0.0f64, 0.0f64, 0.0f64);
            for (i, &x) in teil.iter().enumerate() {
                let w = 2.0 * std::f64::consts::PI * 1000.0 * i as f64 / RATE as f64;
                re += x as f64 * w.cos();
                im += x as f64 * w.sin();
                ges += (x as f64).powi(2);
            }
            let ton = 2.0 * (re * re + im * im) / teil.len() as f64;
            let amplitude = (2.0 * ges / teil.len() as f64).sqrt();
            assert!((7000.0..9000.0).contains(&amplitude), "{codec:?}: {amplitude}");
            let abstand = 10.0 * (ton / (ges - ton)).log10();
            assert!(abstand > 25.0, "{codec:?}: nur {abstand:.1} dB Rauschabstand");
        }
    }
}
