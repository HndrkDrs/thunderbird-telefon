//! SIP-Nachrichten lesen und schreiben, dazu die Digest-Anmeldung.

use md5::{Digest, Md5};

#[derive(Debug, Clone, PartialEq)]
pub enum Start {
    Anfrage { methode: String, uri: String },
    Antwort { code: u16, text: String },
}

#[derive(Debug, Clone)]
pub struct Nachricht {
    pub start: Start,
    pub kopf: Vec<(String, String)>,
    pub inhalt: String,
}

fn langname(kurz: &str) -> &str {
    match kurz {
        "v" => "Via",
        "f" => "From",
        "t" => "To",
        "i" => "Call-ID",
        "m" => "Contact",
        "l" => "Content-Length",
        "c" => "Content-Type",
        "k" => "Supported",
        "s" => "Subject",
        "x" => "Session-Expires",
        andere => andere,
    }
}

impl Nachricht {
    pub fn lesen(daten: &[u8]) -> Option<Nachricht> {
        let text = String::from_utf8_lossy(daten);
        let (kopfteil, inhalt) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let mut zeilen = kopfteil.split("\r\n");
        let erste = zeilen.next()?;
        let start = if let Some(rest) = erste.strip_prefix("SIP/2.0 ") {
            let (code, text) = rest.split_once(' ').unwrap_or((rest, ""));
            Start::Antwort { code: code.parse().ok()?, text: text.to_string() }
        } else {
            let mut teile = erste.split(' ');
            let methode = teile.next()?.to_string();
            let uri = teile.next()?.to_string();
            if teile.next()? != "SIP/2.0" {
                return None;
            }
            Start::Anfrage { methode, uri }
        };
        let mut kopf: Vec<(String, String)> = Vec::new();
        for zeile in zeilen {
            if zeile.starts_with([' ', '\t']) {
                // Fortsetzung der vorigen Zeile
                if let Some(letzte) = kopf.last_mut() {
                    letzte.1.push(' ');
                    letzte.1.push_str(zeile.trim());
                }
                continue;
            }
            let (name, wert) = zeile.split_once(':')?;
            kopf.push((langname(name.trim()).to_string(), wert.trim().to_string()));
        }
        Some(Nachricht { start, kopf, inhalt: inhalt.to_string() })
    }

    pub fn feld(&self, name: &str) -> Option<&str> {
        self.kopf.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, w)| w.as_str())
    }

    pub fn felder<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.kopf.iter().filter(move |(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, w)| w.as_str())
    }

    /// Nummer und Methode aus CSeq.
    pub fn cseq(&self) -> Option<(u32, &str)> {
        let (n, m) = self.feld("CSeq")?.split_once(' ')?;
        Some((n.trim().parse().ok()?, m.trim()))
    }

    pub fn branch(&self) -> Option<&str> {
        parameter(self.feld("Via")?, "branch")
    }

    pub fn bytes(&self) -> Vec<u8> {
        schreiben(&self.start, &self.kopf, &self.inhalt)
    }
}

pub fn schreiben(start: &Start, kopf: &[(String, String)], inhalt: &str) -> Vec<u8> {
    let mut s = match start {
        Start::Anfrage { methode, uri } => format!("{methode} {uri} SIP/2.0\r\n"),
        Start::Antwort { code, text } => format!("SIP/2.0 {code} {text}\r\n"),
    };
    for (n, w) in kopf {
        s.push_str(n);
        s.push_str(": ");
        s.push_str(w);
        s.push_str("\r\n");
    }
    s.push_str(&format!("Content-Length: {}\r\n\r\n{inhalt}", inhalt.len()));
    s.into_bytes()
}

/// Parameter hinter der Adresse, etwa `tag` oder `branch`.
pub fn parameter<'a>(wert: &'a str, name: &str) -> Option<&'a str> {
    let ende_adresse = wert.rfind('>').map_or(0, |i| i + 1);
    wert[ende_adresse..].split(';').skip(1).find_map(|teil| {
        let (n, w) = teil.split_once('=').unwrap_or((teil, ""));
        n.trim().eq_ignore_ascii_case(name).then(|| w.trim())
    })
}

