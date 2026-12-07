use std::collections::BTreeMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use connector_core::model::{Error, Secret};

use super::*;

/// base64 of 32 bytes of 0x01, 0x02, 0x03.
const KEY_1: &str = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE=";
const KEY_2: &str = "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI=";
const KEY_3: &str = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=";

fn sealer(current: u32, keys: &[(u32, &str)]) -> AesSealer {
    AesSealer::new(&SealerKeys {
        current,
        keys: keys
            .iter()
            .map(|(id, key)| (*id, Secret((*key).to_owned())))
            .collect(),
    })
    .expect("valid keys")
}

#[tokio::test]
async fn round_trips_under_its_aad_only() {
    let sealer = sealer(1, &[(1, KEY_1)]);
    let sealed = sealer.seal(b"session:1", b"pkce verifier").await.unwrap();

    assert_eq!(
        sealer.open(b"session:1", &sealed).await.unwrap(),
        b"pkce verifier"
    );
    assert_eq!(
        sealer.open(b"session:2", &sealed).await,
        Err(Error::Unavailable)
    );
    assert_eq!(sealer.open(b"", &sealed).await, Err(Error::Unavailable));
}

#[tokio::test]
async fn every_seal_takes_a_fresh_nonce() {
    let sealer = sealer(1, &[(1, KEY_1)]);
    let first = sealer.seal(b"aad", b"same").await.unwrap();
    let second = sealer.seal(b"aad", b"same").await.unwrap();

    assert_ne!(first, second);
    assert_eq!(sealer.open(b"aad", &second).await.unwrap(), b"same");
}

#[tokio::test]
async fn tampered_values_are_unavailable() {
    let sealer = sealer(1, &[(1, KEY_1)]);
    let sealed = sealer.seal(b"aad", b"client secret").await.unwrap();

    for at in 0..sealed.len() {
        let mut bad = sealed.clone();
        bad[at] ^= 0x01;
        assert_eq!(
            sealer.open(b"aad", &bad).await,
            Err(Error::Unavailable),
            "byte {at} flipped"
        );
    }
    for length in [0, 1, 5, 16, sealed.len() - 1] {
        assert_eq!(
            sealer.open(b"aad", &sealed[..length]).await,
            Err(Error::Unavailable),
            "cut to {length} bytes"
        );
    }
    let mut longer = sealed.clone();
    longer.push(0);
    assert_eq!(sealer.open(b"aad", &longer).await, Err(Error::Unavailable));
}

/// Pins the layout: `0x01 ‖ key ID ‖ nonce ‖ ciphertext ‖ tag`, sealed under
/// key 7 with a fixed nonce. If this fails, stored values stop opening.
/// `GOLDEN` was checked against Python's `cryptography` AESGCM with the same
/// key, nonce, header and aad.
#[tokio::test]
async fn opens_a_value_in_the_stored_layout() {
    let sealer = sealer(7, &[(7, KEY_1)]);
    let nonce = [9u8; 12];
    let sealed = sealer.seal_with_nonce(nonce, b"aad", b"hello").unwrap();

    assert_eq!(&sealed[..5], &[1, 0, 0, 0, 7]);
    assert_eq!(&sealed[5..17], &nonce);
    assert_eq!(sealed.len(), 5 + 12 + 5 + 16);
    assert_eq!(STANDARD.encode(&sealed), GOLDEN);
    assert_eq!(
        sealer
            .open(b"aad", &STANDARD.decode(GOLDEN).unwrap())
            .await
            .unwrap(),
        b"hello"
    );
}

const GOLDEN: &str = "AQAAAAcJCQkJCQkJCQkJCQmsakuioRcU43Abr2x5MNJk5Om6V1A=";

#[tokio::test]
async fn rotation_keeps_old_values_opening_until_their_key_is_dropped() {
    let before = sealer(1, &[(1, KEY_1)]);
    let old = before.seal(b"aad", b"old").await.unwrap();

    // Step 1: the new key is added, the old one still seals.
    let added = sealer(1, &[(1, KEY_1), (2, KEY_2)]);
    assert_eq!(added.open(b"aad", &old).await.unwrap(), b"old");

    // Step 2: the new key seals; old values still open.
    let rotated = sealer(2, &[(1, KEY_1), (2, KEY_2)]);
    let new = rotated.seal(b"aad", b"new").await.unwrap();
    assert_eq!(&new[..5], &[1, 0, 0, 0, 2]);
    assert_eq!(rotated.open(b"aad", &old).await.unwrap(), b"old");
    assert_eq!(added.open(b"aad", &new).await.unwrap(), b"new");

    // Step 3: the old key is dropped; its values no longer open.
    let dropped = sealer(2, &[(2, KEY_2)]);
    assert_eq!(dropped.open(b"aad", &new).await.unwrap(), b"new");
    assert_eq!(dropped.open(b"aad", &old).await, Err(Error::Unavailable));

    // Another key under the same ID doesn't open it either.
    let impostor = sealer(2, &[(2, KEY_3)]);
    assert_eq!(impostor.open(b"aad", &new).await, Err(Error::Unavailable));
}

#[test]
fn refuses_unusable_keys() {
    let keys = |current, entries: &[(u32, &str)]| SealerKeys {
        current,
        keys: entries
            .iter()
            .map(|(id, key)| (*id, Secret((*key).to_owned())))
            .collect(),
    };

    assert_eq!(
        AesSealer::new(&keys(2, &[(1, KEY_1)])).err(),
        Some(SealerKeyError::NoCurrentKey(2))
    );
    assert_eq!(
        AesSealer::new(&keys(1, &[])).err(),
        Some(SealerKeyError::NoCurrentKey(1))
    );
    assert_eq!(
        AesSealer::new(&keys(1, &[(1, KEY_1), (2, "not base64!")])).err(),
        Some(SealerKeyError::Malformed(2))
    );
    // 31 bytes.
    assert_eq!(
        AesSealer::new(&keys(
            1,
            &[(1, "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQ==")]
        ))
        .err(),
        Some(SealerKeyError::Malformed(1))
    );
}

#[test]
fn reads_the_service_secrets_shape_and_never_prints_a_key() {
    let keys: SealerKeys = serde_json::from_str(&format!(
        r#"{{ "current": 2, "keys": {{ "1": "{KEY_1}", "2": "{KEY_2}" }} }}"#
    ))
    .unwrap();

    assert_eq!(keys.current, 2);
    assert_eq!(
        keys.keys,
        BTreeMap::from([(1, Secret(KEY_1.to_owned())), (2, Secret(KEY_2.to_owned()))])
    );

    let sealer = AesSealer::new(&keys).unwrap();
    for debug in [format!("{keys:?}"), format!("{sealer:?}")] {
        assert!(!debug.contains(KEY_1) && !debug.contains(KEY_2), "{debug}");
    }
}
