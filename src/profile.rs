//! Optional UDP datagrams sent before a handshake, using the same server socket.
use std::{
    fs::File,
    io::{self, Read, Write},
    net::UdpSocket,
    time::{SystemTime, UNIX_EPOCH},
};

const LIMIT: usize = 1400;
const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";

pub struct Profile(Vec<Packet>);

enum Packet {
    Dns,
    Quic,
    Stun,
    Sip,
    Custom(Vec<Tag>, usize),
}

enum Tag {
    Literal(Vec<u8>),
    Timestamp,
    Random(usize, &'static [u8]),
}

impl Profile {
    pub fn parse(name: &str, custom: [&str; 5]) -> Result<Self, String> {
        let name = name.trim().to_ascii_lowercase();
        if name != "custom" && custom.iter().any(|s| !s.trim().is_empty()) {
            return Err("I1..I5 require PROFILE=custom".into());
        }
        match name.as_str() {
            "none" => Ok(Self(Vec::new())),
            "dns" => Ok(Self(vec![Packet::Dns])),
            "quic" => Ok(Self(vec![Packet::Quic])),
            "stun" => Ok(Self(vec![Packet::Stun])),
            "sip" => Ok(Self(vec![Packet::Sip])),
            "custom" => {
                let mut packets = Vec::new();
                for (i, spec) in custom.iter().enumerate() {
                    if !spec.trim().is_empty() {
                        packets.push(Packet::parse(spec).map_err(|e| format!("I{}: {e}", i + 1))?);
                    }
                }
                if packets.is_empty() {
                    return Err("PROFILE=custom requires at least one of I1..I5".into());
                }
                Ok(Self(packets))
            }
            _ => Err("PROFILE must be none, dns, quic, stun, sip or custom".into()),
        }
    }

