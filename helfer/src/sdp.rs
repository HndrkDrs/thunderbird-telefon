//! Aushandlung der Sprachübertragung (SDP).

use std::net::{IpAddr, SocketAddr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    G722,
    Pcma,
    Pcmu,
}

impl Codec {
    pub fn pt(self) -> u8 {
        match self {
            Codec::Pcmu => 0,
            Codec::Pcma => 8,
            Codec::G722 => 9,
        }
    }

    pub fn aus_pt(pt: u8) -> Option<Codec> {
        match pt {
            0 => Some(Codec::Pcmu),
            8 => Some(Codec::Pcma),
            9 => Some(Codec::G722),
            _ => None,
        }
    }
}

/// Was die Gegenseite anbietet oder angenommen hat.
#[derive(Debug, Clone, PartialEq)]
pub struct Gegenseite {
    pub ziel: SocketAddr,
    pub codec: Codec,
    pub dtmf_pt: Option<u8>,
    pub richtung: &'static str,
}

fn richtung(zeile: &str) -> Option<&'static str> {
    ["sendrecv", "sendonly", "recvonly", "inactive"].into_iter().find(|r| *r == zeile)
}

/// Richtung aus Sicht der antwortenden Seite.
pub fn gespiegelt(r: &str) -> &'static str {
    match r {
        "sendonly" => "recvonly",
        "recvonly" => "sendonly",
        "inactive" => "inactive",
        _ => "sendrecv",
    }
}

pub fn lesen(sdp: &str) -> Option<Gegenseite> {
    let mut ip: Option<IpAddr> = None;
    let mut port = 0u16;
    let mut pts: Vec<u8> = Vec::new();
    let mut dtmf_pt = None;
    let mut r = "sendrecv";
    let mut in_audio = false;
    let mut audio_gesehen = false;
    for zeile in sdp.lines() {
        let Some((art, wert)) = zeile.trim_end().split_once('=') else { continue };
        if art == "m" {
            in_audio = !audio_gesehen && wert.starts_with("audio ");
            if in_audio {
                audio_gesehen = true;
                let mut teile = wert.split_whitespace().skip(1);
                port = teile.next()?.split('/').next()?.parse().ok()?;
                pts = teile.skip(1).filter_map(|p| p.parse().ok()).collect();
            }
            continue;
        }
        if audio_gesehen && !in_audio {
            continue; // gehört zu einem anderen Medium
        }
        match art {
            "c" => ip = wert.split_whitespace().nth(2).and_then(|a| a.split('/').next()?.parse().ok()).or(ip),
            "a" => {
                if let Some(neu) = richtung(wert) {
                    r = neu;
                } else if let Some(map) = wert.strip_prefix("rtpmap:")
                    && let Some((pt, name)) = map.split_once(' ')
                        && name.to_ascii_lowercase().starts_with("telephone-event/8000") {
                            dtmf_pt = pt.parse().ok();
                        }
            }
            _ => {}
        }
    }
    if port == 0 {
        return None;
    }
    let ip = ip?;
    // Alte Art zu halten: Adresse 0.0.0.0
    let r = if ip.is_unspecified() { "inactive" } else { r };
    let codec = pts.into_iter().find_map(Codec::aus_pt)?;
    Some(Gegenseite { ziel: SocketAddr::new(ip, port), codec, dtmf_pt, richtung: r })
}

pub fn schreiben(ip: IpAddr, port: u16, fassung: u32, codecs: &[Codec], dtmf_pt: Option<u8>, richtung: &str) -> String {
    let art = if ip.is_ipv6() { "IP6" } else { "IP4" };
    let mut pts = String::new();
    let mut maps = String::new();
    for c in codecs {
        pts.push_str(&format!(" {}", c.pt()));
        let name = match c {
            Codec::G722 => "G722",
            Codec::Pcma => "PCMA",
            Codec::Pcmu => "PCMU",
        };
        maps.push_str(&format!("a=rtpmap:{} {name}/8000\r\n", c.pt()));
    }
    if let Some(pt) = dtmf_pt {
        pts.push_str(&format!(" {pt}"));
        maps.push_str(&format!("a=rtpmap:{pt} telephone-event/8000\r\na=fmtp:{pt} 0-15\r\n"));
    }
    format!(
        "v=0\r\no=- 1 {fassung} IN {art} {ip}\r\ns=-\r\nc=IN {art} {ip}\r\nt=0 0\r\nm=audio {port} RTP/AVP{pts}\r\n{maps}a=ptime:20\r\na={richtung}\r\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hin_und_zurueck() {
        let s = schreiben("192.168.178.20".parse().unwrap(), 16400, 1, &[Codec::G722, Codec::Pcma], Some(101), "sendrecv");
        let g = lesen(&s).unwrap();
        assert_eq!(g.ziel, "192.168.178.20:16400".parse().unwrap());
        assert_eq!((g.codec, g.dtmf_pt, g.richtung), (Codec::G722, Some(101), "sendrecv"));
    }

    #[test]
    fn unbekannte_codecs_und_video_werden_uebergangen() {
        let g = lesen("v=0\r\nc=IN IP4 10.0.0.1\r\nm=audio 7078 RTP/AVP 99 8 0\r\na=sendonly\r\nm=video 9 RTP/AVP 96\r\nc=IN IP4 10.9.9.9\r\na=inactive\r\n").unwrap();
        assert_eq!((g.codec, g.richtung, g.ziel.ip().to_string()), (Codec::Pcma, "sendonly", "10.0.0.1".into()));
        assert!(lesen("v=0\r\nc=IN IP4 10.0.0.1\r\nm=audio 7078 RTP/AVP 99\r\n").is_none());
        assert!(lesen("").is_none());
    }
}