/// Die reine URI aus `"Name" <sip:…>;tag=…`.
pub fn uri(wert: &str) -> &str {
    if let (Some(a), Some(b)) = (wert.find('<'), wert.rfind('>'))
        && a < b {
            return &wert[a + 1..b];
        }
    wert.split(';').next().unwrap_or(wert).trim()
}

/// Anzeigename und Rufnummer. Unterdrückte Nummern ergeben eine leere Nummer.
pub fn name_und_nummer(wert: &str) -> (String, String) {
    let name = wert
        .find('<')
        .map(|i| wert[..i].trim().trim_matches('"').replace("\\\"", "\"").trim().to_string())
        .unwrap_or_default();
    let u = uri(wert);
    let u = u.split_once(':').map_or(u, |(_, r)| r);
    let nutzer = u.split_once('@').map_or("", |(n, _)| n);
    let nummer = prozent_aufloesen(nutzer.split(';').next().unwrap_or(""));
    if nummer.eq_ignore_ascii_case("anonymous") || nummer.eq_ignore_ascii_case("unknown") {
        return (String::new(), String::new());
    }
    // Die Box setzt als Namen oft nur noch einmal die Nummer ein.
    let name = if name == nummer { String::new() } else { name };
    (name, nummer)
}

fn prozent_aufloesen(s: &str) -> String {
    let b = s.as_bytes();
    let mut aus = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Some(v) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                aus.push(v);
                i += 3;
                continue;
            }
        aus.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&aus).into_owned()
}

