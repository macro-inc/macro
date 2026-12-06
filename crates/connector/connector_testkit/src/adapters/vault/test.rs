use super::encoding::{ENCODING_VERSION, decode, encode};
use connector_core::model::Secret;

use super::*;
use crate::contracts::support::{credential_shapes, same_credential, user};

#[test]
fn every_credential_shape_encodes_and_decodes() {
    for (shape, c) in credential_shapes("unit") {
        let decoded = decode(&encode(&c)).unwrap_or_else(|| panic!("{shape} didn't decode"));
        assert!(same_credential(&decoded, &c), "{shape} decoded differently");
    }
}

#[test]
fn every_shape_has_its_own_tag() {
    let tags: std::collections::BTreeSet<u8> = credential_shapes("tags")
        .iter()
        .map(|(_, c)| encode(c)[1])
        .collect();
    assert_eq!(tags.len(), 5, "five shapes, five tags: {tags:?}");
}

#[test]
fn decoding_refuses_anything_but_one_whole_value() {
    for (shape, c) in credential_shapes("malformed") {
        let good = encode(&c);
        assert_eq!(good[0], ENCODING_VERSION);
        for len in 0..good.len() {
            assert!(decode(&good[..len]).is_none(), "{shape} cut to {len} bytes");
        }
        let mut longer = good.clone();
        longer.push(0);
        assert!(decode(&longer).is_none(), "{shape} with a trailing byte");
        let mut version = good.clone();
        version[0] = ENCODING_VERSION + 1;
        assert!(decode(&version).is_none(), "{shape} at another version");
        let mut tag = good.clone();
        tag[1] = 0xee;
        assert!(decode(&tag).is_none(), "{shape} with an unknown tag");
    }
}

#[test]
fn decoding_refuses_bad_option_bytes_and_invalid_utf8() {
    let c = Credential::Token {
        access: Secret("a".into()),
        refresh: None,
        expires_at: None,
    };
    let good = encode(&c);
    // version, tag, len(4), "a", refresh option byte, expiry option byte
    assert_eq!(good.len(), 9);
    let mut option = good.clone();
    option[7] = 2;
    assert!(decode(&option).is_none(), "an option byte of 2");
    let mut utf8 = good.clone();
    utf8[6] = 0xff;
    assert!(decode(&utf8).is_none(), "a string that isn't UTF-8");
}

fn alice() -> MacroUserId {
    user("vault-unit-alice@example.com")
}

fn key() -> Credential {
    Credential::Key(Secret("vault-unit-key".into()))
}

#[tokio::test]
async fn sealed_bytes_are_version_nonce_ciphertext_and_tag() {
    let id = ConnectionId("conn_unit".into());
    let sealed = FakeVault::new(1).seal(&alice(), &id, &key()).await.unwrap();
    assert_eq!(sealed.0[0], SEAL_VERSION);
    assert_eq!(
        sealed.0.len(),
        1 + NONCE_LEN + encoding::encode(&key()).len() + TAG_LEN
    );
}

#[tokio::test]
async fn the_seed_is_the_key() {
    let id = ConnectionId("conn_unit".into());
    let sealed = FakeVault::new(1).seal(&alice(), &id, &key()).await.unwrap();
    let opened = FakeVault::new(1)
        .open(&alice(), &id, &sealed)
        .await
        .unwrap();
    assert!(same_credential(&opened, &key()));
    let other = FakeVault::new(2).open(&alice(), &id, &sealed).await;
    assert!(
        matches!(other, Err(Error::NeedsReauth(ref named)) if named == &id),
        "another seed's vault must not open it: {other:?}"
    );
}

#[tokio::test]
async fn the_same_seed_replays_the_same_seals() {
    let id = ConnectionId("conn_unit".into());
    let (a, b) = (FakeVault::new(9), FakeVault::new(9));
    for _ in 0..3 {
        assert_eq!(
            a.seal(&alice(), &id, &key()).await.unwrap(),
            b.seal(&alice(), &id, &key()).await.unwrap()
        );
    }
}

#[tokio::test]
async fn an_unknown_seal_version_does_not_open() {
    let id = ConnectionId("conn_unit".into());
    let vault = FakeVault::new(1);
    let mut sealed = vault.seal(&alice(), &id, &key()).await.unwrap();
    sealed.0[0] = SEAL_VERSION + 1;
    assert_eq!(
        vault.open(&alice(), &id, &sealed).await.unwrap_err(),
        Error::NeedsReauth(id)
    );
}
