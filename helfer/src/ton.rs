//! Zugriff auf Mikrofon und Lautsprecher über WASAPI.
//!
//! Windows rechnet selbst auf 16 kHz mono um. Fällt ein Gerät aus (Headset
//! abgezogen), läuft das Gespräch mit Stille weiter, bis wieder eines da ist.

use crate::klang::{BLOCK, RATE};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wasapi::{
    AudioClient, AudioClientProperties, DeviceEnumerator, Direction, Role, SampleType, StreamCategory, StreamMode,
    WaveFormat,
};

type Ergebnis<T> = Result<T, Box<dyn std::error::Error>>;

/// Das gewählte Gerät, auch während des Gesprächs änderbar. Leer heißt Standard von Windows.
#[derive(Default)]
pub struct Wahl(Mutex<Arc<str>>);

impl Wahl {
    pub fn neu(id: &str) -> Wahl {
        Wahl(Mutex::new(id.into()))
    }

    pub fn setzen(&self, id: &str) {
        let mut alt = self.0.lock().unwrap();
        // Dasselbe Gerät noch einmal zu wählen soll den Ton nicht unterbrechen.
        if **alt != *id {
            *alt = id.into();
        }
    }

    fn lesen(&self) -> Arc<str> {
        self.0.lock().unwrap().clone()
    }

    fn gilt(&self, id: &Arc<str>) -> bool {
        Arc::ptr_eq(&self.0.lock().unwrap(), id)
    }
}

/// Für Tests: Sinuston statt Mikrofon, kein Lautsprecher. Das Mikrofon „stille“ liefert nichts.
fn virtuell() -> bool {
    std::env::var_os("TELEFON_TON").is_some_and(|w| w == "virtuell")
}

fn oeffnen(id: &str, richtung: Direction) -> Ergebnis<AudioClient> {
    let liste = DeviceEnumerator::new()?;
    let gewaehlt = if id.is_empty() { None } else { liste.get_device(id).ok() };
    let geraet = match gewaehlt {
        Some(g) => g,
        None => liste.get_default_device_for_role(richtung, Role::Communications)?,
    };
    let mut client = geraet.get_iaudioclient()?;
    // Als Gespräch kennzeichnen, damit Windows andere Töne leiser stellt.
    let _ = client.set_properties(AudioClientProperties::new().set_category(StreamCategory::Communications));
    let format = WaveFormat::new(16, 16, SampleType::Int, RATE, 1, None);
    let art = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 300_000 };
    client.initialize_client(&format, richtung, art, None)?;
    Ok(client)
}