    pub fn send(&self, sock: &UdpSocket, rng: &mut File) -> io::Result<()> {
        let mut buf = [0u8; LIMIT];
        for packet in &self.0 {
            let n = packet.render(&mut buf, rng)?;
            sock.send(&buf[..n])?;
        }
        Ok(())
    }
}

impl Packet {
    fn parse(spec: &str) -> Result<Self, &'static str> {
        let mut rest = spec.trim();
        let mut tags = Vec::new();
        let mut len = 0;
        while !rest.is_empty() {
            let (body, tail) = rest
                .strip_prefix('<')
                .and_then(|s| s.split_once('>'))
                .ok_or("expected <tag> or <tag value>")?;
            rest = tail.trim_start();
            let mut words = body.split_ascii_whitespace();
            let (tag, n) = match (words.next(), words.next(), words.next()) {
                (Some("t"), None, None) => (Tag::Timestamp, 4),
                (Some("b"), Some(value), None) => {
                    let s = value
                        .strip_prefix("0x")
                        .or_else(|| value.strip_prefix("0X"))
                        .unwrap_or(value);
                    if s.is_empty()
                        || s.len() % 2 != 0
                        || s.len() > LIMIT * 2
                        || !s.bytes().all(|b| b.is_ascii_hexdigit())
                    {
                        return Err("expected 1..1400 bytes as pairs of hex digits");
                    }
                    let bytes = (0..s.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&s[i..i + 2], 16))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|_| "invalid hex")?;
                    (Tag::Literal(bytes), s.len() / 2)
                }
                (Some(kind @ ("r" | "rd" | "rc")), Some(value), None) => {
                    let n = value
                        .parse::<usize>()
                        .map_err(|_| "invalid random length")?;
                    if n == 0 {
                        return Err("random length must be positive");
                    }
                    let alphabet: &[u8] = match kind {
                        "rc" => LETTERS,
                        "rd" => b"0123456789",
                        _ => b"",
                    };
                    (Tag::Random(n, alphabet), n)
                }
                _ => return Err("expected <b 0x...>, <r N>, <rd N>, <rc N> or <t>"),
            };
            if n > LIMIT - len {
                return Err("packet exceeds 1400 bytes");
            }
            len += n;
            tags.push(tag);
        }
        Ok(Self::Custom(tags, len))
    }

    fn render(&self, buf: &mut [u8; LIMIT], rng: &mut impl Read) -> io::Result<usize> {
        match self {
            Self::Dns => {
                // One recursive A/IN query for an 8-letter label under .invalid.
                rng.read_exact(&mut buf[..2])?;
                buf[2..13].copy_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 8]);
                rng.read_exact(&mut buf[13..21])?;
                for b in &mut buf[13..21] {
                    *b = b'a' + *b % 26;
                }
                buf[21..34].copy_from_slice(b"\x07invalid\0\0\x01\0\x01");
                Ok(34)
            }
            Self::Quic => {
                // RFC 9000 §17.2.2 wire shape only. Random payload, no TLS or QUIC session.
                const N: usize = 1200;
                rng.read_exact(&mut buf[..N])?;
                buf[0] = 0xc0 | (buf[0] & 0x0f);
                buf[1..5].copy_from_slice(&1u32.to_be_bytes());
                buf[5] = 8; // destination connection ID length
                buf[14] = 8; // source connection ID length
                buf[23] = 0; // empty token
                let length = 0x4000 | (N - 26) as u16; // two-byte QUIC varint
                buf[24..26].copy_from_slice(&length.to_be_bytes());
                Ok(N)
            }
            Self::Stun => {
                // RFC 8489 §5 Binding request, no attributes, fresh 96-bit transaction ID.
                buf[..8].copy_from_slice(b"\x00\x01\x00\x00\x21\x12\xa4\x42");
                rng.read_exact(&mut buf[8..20])?;
                Ok(20)
            }
            Self::Sip => {
                // RFC 3261 §11.1 OPTIONS. Keep all names local to the template.
                const TOKEN: &[u8; 64] =
                    b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-.";
                let mut ids = [0; 48];
                rng.read_exact(&mut ids)?;
                for byte in &mut ids {
                    *byte = TOKEN[(*byte & 63) as usize];
                }
                let mut out = &mut buf[..];
                out.write_all(b"OPTIONS sip:server.invalid SIP/2.0\r\n")?;
                out.write_all(b"Via: SIP/2.0/UDP client.invalid;branch=z9hG4bK")?;
                out.write_all(&ids[..16])?;
                out.write_all(b"\r\nMax-Forwards: 0\r\nTo: <sip:server.invalid>\r\n")?;
                out.write_all(b"From: <sip:user@client.invalid>;tag=")?;
                out.write_all(&ids[16..32])?;
                out.write_all(b"\r\nCall-ID: ")?;
                out.write_all(&ids[32..])?;
                out.write_all(b"@client.invalid\r\nCSeq: 1 OPTIONS\r\n")?;
                out.write_all(b"Accept: application/sdp\r\nContent-Length: 0\r\n\r\n")?;
                Ok(LIMIT - out.len())
            }
            Self::Custom(tags, len) => {
                // One read per template regardless of the number of random fields.
                rng.read_exact(&mut buf[..*len])?;
                let mut pos = 0;
                for tag in tags {
                    match tag {
                        Tag::Literal(bytes) => {
                            buf[pos..pos + bytes.len()].copy_from_slice(bytes);
                            pos += bytes.len();
                        }
                        Tag::Timestamp => {
                            let secs = SystemTime::now()
                                .duration_since(UNIX_EPOCH)
                                .unwrap_or_default()
                                .as_secs();
                            buf[pos..pos + 4].copy_from_slice(&(secs as u32).to_be_bytes());
                            pos += 4;
                        }
                        Tag::Random(n, alphabet) => {
                            if !alphabet.is_empty() {
                                for b in &mut buf[pos..pos + *n] {
                                    *b = alphabet[*b as usize % alphabet.len()];
                                }
                            }
                            pos += *n;
                        }
                    }
                }
                Ok(*len)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(p: &Packet) -> Vec<u8> {
        let mut buf = [0; LIMIT];
        let n = p.render(&mut buf, &mut io::repeat(0xff)).unwrap();
        buf[..n].to_vec()
    }

    #[test]
    fn builtin_framing() {
        let dns = rendered(&Packet::Dns);
        assert_eq!(&dns[..12], &[255, 255, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&dns[12..], b"\x08vvvvvvvv\x07invalid\0\0\x01\0\x01");
        let quic = rendered(&Packet::Quic);
        assert_eq!(quic.len(), 1200);
        assert_eq!(&quic[..6], &[0xcf, 0, 0, 0, 1, 8]);
        assert_eq!(quic[14], 8);
        assert_eq!(&quic[23..26], &[0, 0x44, 0x96]);
    }

    #[test]
    fn stun_binding_request() {
        let p = Profile::parse(" STUN ", [""; 5]).unwrap();
        assert_eq!(p.0.len(), 1);
        let stun = rendered(&p.0[0]);
        assert_eq!(&stun[..8], &[0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42]);
        assert_eq!(&stun[8..], &[0xff; 12]);
    }

    #[test]
    fn sip_options_request() {
        let p = Profile::parse("Sip", [""; 5]).unwrap();
        assert_eq!(p.0.len(), 1);
        let mut buf = [0; LIMIT];
        let ids: Vec<_> = (0u8..48).collect();
        let n = p.0[0].render(&mut buf, &mut ids.as_slice()).unwrap();
        let msg = std::str::from_utf8(&buf[..n]).unwrap();
        assert!(msg.starts_with("OPTIONS sip:server.invalid SIP/2.0\r\n"));
        assert!(msg.contains(";branch=z9hG4bKabcdefghijklmnop\r\n"));
        assert!(msg.contains(";tag=qrstuvwxyzABCDEF\r\n"));
        assert!(msg.contains("\r\nCall-ID: GHIJKLMNOPQRSTUV@client.invalid\r\n"));
        assert!(msg.ends_with("\r\nContent-Length: 0\r\n\r\n"));
    }

    #[test]
    fn custom_order_and_types() {
        let p = Profile::parse(
            "custom",
            ["<b 0xAf00> <rc 2><rd 3><r 1><t>", "", "", "", "<b 01>"],
        )
        .unwrap();
        assert_eq!(p.0.len(), 2);
        let first = rendered(&p.0[0]);
        assert_eq!(first.len(), 12);
        assert_eq!(&first[..8], b"\xaf\0VV555\xff");
        assert_eq!(rendered(&p.0[1]), [1]);
        assert_eq!(rendered(&Packet::parse("<r 1400>").unwrap()).len(), 1400);
    }

    #[test]
    fn bad_profiles_fail_at_startup() {
        assert!(Profile::parse("none", [""; 5]).unwrap().0.is_empty());
        assert!(Profile::parse("custom", [""; 5]).is_err());
        assert!(Profile::parse("dns", ["<t>"; 5]).is_err());
        assert!(Profile::parse("stun", ["<t>"; 5]).is_err());
        assert!(Profile::parse("sip", ["<t>"; 5]).is_err());
        assert!(Profile::parse("unknown", [""; 5]).is_err());
        for spec in [
            "<r 0>",
            "<b 0x>",
            "<b f>",
            "<b xx>",
            "<b é>",
            "<t 1>",
            "<r 1397><t>",
            "<r -1>",
            "<r 1>x",
            "<r 7",
            "<other>",
            "<t><r 18446744073709551615>",
        ] {
            assert!(
                Profile::parse("custom", [spec, "", "", "", ""]).is_err(),
                "{spec}"
            );
        }
    }
}
