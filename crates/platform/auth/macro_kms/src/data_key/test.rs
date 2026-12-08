use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce as AesNonce};

use crate::error::CipherError;
use crate::types::{AeadCiphertext, Nonce};

use super::DataKey;

const KEY: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
];
const NONCE: [u8; 12] = [
    0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0xaa, 0xab,
];

#[test]
fn sealing_is_plain_aes_256_gcm_over_the_associated_data() {
    let expected = Aes256Gcm::new(&KEY.into())
        .encrypt(
            &AesNonce::from(NONCE),
            Payload {
                msg: b"value",
                aad: b"associated data",
            },
        )
        .unwrap();

    let sealed = DataKey::from_bytes(&KEY)
        .unwrap()
        .seal_with_nonce(Nonce::from_bytes(NONCE), b"associated data", b"value")
        .unwrap();

    assert_eq!(sealed.nonce, Nonce::from_bytes(NONCE));
    assert_eq!(sealed.ciphertext.as_bytes(), expected.as_slice());
}

#[test]
fn a_value_sealed_by_plain_aes_256_gcm_opens() {
    let ciphertext = Aes256Gcm::new(&KEY.into())
        .encrypt(
            &AesNonce::from(NONCE),
            Payload {
                msg: b"value",
                aad: b"associated data",
            },
        )
        .unwrap();

    let opened = DataKey::from_bytes(&KEY)
        .unwrap()
        .open(
            b"associated data",
            &Nonce::from_bytes(NONCE),
            &AeadCiphertext::new(ciphertext),
        )
        .unwrap();

    assert_eq!(opened.expose(), b"value");
}

#[test]
fn a_value_opens_only_under_its_associated_data() {
    let key = DataKey::from_bytes(&KEY).unwrap();
    let sealed = key.seal(b"account-1/session/peer1", b"value").unwrap();

    let opened = key
        .open(
            b"account-1/session/peer1",
            &sealed.nonce,
            &sealed.ciphertext,
        )
        .unwrap();
    let moved = key.open(
        b"account-1/session/peer2",
        &sealed.nonce,
        &sealed.ciphertext,
    );

    assert_eq!(opened.expose(), b"value");
    assert!(matches!(moved, Err(CipherError::Open)));
}

#[test]
fn a_data_key_of_any_other_length_is_refused() {
    let short = DataKey::from_bytes(&[0_u8; 16]);
    let long = DataKey::from_bytes(&[0_u8; 33]);

    assert!(matches!(short, Err(CipherError::InvalidDataKey)));
    assert!(matches!(long, Err(CipherError::InvalidDataKey)));
}
