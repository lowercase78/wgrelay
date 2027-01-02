use crate::auth::Auth;
use crate::awg3::Protection;
use std::io::{self, Read};

pub const HEADROOM: usize = 1400;
const SIZE: [usize; 4] = [148, 92, 64, 32];

#[derive(Copy, Clone, Debug)]
pub struct Range(pub u32, pub u32);
impl Range {
    pub fn parse(s: &str) -> Result<Self, String> {
        let (a, b) = s.split_once('-').unwrap_or((s, s));
        let error = || String::from("expected unsigned 32-bit integer or low-high range");
        let a = a.parse().map_err(|_| error())?;
        let b = b.parse().map_err(|_| error())?;
        if a > b {
            return Err(error());
        }
        Ok(Self(a, b))
    }
    pub fn pick(self, rng: &mut impl Read) -> io::Result<u32> {
        if self.0 == self.1 {
            return Ok(self.0);
        }
        let mut bytes = [0; 4];
        rng.read_exact(&mut bytes)?;
        let span = self.1 as u64 + 1 - self.0 as u64;
        Ok(self.0 + ((u32::from_ne_bytes(bytes) as u64 * span) >> 32) as u32)
    }
}

pub struct Wire {
    pad: [usize; 4],
    headers: [Range; 4],
    auth: Option<[Auth; 2]>,
    protection: Protection,
    random_trailers: bool,
}
impl Wire {
    pub fn new(
        pad: [usize; 4],
        headers: [Range; 4],
        auth: Option<[Auth; 2]>,
    ) -> Result<Self, String> {
        for (i, &p) in pad.iter().enumerate() {
            if p > HEADROOM {
                return Err(format!("S{} exceeds {HEADROOM}", i + 1));
            }
            for j in 0..i {
                if headers[i].0 <= headers[j].1 && headers[j].0 <= headers[i].1 {
                    return Err(format!("H{} overlaps H{}", i + 1, j + 1));
                }
                if i < 3 && p + SIZE[i] == pad[j] + SIZE[j] {
                    return Err("choose distinct padded handshake and cookie sizes".into());
                }
            }
        }
        Ok(Self {
            pad,
            headers,
            auth,
            protection: Protection::parse("")?,
            random_trailers: false,
        })
    }
    pub fn configure(
        mut self,
        protection: Protection,
        random_trailers: bool,
    ) -> Result<Self, String> {
        if protection.enabled() && self.pad.iter().any(|&padding| padding < 12) {
            return Err("HEADER_PROTECTION_KEY requires S1, S2, S3 and S4 of at least 12".into());
        }
        self.protection = protection;
        self.random_trailers = random_trailers;
        Ok(self)
    }
    // Local input occupies buf[HEADROOM..]. Remote input starts at zero.
    // Return a borrowed slice so transport packets never need a second copy.
    pub fn translate<'a>(
        &mut self,
        outbound: bool,
        buf: &'a mut [u8],
        rng: &mut impl Read,
    ) -> io::Result<Option<(usize, &'a [u8])>> {
        let cipher = if !outbound && self.protection.enabled() {
            if buf.len() < 12 {
                return Ok(None);
            }
            self.protection.cipher(&buf[..12])?
        } else {
            None
        };
        let mut found = None;
        for (i, &size) in SIZE.iter().enumerate() {
            let start = if outbound { HEADROOM } else { self.pad[i] };
            if buf.len() < start + size
                || (i != 3 && (outbound || !self.random_trailers) && buf.len() != start + size)
            {
                continue;
            }
            let id = match &cipher {
                Some(cipher) => cipher.type_id(&buf[start..]).unwrap(),
                None => u32::from_le_bytes(buf[start..start + 4].try_into().unwrap()),
            };
            let Range(a, b) = self.headers[i];
            if if outbound {
                id == i as u32 + 1
            } else {
                (a..=b).contains(&id)
            } {
                found = Some((i, start));
                break;
            }
        }
        let Some((i, start)) = found else {
            return Ok(None);
        };
        let end = if !outbound && i != 3 {
            start + SIZE[i]
        } else {
            buf.len()
        };
        let msg = &mut buf[start..end];
        if let Some(cipher) = cipher {
            cipher.apply(msg, i + 1)?;
        }
        let target = if outbound {
            self.headers[i].pick(rng)?
        } else {
            i as u32 + 1
        };
        if let Some(auth) = &mut self.auth {
            let receiver = usize::from(!outbound);
            match i {
                0 | 1 => {
                    if !auth[receiver].handshake(msg, target) {
                        return Ok(None);
                    }
                }
                2 => {
                    if !auth[1 - receiver].reply(msg, rng)? {
                        return Ok(None);
                    }
                }
                _ => {}
            }
        }
        msg[..4].copy_from_slice(&target.to_le_bytes());
        let offset = if outbound {
            let from = start - self.pad[i];
            if from != start {
                rng.read_exact(&mut buf[from..start])?;
            }
            if let Some(cipher) = self.protection.cipher(&buf[from..start])? {
                cipher.apply(&mut buf[start..end], i + 1)?;
            }
            from
        } else {
            start
        };
        Ok(Some((i + 1, &buf[offset..end])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn normal() -> [Range; 4] {
        [Range(1, 1), Range(2, 2), Range(3, 3), Range(4, 4)]
    }
    #[test]
    fn check_all_lengths() {
        let mut w = Wire::new([0; 4], normal(), None).unwrap();
        for t in 0..=5u32 {
            for n in 0..=180 {
                let mut buf = [0; HEADROOM + 180];
                buf[HEADROOM..HEADROOM + 4].copy_from_slice(&t.to_le_bytes());
                let valid = matches!((t, n), (1, 148) | (2, 92) | (3, 64) | (4, 32..));
                assert_eq!(
                    w.translate(true, &mut buf[..HEADROOM + n], &mut io::empty())
                        .unwrap()
                        .is_some(),
                    valid
                );
            }
        }
    }
    #[test]
    fn range_limits_and_collisions() {
        let r = Range::parse("0-4294967295").unwrap();
        assert_eq!(r.pick(&mut io::repeat(255)).unwrap(), u32::MAX);
        assert!(Range::parse("2-1").is_err());
        assert!(Wire::new([0, 56, 0, 0], normal(), None).is_err());
        assert!(Wire::new([0; 4], [r; 4], None).is_err());
    }
    #[test]
    fn protected_trailers_are_trimmed_only_on_inbound_handshakes() {
        let protection = || Protection::parse(&"11".repeat(32)).unwrap();
        assert!(Wire::new([11; 4], normal(), None)
            .unwrap()
            .configure(protection(), true)
            .is_err());
        for (index, size) in SIZE.into_iter().enumerate() {
            let mut source = Wire::new([12; 4], normal(), None)
                .unwrap()
                .configure(protection(), true)
                .unwrap();
            let mut plain = vec![7; HEADROOM + size];
            plain[HEADROOM..HEADROOM + 4].copy_from_slice(&((index + 1) as u32).to_le_bytes());
            let original = plain[HEADROOM..].to_vec();
            let mut remote = source
                .translate(true, &mut plain, &mut io::repeat(8))
                .unwrap()
                .unwrap()
                .1
                .to_vec();
            remote.extend_from_slice(&[45; 17]);
            let mut strict = Wire::new([12; 4], normal(), None)
                .unwrap()
                .configure(protection(), false)
                .unwrap();
            if index != 3 {
                assert!(strict
                    .translate(false, &mut remote.clone(), &mut io::empty())
                    .unwrap()
                    .is_none());
            }
            let result = source
                .translate(false, &mut remote, &mut io::empty())
                .unwrap()
                .unwrap()
                .1;
            if index == 3 {
                assert_eq!(&result[..size], original);
                assert_eq!(&result[size..], &[45; 17]);
            } else {
                assert_eq!(result, original);
                let mut local = vec![0; HEADROOM];
                local.extend_from_slice(result);
                local.push(3);
                assert!(source
                    .translate(true, &mut local, &mut io::empty())
                    .unwrap()
                    .is_none());
            }
        }
    }
    #[test]
    fn keepalive_and_data_round_trip() {
        let mut h = normal();
        h[3] = Range(121, 122);
        let mut w = Wire::new([4, 8, 12, 16], h, None).unwrap();
        for n in [32, 132, 1424] {
            let mut buf = vec![42; HEADROOM + n];
            buf[HEADROOM..HEADROOM + 4].copy_from_slice(&4u32.to_le_bytes());
            let original = buf[HEADROOM..].to_vec();
            let (_, out) = w
                .translate(true, &mut buf, &mut io::repeat(255))
                .unwrap()
                .unwrap();
            assert_eq!(out.len(), n + 16);
            assert_eq!(&out[16..20], &122u32.to_le_bytes());
            let mut remote = out.to_vec();
            assert_eq!(
                w.translate(false, &mut remote, &mut io::empty())
                    .unwrap()
                    .unwrap()
                    .1,
                original
            );
        }
    }
}
