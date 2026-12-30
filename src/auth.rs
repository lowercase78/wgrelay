//! WireGuard MAC1 includes the four-byte type. Verify it before translating it.
//! Cookie replies bind that MAC1 as associated data, in both directions.
use base64::{engine::general_purpose::STANDARD, Engine};
use blake2s_simd::{Params, State};
use chacha20poly1305::{AeadInOut, KeyInit, Tag, XChaCha20Poly1305, XNonce};
use std::{
    io::{self, Read},
    time::{Duration, Instant},
};

type Mac = [u8; 16];
struct Pending {
    index: [u8; 4],
    before: Mac,
    after: Mac,
}

// One state for each destination. Only one router and one server per instance.
pub struct Auth {
    mac_key: [u8; 32],
    cookie_key: [u8; 32],
    pending: Option<Pending>,
    cookie: Option<(Mac, Instant)>,
}
fn mac(key: &[u8], data: &[u8]) -> Mac {
    Params::new()
        .hash_length(16)
        .key(key)
        .hash(data)
        .as_bytes()
        .try_into()
        .unwrap()
}
impl Auth {
    pub fn new(public: &str, name: &str) -> Result<Self, String> {
        let key = STANDARD
            .decode(public)
            .ok()
            .filter(|k| k.len() == 32 && k.iter().any(|b| *b != 0))
            .ok_or_else(|| format!("{name} must be a base64 WireGuard public key"))?;
        let derive = |label: &[u8]| {
            *State::new()
                .update(label)
                .update(&key)
                .finalize()
                .as_array()
        };
        Ok(Self {
            mac_key: derive(b"mac1----"),
            cookie_key: derive(b"cookie--"),
            pending: None,
            cookie: None,
        })
    }
    // Caller has already checked the type-specific exact length (92 or 148).
    pub fn handshake(&mut self, msg: &mut [u8], new_type: u32) -> bool {
        let n = msg.len() - 32;
        let before = mac(&self.mac_key, &msg[..n]);
        if before != msg[n..n + 16] {
            return false;
        }
        let cookie = if msg[n + 16..] != [0; 16] {
            let Some((key, since)) = self.cookie else {
                return false;
            };
            if since.elapsed() >= Duration::from_secs(120)
                || mac(&key, &msg[..n + 16]) != msg[n + 16..]
            {
                return false;
            }
            Some(key)
        } else {
            None
        };
        msg[..4].copy_from_slice(&new_type.to_le_bytes());
        let after = mac(&self.mac_key, &msg[..n]);
        msg[n..n + 16].copy_from_slice(&after);
        if let Some(key) = cookie {
            let second = mac(&key, &msg[..n + 16]);
            msg[n + 16..].copy_from_slice(&second);
        }
        self.pending = Some(Pending {
            index: msg[4..8].try_into().unwrap(),
            before,
            after,
        });
        true
    }
    // A cookie travels in the opposite direction to the associated handshake.
    pub fn reply(&mut self, msg: &mut [u8], rng: &mut impl Read) -> io::Result<bool> {
        let Some(p) = &self.pending else {
            return Ok(false);
        };
        if msg[4..8] != p.index {
            return Ok(false);
        }
        let cipher = XChaCha20Poly1305::new(&self.cookie_key.into());
        let mut nonce = XNonce::try_from(&msg[8..32]).unwrap();
        let tag = Tag::try_from(&msg[48..64]).unwrap();
        let mut cookie: Mac = msg[32..48].try_into().unwrap();
        if cipher
            .decrypt_inout_detached(&nonce, &p.after, cookie.as_mut_slice().into(), &tag)
            .is_err()
        {
            return Ok(false);
        }
        let mut sealed = cookie;
        rng.read_exact(&mut nonce)?;
        let tag = cipher
            .encrypt_inout_detached(&nonce, &p.before, sealed.as_mut_slice().into())
            .map_err(|_| io::Error::other("cookie reply encoding failed"))?;
        msg[8..32].copy_from_slice(&nonce);
        msg[32..48].copy_from_slice(&sealed);
        msg[48..64].copy_from_slice(&tag);
        self.cookie = Some((cookie, Instant::now()));
        self.pending = None;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authenticated_handshake_and_cookie() {
        let mut state = Auth::new(&STANDARD.encode([55; 32]), "test").unwrap();
        let mut hs = [0; 148];
        hs[0] = 1;
        hs[4] = 7;
        assert!(!state.handshake(&mut hs, 123));
        let original = mac(&state.mac_key, &hs[..116]);
        hs[116..132].copy_from_slice(&original);
        let mut retry = hs;
        assert!(state.handshake(&mut hs, 123));
        let mut reply = [0; 64];
        reply[0] = 3;
        reply[4] = 7;
        let cipher = XChaCha20Poly1305::new(&state.cookie_key.into());
        let cookie = [8; 16];
        reply[32..48].copy_from_slice(&cookie);
        let tag = cipher
            .encrypt_inout_detached(
                &XNonce::default(),
                &hs[116..132],
                (&mut reply[32..48]).into(),
            )
            .unwrap();
        reply[48..].copy_from_slice(&tag);
        let mut bad = reply;
        bad[63] ^= 1;
        assert!(!state.reply(&mut bad, &mut io::repeat(1)).unwrap());
        assert!(state.reply(&mut reply, &mut io::repeat(1)).unwrap());
        let tag = Tag::try_from(&reply[48..]).unwrap();
        cipher
            .decrypt_inout_detached(
                &[1; 24].into(),
                &original,
                (&mut reply[32..48]).into(),
                &tag,
            )
            .unwrap();
        assert_eq!(&reply[32..48], &cookie);
        let auth = mac(&cookie, &retry[..132]);
        retry[132..].copy_from_slice(&auth);
        assert!(state.handshake(&mut retry, 124));
        assert_eq!(&retry[132..], &mac(&cookie, &retry[..132]));
    }
}