pub fn zufall(stellen: usize) -> String {
    let mut b = vec![0u8; stellen.div_ceil(2)];
    getrandom::fill(&mut b).expect("Zufallszahlen vom Betriebssystem");
    let mut s = hex(&b);
    s.truncate(stellen);
    s
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn md5(s: &str) -> String {
    hex(&Md5::digest(s.as_bytes()))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aufforderung {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    pub qop: bool,
    pub md5: bool,
    pub proxy: bool,
}

impl Aufforderung {
    pub fn aus(n: &Nachricht) -> Option<Aufforderung> {
        for (feld, proxy) in [("WWW-Authenticate", false), ("Proxy-Authenticate", true)] {
            for wert in n.felder(feld) {
                let Some((schema, rest)) = wert.split_once(' ') else { continue };
                if !schema.eq_ignore_ascii_case("digest") {
                    continue;
                }
                let mut a = Aufforderung { md5: true, proxy, ..Default::default() };
                for (k, v) in paare(rest) {
                    match k.to_ascii_lowercase().as_str() {
                        "realm" => a.realm = v,
                        "nonce" => a.nonce = v,
                        "opaque" => a.opaque = Some(v),
                        "qop" => a.qop = v.split(',').any(|q| q.trim() == "auth"),
                        "algorithm" => a.md5 = v.eq_ignore_ascii_case("md5"),
                        _ => {}
                    }
                }
                if a.md5 {
                    return Some(a);
                }
            }
        }
        None
    }

    /// Kopffeld mit der Antwort auf die Aufforderung.
    pub fn antwort(&self, nutzer: &str, kennwort: &str, methode: &str, uri: &str) -> (String, String) {
        self.antwort_mit(nutzer, kennwort, methode, uri, &zufall(16))
    }

    pub fn antwort_mit(&self, nutzer: &str, kennwort: &str, methode: &str, uri: &str, cnonce: &str) -> (String, String) {
        let ha1 = md5(&format!("{nutzer}:{}:{kennwort}", self.realm));
        let ha2 = md5(&format!("{methode}:{uri}"));
        let mut s = format!(
            "Digest username=\"{nutzer}\", realm=\"{}\", nonce=\"{}\", uri=\"{uri}\", algorithm=MD5",
            self.realm, self.nonce
        );
        if self.qop {
            let r = md5(&format!("{ha1}:{}:00000001:{cnonce}:auth:{ha2}", self.nonce));
            s.push_str(&format!(", response=\"{r}\", qop=auth, nc=00000001, cnonce=\"{cnonce}\""));
        } else {
            s.push_str(&format!(", response=\"{}\"", md5(&format!("{ha1}:{}:{ha2}", self.nonce))));
        }
        if let Some(o) = &self.opaque {
            s.push_str(&format!(", opaque=\"{o}\""));
        }
        let feld = if self.proxy { "Proxy-Authorization" } else { "Authorization" };
        (feld.to_string(), s)
    }
}

/// `a="b, c", d=e` in Paare zerlegen, Kommas in Anführungszeichen zählen nicht.
fn paare(s: &str) -> Vec<(String, String)> {
    let mut aus = Vec::new();
    let mut in_text = false;
    let mut teil = String::new();
    for c in s.chars().chain([',']) {
        match c {
            '"' => in_text = !in_text,
            ',' if !in_text => {
                if let Some((k, v)) = teil.split_once('=') {
                    aus.push((k.trim().to_string(), v.trim().to_string()));
                }
                teil.clear();
            }
            _ => teil.push(c),
        }
    }
    aus
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liest_kurzformen_und_fortsetzungen() {
        let n = Nachricht::lesen(
            b"INVITE sip:620@192.168.178.20 SIP/2.0\r\nv: SIP/2.0/UDP 192.168.178.1;branch=z9hG4bKabc\r\nf: \"Oma\" <sip:030123@fritz.box>;tag=77\r\nSubject: a\r\n b\r\nCSeq: 5 INVITE\r\n\r\nv=0",
        )
        .unwrap();
        assert_eq!(n.branch(), Some("z9hG4bKabc"));
        assert_eq!(parameter(n.feld("from").unwrap(), "tag"), Some("77"));
        assert_eq!(n.feld("Subject"), Some("a b"));
        assert_eq!(n.cseq(), Some((5, "INVITE")));
        assert_eq!(n.inhalt, "v=0");
        assert_eq!(name_und_nummer(n.feld("From").unwrap()), ("Oma".into(), "030123".into()));
    }

    #[test]
    fn unsinn_wird_verworfen() {
        assert!(Nachricht::lesen(b"").is_none());
        assert!(Nachricht::lesen(b"\r\n\r\n").is_none());
        assert!(Nachricht::lesen(b"GET / HTTP/1.1\r\n\r\n").is_none());
        assert!(Nachricht::lesen(&[0xff, 0x00, 0x80]).is_none());
    }

    #[test]
    fn nummern() {
        assert_eq!(name_und_nummer("<sip:anonymous@anonymous.invalid>;tag=1"), ("".into(), "".into()));
        assert_eq!(name_und_nummer("\"0301\" <sip:0301@fritz.box>"), ("".into(), "0301".into()));
        assert_eq!(name_und_nummer("<sip:%2A%2A620@fritz.box>").1, "**620");
        assert_eq!(name_und_nummer("sip:12%2@x").1, "12%2");
    }

    /// Beispiel aus RFC 2617, Abschnitt 3.5.
    #[test]
    fn digest_nach_rfc() {
        let a = Aufforderung {
            realm: "testrealm@host.com".into(),
            nonce: "dcd98b7102dd2f0e8b11d0f600bfb0c093".into(),
            qop: true,
            md5: true,
            ..Default::default()
        };
        let (_, w) = a.antwort_mit("Mufasa", "Circle Of Life", "GET", "/dir/index.html", "0a4f113b");
        assert!(w.contains("response=\"6629fae49393a05397450978507c4ef1\""), "{w}");
    }

    #[test]
    fn aufforderung_lesen() {
        let n = Nachricht::lesen(
            b"SIP/2.0 401 Unauthorized\r\nWWW-Authenticate: Digest realm=\"fritz, box\", nonce=\"AB12\"\r\n\r\n",
        )
        .unwrap();
        let a = Aufforderung::aus(&n).unwrap();
        assert_eq!((a.realm.as_str(), a.nonce.as_str(), a.qop), ("fritz, box", "AB12", false));
    }
}
