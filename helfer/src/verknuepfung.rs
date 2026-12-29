//! Telefonlinks aus Windows, etwa aus dem Webbrowser.
//!
//! Windows startet dafür dieses Programm ein zweites Mal mit `tel:…` als
//! Argument. Es reicht den Link über eine Named Pipe an das Exemplar weiter,
//! das zu Thunderbird gehört, und startet Thunderbird, wenn es nicht läuft.

use crate::telefon::Ausgabe;
use serde_json::json;
use std::io::{Read, Write};
use std::os::windows::io::FromRawHandle;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, MB_ICONWARNING, MB_OK, MessageBoxW, SW_SHOWNORMAL,
};

/// Kennung des Handlers, wie installieren.ps1 sie einträgt
const PROGID: &str = "ThunderbirdTelefon.tel";
const EINSTELLUNG: &str = "ms-settings:defaultapps?registeredAppUser=Thunderbird%20Telefon";
const LAENGE: usize = 256;

fn breit(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn leitung() -> String {
    let wer = std::env::var("USERNAME").unwrap_or_default();
    let zusatz = std::env::var("TELEFON_LEITUNG").unwrap_or_default();
    format!(r"\\.\pipe\Thunderbird-Telefon-{wer}{zusatz}")
}

/// Ist das Argument ein Telefonlink? Alles andere stammt von Thunderbird selbst.
pub fn als_link(argument: &str) -> Option<String> {
    let klein = argument.to_ascii_lowercase();
    if !(klein.starts_with("tel:") || klein.starts_with("callto:")) {
        return None;
    }
    Some(argument.chars().filter(|c| !c.is_control()).take(LAENGE / 4).collect())
}

/// Nimmt Links anderer Exemplare an und meldet sie Thunderbird.
pub fn zuhoeren(aus: Ausgabe) {
    std::thread::spawn(move || {
        let name = breit(&leitung());
        let mut erstes = FILE_FLAG_FIRST_PIPE_INSTANCE;
        loop {
            // SAFETY: `name` endet mit Null und lebt länger als der Aufruf.
            let griff = unsafe {
                CreateNamedPipeW(
                    name.as_ptr(),
                    PIPE_ACCESS_INBOUND | erstes,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    4,
                    0,
                    LAENGE as u32,
                    0,
                    null(),
                )
            };
            if griff == INVALID_HANDLE_VALUE {
                // Ein zweites Thunderbird-Profil: Links landen beim ersten.
                eprintln!("Telefonlinks übernimmt schon ein anderes Exemplar");
                return;
            }
            erstes = 0;
            // SAFETY: Der Griff ist gültig, und `File` schließt ihn genau einmal.
            let verbunden = unsafe { ConnectNamedPipe(griff, null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
            let mut datei = unsafe { std::fs::File::from_raw_handle(griff) };
            let mut b = Vec::new();
            if verbunden
                && (&mut datei).take(LAENGE as u64).read_to_end(&mut b).is_ok()
                && let Some(link) = als_link(&String::from_utf8_lossy(&b))
            {
                aus(json!({ "typ": "link", "ziel": link }));
            }
        }
    });
}

fn weitergeben(link: &str) -> bool {
    // Wir wurden per Klick gestartet und dürfen das Recht auf den Vordergrund abgeben.
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    std::fs::OpenOptions::new().write(true).open(leitung()).and_then(|mut f| f.write_all(link.as_bytes())).is_ok()
}

fn oeffnen(ziel: &str) -> bool {
    let (tun, ziel) = (breit("open"), breit(ziel));
    // SAFETY: Beide Texte enden mit Null und leben länger als der Aufruf.
    unsafe { ShellExecuteW(null_mut(), tun.as_ptr(), ziel.as_ptr(), null(), null(), SW_SHOWNORMAL) as usize > 32 }
}

/// Zeigt den Hinweis in der Sprache von Windows. Die des Mailprogramms ist hier nicht bekannt.
fn hinweis(deutsch: &str, englisch: &str) {
    const DEUTSCH: u16 = 0x07;
    // SAFETY: Der Aufruf hat keine Voraussetzungen. Die unteren zehn Bit nennen die Sprache ohne Region.
    let text = if unsafe { GetUserDefaultUILanguage() } & 0x3ff == DEUTSCH { deutsch } else { englisch };
    let (text, titel) = (breit(text), breit("Telefon für Thunderbird"));
    // SAFETY: Beide Texte enden mit Null und leben länger als der Aufruf.
    unsafe { MessageBoxW(null_mut(), text.as_ptr(), titel.as_ptr(), MB_OK | MB_ICONWARNING) };
}

/// Pfad des Programms, das uns gestartet hat.
fn elternprogramm() -> Option<PathBuf> {
    let ich = std::process::id();
    // SAFETY: `e` trägt seine Größe, alle Griffe werden vor der Rückkehr geschlossen.
    unsafe {
        let liste = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if liste == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut weiter = Process32FirstW(liste, &mut e) != 0;
        while weiter && e.th32ProcessID != ich {
            weiter = Process32NextW(liste, &mut e) != 0;
        }
        CloseHandle(liste);
        if !weiter {
            return None;
        }
        let eltern = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ParentProcessID);
        if eltern.is_null() {
            return None;
        }
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let gut = QueryFullProcessImageNameW(eltern, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(eltern);
        gut.then(|| PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
    }
}

fn merkzettel() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("mailprogramm.txt"))
}

/// Merkt sich, ob Thunderbird oder Betterbird uns benutzt, damit ein Link
/// später dasselbe Programm startet.
pub fn mailprogramm_merken() {
    if let (Some(p), Some(zettel)) = (elternprogramm(), merkzettel()) {
        let _ = std::fs::write(zettel, p.to_string_lossy().as_bytes());
    }
}

fn mailprogramm_starten() -> bool {
    let gemerkt = merkzettel()
        .and_then(|z| std::fs::read_to_string(z).ok())
        .filter(|p| ["betterbird.exe", "thunderbird.exe"].iter().any(|n| p.to_ascii_lowercase().ends_with(n)));
    gemerkt.as_deref().into_iter().chain(["betterbird.exe", "thunderbird.exe"]).any(oeffnen)
}

/// Der Weg eines Links: an das laufende Mailprogramm, sonst erst eines starten.
pub fn link_oeffnen(link: &str) {
    if weitergeben(link) {
        return;
    }
    if !mailprogramm_starten() {
        return hinweis("Weder Betterbird noch Thunderbird wurde gefunden.", "Neither Betterbird nor Thunderbird was found.");
    }
    let ende = Instant::now() + Duration::from_secs(45);
    while Instant::now() < ende {
        std::thread::sleep(Duration::from_millis(300));
        if weitergeben(link) {
            return;
        }
    }
    hinweis(
        "Das Mailprogramm hat den Anruf nicht übernommen.\nPrüfen Sie, ob die Erweiterung „Telefon“ installiert und eingeschaltet ist.",
        "The mail program did not take the call.\nCheck that the add-on “Phone” is installed and enabled.",
    );
}

/// Hat der Benutzer uns in Windows als Standard für `tel:` gewählt?
pub fn ist_standard() -> bool {
    let pfad = breit(r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\tel\UserChoice");
    let wert = breit("ProgId");
    let mut b = [0u16; 128];
    let mut n = size_of_val(&b) as u32;
    // SAFETY: `n` nennt die Größe von `b` in Byte, Windows schreibt nicht darüber hinaus.
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, pfad.as_ptr(), wert.as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr().cast(), &mut n)
    };
    let text = String::from_utf16_lossy(&b[..(n as usize / 2).min(b.len())]);
    r == 0 && text.trim_end_matches('\0') == PROGID
}

/// Öffnet die Standard-Apps in den Windows-Einstellungen. Setzen darf sie nur der Benutzer.
pub fn standard_waehlen() {
    oeffnen(EINSTELLUNG);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_telefonlinks() {
        assert_eq!(als_link("tel:+49-30-123").as_deref(), Some("tel:+49-30-123"));
        assert_eq!(als_link("TEL:030\r\n1").as_deref(), Some("TEL:0301"));
        assert!(als_link(r"C:\x\thunderbird_telefon.json").is_none());
        assert!(als_link("http://tel:1").is_none());
        assert!(als_link(&format!("tel:{}", "1".repeat(9999))).unwrap().len() <= LAENGE);
    }

    #[test]
    fn link_kommt_beim_anderen_exemplar_an() {
        unsafe { std::env::set_var("TELEFON_LEITUNG", format!("-test-{}", std::process::id())) };
        assert!(!weitergeben("tel:1"), "niemand hört zu");
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = std::sync::Mutex::new(tx);
        zuhoeren(std::sync::Arc::new(move |v| tx.lock().unwrap().send(v).unwrap()));
        for nummer in ["tel:0301", "callto:0302", "tel:0303"] {
            let ende = Instant::now() + Duration::from_secs(3);
            while !weitergeben(nummer) {
                assert!(Instant::now() < ende);
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(rx.recv_timeout(Duration::from_secs(3)).unwrap(), json!({ "typ": "link", "ziel": nummer }));
        }
    }
}
