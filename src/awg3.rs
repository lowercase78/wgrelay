//! AmneziaWG 3 outer header protection. Tunnel ciphertext stays unchanged.
//! Matches amneziawg-go/v3 v3.1.20261221 device/send.go and receive.go.
use base64::{engine::general_purpose::STANDARD, Engine};
use chacha20::{
    cipher::{KeyIvInit, StreamCipher},
    ChaCha20,
};
use std::io;

const NONCE_SIZE: usize = 12;
const MESSAGE_SIZES: [usize; 4] = [148, 92, 64, 32];

pub struct Protection {
    key: Option<[u8; 32]>,
}

/// One packet's cipher, advanced by the first four bytes used to identify it.
/// The same type mask can examine each candidate S1-S4 offset without consuming
/// any more keystream. Applying it consumes this object exactly once.
pub struct PacketCipher {
    cipher: ChaCha20,
    type_mask: [u8; 4],
}

impl Protection {
    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(Self { key: None });
        }
        let error = || {
            String::from(
                "HEADER_PROTECTION_KEY requires 64 hexadecimal digits or a base64 32-byte key",
            )
        };
        let key: [u8; 32] = if value.len() == 64 {
            let mut key = [0; 32];
            for (i, pair) in value.as_bytes().chunks_exact(2).enumerate() {
                let hex = |byte: u8| match byte {
                    b'0'..=b'9' => Some(byte - b'0'),
                    b'a'..=b'f' => Some(byte - b'a' + 10),
                    b'A'..=b'F' => Some(byte - b'A' + 10),
                    _ => None,
                };
                key[i] = (hex(pair[0]).ok_or_else(error)? << 4) | hex(pair[1]).ok_or_else(error)?;
            }
            key
        } else {
            STANDARD
                .decode(value)
                .map_err(|_| error())?
                .try_into()
                .map_err(|_| error())?
        };
        // Upstream uses its all-zero HeaderCipherKey as the disabled value.
        Ok(Self {
            key: key.iter().any(|&byte| byte != 0).then_some(key),
        })
    }

    pub fn enabled(&self) -> bool {
        self.key.is_some()
    }

    pub fn cipher(&self, prefix: &[u8]) -> io::Result<Option<PacketCipher>> {
        let Some(key) = &self.key else {
            return Ok(None);
        };
        let nonce: &[u8; NONCE_SIZE] = prefix
            .get(..NONCE_SIZE)
            .and_then(|value| value.try_into().ok())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "header protection requires at least 12 prefix bytes",
                )
            })?;
        let mut cipher = ChaCha20::new(key.into(), nonce.into());
        let mut type_mask = [0; 4];
        cipher.apply_keystream(&mut type_mask);
        Ok(Some(PacketCipher { cipher, type_mask }))
    }
}

impl PacketCipher {
    pub fn type_id(&self, packet: &[u8]) -> Option<u32> {
        let mut value: [u8; 4] = packet.get(..4)?.try_into().ok()?;
        for (byte, mask) in value.iter_mut().zip(self.type_mask) {
            *byte ^= mask;
        }
        Some(u32::from_le_bytes(value))
    }