fn takt(dauer: Option<Duration>, stopp: &AtomicBool, mut f: impl FnMut(u64)) {
    let beginn = Instant::now();
    let mut n = 0u64;
    while !stopp.load(Relaxed) && dauer.is_none_or(|d| beginn.elapsed() < d) {
        f(n);
        n += 1;
        let ziel = Duration::from_millis(10 * n);
        if let Some(rest) = ziel.checked_sub(beginn.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

/// Liefert laufend Aufnahmen an `f`, bis `stopp` gesetzt ist.
pub fn aufnahme(wahl: &Wahl, stopp: Arc<AtomicBool>, melden: impl Fn(&str), mut f: impl FnMut(&[i16])) {
    if virtuell() {
        takt(None, &stopp, |n| {
            if &*wahl.lesen() == "stille" {
                return f(&[0; BLOCK]);
            }
            let block: [i16; BLOCK] = std::array::from_fn(|i| {
                let t = (n * BLOCK as u64 + i as u64) as f64 / RATE as f64;
                ((t * 440.0).fract() * std::f64::consts::TAU).sin().mul_add(8000.0, 0.0) as i16
            });
            f(&block)
        });
        return;
    }
    let _ = windows_core::init_mta();
    let mut gemeldet = None;
    while !stopp.load(Relaxed) {
        let id = wahl.lesen();
        let ergebnis = (|| -> Ergebnis<()> {
            let client = oeffnen(&id, Direction::Capture)?;
            let ereignis = client.set_get_eventhandle()?;
            let quelle = client.get_audiocaptureclient()?;
            client.start_stream()?;
            let mut roh = std::collections::VecDeque::new();
            let mut pcm = Vec::new();
            while !stopp.load(Relaxed) && wahl.gilt(&id) {
                ereignis.wait_for_event(500)?;
                while quelle.get_next_packet_size()?.unwrap_or(0) > 0 {
                    quelle.read_from_device_to_deque(&mut roh)?;
                }
                pcm.clear();
                while roh.len() >= 2 {
                    pcm.push(i16::from_le_bytes([roh.pop_front().unwrap(), roh.pop_front().unwrap()]));
                }
                f(&pcm);
            }
            let _ = client.stop_stream();
            Ok(())
        })();
        if let Err(e) = ergebnis {
            eprintln!("Mikrofon: {e}");
            // Je Gerät nur einmal
            if gemeldet.replace(id.clone()).as_ref() != Some(&id) {
                melden("mikrofon");
            }
            takt(Some(Duration::from_secs(1)), &stopp, |_| f(&[0; BLOCK]));
        }
    }
}

/// Holt laufend Ton von `f` und spielt ihn ab, bis `stopp` gesetzt ist.
pub fn wiedergabe(wahl: &Wahl, stopp: Arc<AtomicBool>, melden: impl Fn(&str), mut f: impl FnMut(&mut [i16])) {
    if virtuell() {
        takt(None, &stopp, |_| f(&mut [0; BLOCK]));
        return;
    }
    let _ = windows_core::init_mta();
    let mut gemeldet = None;
    while !stopp.load(Relaxed) {
        let id = wahl.lesen();
        let ergebnis = (|| -> Ergebnis<()> {
            let client = oeffnen(&id, Direction::Render)?;
            let ereignis = client.set_get_eventhandle()?;
            let senke = client.get_audiorenderclient()?;
            let (mut pcm, mut roh) = (Vec::new(), Vec::new());
            let mut laeuft = false;
            while !stopp.load(Relaxed) && wahl.gilt(&id) {
                if laeuft {
                    ereignis.wait_for_event(500)?;
                }
                let frei = client.get_available_space_in_frames()? as usize;
                if frei > 0 {
                    pcm.clear();
                    pcm.resize(frei, 0i16);
                    f(&mut pcm);
                    roh.clear();
                    roh.extend(pcm.iter().flat_map(|s| s.to_le_bytes()));
                    senke.write_to_device(&roh, None)?;
                }
                if !laeuft {
                    client.start_stream()?;
                    laeuft = true;
                }
            }
            let _ = client.stop_stream();
            Ok(())
        })();
        if let Err(e) = ergebnis {
            eprintln!("Lautsprecher: {e}");
            // Je Gerät nur einmal
            if gemeldet.replace(id.clone()).as_ref() != Some(&id) {
                melden("lautsprecher");
            }
            takt(Some(Duration::from_secs(1)), &stopp, |_| f(&mut [0; BLOCK]));
        }
    }
}

/// Alle Mikrofone und Lautsprecher für die Einstellungen.
pub fn geraete() -> Value {
    let _ = windows_core::init_mta();
    let liste = |r: Direction| -> Vec<Value> {
        let Ok(sammlung) = DeviceEnumerator::new().and_then(|e| e.get_device_collection(r)) else { return vec![] };
        sammlung
            .into_iter()
            .flatten()
            .filter_map(|g| Some(json!({ "id": g.get_id().ok()?, "name": g.get_friendlyname().ok()? })))
            .collect()
    };
    json!({ "typ": "geraete", "ein": liste(Direction::Capture), "aus": liste(Direction::Render) })
}

/// Spielt einen erzeugten Ton, bis der Wert verworfen wird.
pub struct Dauerton(Arc<AtomicBool>);

impl Dauerton {
    pub fn neu(id: String, ton: fn(u64) -> i16) -> Dauerton {
        let stopp = Arc::new(AtomicBool::new(false));
        let s = stopp.clone();
        std::thread::spawn(move || {
            let mut n = 0;
            wiedergabe(&Wahl::neu(&id), s, |_| {}, |puffer| {
                for p in puffer {
                    *p = ton(n);
                    n += 1;
                }
            });
        });
        Dauerton(stopp)
    }
}

impl Drop for Dauerton {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}
