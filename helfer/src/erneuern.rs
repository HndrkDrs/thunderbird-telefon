//! Das Hilfsprogramm ersetzt sich selbst.
//!
//! Das Mailprogramm aktualisiert nur die Erweiterung. Sie bringt deshalb das
//! passende Hilfsprogramm mit und schickt es hierher, wenn dieses älter ist.
//! Aus dem Netz lädt das Hilfsprogramm nie etwas.

use base64::{Engine, engine::general_purpose::STANDARD};
use std::path::Path;

const ALT: &str = "alt-";

/// Tauscht `ziel` gegen das Programm in `daten` aus. Das geht auch, während es
/// läuft: Windows erlaubt dann das Umbenennen, nur nicht das Überschreiben.
fn tauschen(ziel: &Path, daten: &str) -> Result<(), String> {
    let b = STANDARD.decode(daten).map_err(|e| e.to_string())?;
    if !b.starts_with(b"MZ") {
        return Err("kein Windows-Programm".into());
    }
    let neu = ziel.with_extension(format!("neu-{}", std::process::id()));
    let alt = ziel.with_extension(format!("{ALT}{}", std::process::id()));
    let ergebnis = std::fs::write(&neu, b).and_then(|_| std::fs::rename(ziel, &alt)).and_then(|_| {
        std::fs::rename(&neu, ziel).inspect_err(|_| {
            let _ = std::fs::rename(&alt, ziel);
        })
    });
    if ergebnis.is_err() {
        let _ = std::fs::remove_file(&neu);
    }
    ergebnis.map_err(|e| e.to_string())
}

pub fn erneuern(daten: &str) -> Result<(), String> {
    tauschen(&std::env::current_exe().map_err(|e| e.to_string())?, daten)
}

/// Räumt frühere Fassungen weg, soweit sie nicht mehr laufen.
fn aufraeumen_neben(ziel: &Path) {
    let (Some(ordner), Some(stamm)) = (ziel.parent(), ziel.file_stem().and_then(|s| s.to_str())) else { return };
    for d in std::fs::read_dir(ordner).into_iter().flatten().flatten() {
        if d.file_name().to_string_lossy().starts_with(&format!("{stamm}.{ALT}")) {
            let _ = std::fs::remove_file(d.path());
        }
    }
}

pub fn aufraeumen() {
    if let Ok(ich) = std::env::current_exe() {
        aufraeumen_neben(&ich);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tauscht_und_raeumt_auf() {
        let ordner = std::env::temp_dir().join(format!("telefon-erneuern-{}", std::process::id()));
        std::fs::create_dir_all(&ordner).unwrap();
        let ziel = ordner.join("telefon-helfer.exe");
        std::fs::write(&ziel, "MZ alt").unwrap();
        for schlecht in ["%%%", &STANDARD.encode("<html>")] {
            assert!(tauschen(&ziel, schlecht).is_err());
            assert_eq!(std::fs::read(&ziel).unwrap(), b"MZ alt");
        }
        tauschen(&ziel, &STANDARD.encode("MZ neu")).unwrap();
        assert_eq!(std::fs::read(&ziel).unwrap(), b"MZ neu");
        assert_eq!(std::fs::read_dir(&ordner).unwrap().count(), 2);
        aufraeumen_neben(&ziel);
        assert_eq!(std::fs::read_dir(&ordner).unwrap().count(), 1);
        std::fs::remove_dir_all(&ordner).unwrap();
    }
}