    pub fn apply(mut self, packet: &mut [u8], kind: usize) -> io::Result<()> {
        let valid = kind
            .checked_sub(1)
            .and_then(|index| MESSAGE_SIZES.get(index))
            .is_some_and(|&size| {
                if kind == 4 {
                    packet.len() >= size
                } else {
                    packet.len() == size
                }
            });
        if !valid {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid message type or length for header protection",
            ));
        }
        // Handshake and cookie messages are protected in full. Transport
        // protection covers only the 16-byte header preceding AEAD ciphertext.
        let limit = if kind == 4 { 16 } else { packet.len() };
        for (byte, mask) in packet[..4].iter_mut().zip(self.type_mask) {
            *byte ^= mask;
        }
        self.cipher.apply_keystream(&mut packet[4..limit]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> Protection {
        Protection::parse("000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f")
            .unwrap()
    }

    #[test]
    fn key_formats_and_disabled_value() {
        assert!(!Protection::parse("").unwrap().enabled());
        assert!(!Protection::parse(&"00".repeat(32)).unwrap().enabled());
        assert!(!Protection::parse(&STANDARD.encode([0; 32]))
            .unwrap()
            .enabled());
        assert_eq!(
            key().key,
            Protection::parse(&STANDARD.encode(std::array::from_fn::<_, 32, _>(|i| i as u8)))
                .unwrap()
                .key
        );
        for value in ["01", "x", &"gg".repeat(32), &STANDARD.encode([1; 31])] {
            assert!(Protection::parse(value).is_err());
        }
        assert!(Protection::parse("")
            .unwrap()
            .cipher(&[])
            .unwrap()
            .is_none());
        assert!(key().cipher(&[0; 11]).is_err());
    }

    #[test]
    fn ietf_chacha20_rfc8439_block_vector() {
        // RFC 8439 section 2.3.2 specifies block counter 1 for this key/nonce.
        // AWG starts at counter 0, so its second 64-byte block must match it.
        let nonce = [0, 0, 0, 9, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let mut message = [0; 148];
        key()
            .cipher(&nonce)
            .unwrap()
            .unwrap()
            .apply(&mut message, 1)
            .unwrap();
        let expected = [
            0x10, 0xf1, 0xe7, 0xe4, 0xd1, 0x3b, 0x59, 0x15, 0x50, 0x0f, 0xdd, 0x1f, 0xa3, 0x20,
            0x71, 0xc4, 0xc7, 0xd1, 0xf4, 0xc7, 0x33, 0xc0, 0x68, 0x03, 0x04, 0x22, 0xaa, 0x9a,
            0xc3, 0xd4, 0x6c, 0x4e, 0xd2, 0x82, 0x64, 0x46, 0x07, 0x9f, 0xaa, 0x09, 0x14, 0xc2,
            0xd7, 0x05, 0xd9, 0x8b, 0x02, 0xa2, 0xb5, 0x12, 0x9c, 0xd1, 0xde, 0x16, 0x4e, 0xb9,
            0xcb, 0xd0, 0x83, 0xe8, 0xa2, 0x50, 0x3c, 0x4e,
        ];
        assert_eq!(&message[64..128], &expected);
    }

    #[test]
    fn packet_types_and_transport_payload_round_trip() {
        let protection = key();
        let nonce = [17; 12];
        for (index, size) in MESSAGE_SIZES.into_iter().enumerate() {
            let kind = index + 1;
            let mut message = vec![99; size + usize::from(kind == 4) * 1200];
            message[..4].copy_from_slice(&(kind as u32).to_le_bytes());
            let original = message.clone();
            protection
                .cipher(&nonce)
                .unwrap()
                .unwrap()
                .apply(&mut message, kind)
                .unwrap();
            assert_ne!(&message[..4], &original[..4]);
            if kind == 4 {
                assert_eq!(&message[16..], &original[16..]);
            }
            let decoder = protection.cipher(&nonce).unwrap().unwrap();
            assert_eq!(decoder.type_id(&message), Some(kind as u32));
            assert_eq!(decoder.type_id(&message), Some(kind as u32));
            assert_eq!(decoder.type_id(&message[..3]), None);
            decoder.apply(&mut message, kind).unwrap();
            assert_eq!(message, original);
        }
    }

    #[test]
    fn invalid_packet_lengths_are_rejected_without_modification() {
        let protection = key();
        for kind in 0..=5 {
            for size in [0, 3, 15, 31, 63, 65, 91, 93, 147, 149] {
                let mut message = vec![8; size];
                let result = protection
                    .cipher(&[4; 12])
                    .unwrap()
                    .unwrap()
                    .apply(&mut message, kind);
                let valid = kind == 4 && size >= 32;
                assert_eq!(result.is_ok(), valid, "kind={kind}, size={size}");
                if !valid {
                    assert_eq!(message, vec![8; size]);
                }
            }
        }
    }
}
