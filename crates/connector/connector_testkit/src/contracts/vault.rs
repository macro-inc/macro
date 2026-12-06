//! The `Vault` contract.

use connector_core::model::{ConnectionId, Credential, Error, MacroUserId, Sealed};
use connector_core::ports::outbound::Vault;

use super::support::{credential_shapes, same_credential, secrets_of, user};
use crate::canary::Canaries;

/// Every credential shape round-trips; the sealed bytes contain no secret in
/// the clear; a value sealed for one (user, connection) does not open for
/// another user or another connection; tampered bytes don't open.
///
/// In detail, case by case (each panics as `vault/<case>`):
///
/// - `round_trip`: every shape, with and without its optional parts, opens
///   to the same values.
/// - `no_clear_secret`: no secret appears in the sealed bytes, raw or
///   base64-encoded.
/// - `fresh_nonce`: sealing one credential twice gives different bytes (no
///   reused nonce or data key), and both open.
/// - `bound_to_user`, `bound_to_connection`: a value opens only for the
///   (user, connection) it was sealed for.
/// - `unambiguous_binding`: the binding can't be shifted between user and
///   connection (`a@b.test` + `.test1` is not `a@b.test.test` + `1`).
/// - `tampered`: a flipped bit anywhere, a truncation, an extension, or an
///   empty value doesn't open.
///
/// Every value that doesn't open is `Error::NeedsReauth` naming the
/// connection asked about: the stored credential is unusable and only a
/// reconnect replaces it.
pub async fn vault<V: Vault + ?Sized>(vault: &V) {
    round_trip(vault).await;
    no_clear_secret(vault).await;
    fresh_nonce(vault).await;
    bound_to_user(vault).await;
    bound_to_connection(vault).await;
    unambiguous_binding(vault).await;
    tampered(vault).await;
}

async fn sealed<V: Vault + ?Sized>(
    vault: &V,
    case: &str,
    user: &MacroUserId,
    id: &ConnectionId,
    c: &Credential,
) -> Sealed {
    vault
        .seal(user, id, c)
        .await
        .unwrap_or_else(|e| panic!("vault/{case}: seal failed: {e}"))
}

/// Panics unless `s` refuses to open for (`user`, `id`) with `NeedsReauth(id)`.
async fn refused<V: Vault + ?Sized>(
    vault: &V,
    case: &str,
    what: &str,
    user: &MacroUserId,
    id: &ConnectionId,
    s: &Sealed,
) {
    match vault.open(user, id, s).await {
        Err(Error::NeedsReauth(named)) if &named == id => {}
        Err(other) => panic!(
            "vault/{case}: {what} must be NeedsReauth({}), got {other:?}",
            id.0
        ),
        Ok(c) => panic!("vault/{case}: {what} must not open, but it opened to {c:?}"),
    }
}

async fn round_trip<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "round_trip";
    let alice = user("vault-round-trip-alice@example.com");
    let id = ConnectionId("conn_vault_rt".into());
    for (shape, c) in credential_shapes("round-trip") {
        let s = sealed(vault, CASE, &alice, &id, &c).await;
        let opened = vault
            .open(&alice, &id, &s)
            .await
            .unwrap_or_else(|e| panic!("vault/{CASE}: {shape} didn't open: {e}"));
        assert!(
            same_credential(&opened, &c),
            "vault/{CASE}: {shape} opened to {opened:?}, sealed {c:?} (secret values differ \
             if these look alike)"
        );
    }
}

async fn no_clear_secret<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "no_clear_secret";
    let alice = user("vault-clear-alice@example.com");
    let id = ConnectionId("conn_vault_clear".into());
    for (shape, c) in credential_shapes("in-the-clear") {
        let s = sealed(vault, CASE, &alice, &id, &c).await;
        let scan = Canaries::new(0);
        for secret in secrets_of(&c) {
            assert!(
                !s.0.windows(secret.len()).any(|w| w == secret.as_bytes()),
                "vault/{CASE}: a secret of {shape} is in the sealed bytes in the clear"
            );
            scan.register(secret);
        }
        let found = scan.found_in(&String::from_utf8_lossy(&s.0));
        assert!(
            found.is_empty(),
            "vault/{CASE}: {} secret(s) of {shape} are in the sealed bytes, encoded",
            found.len()
        );
    }
}

async fn fresh_nonce<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "fresh_nonce";
    let alice = user("vault-nonce-alice@example.com");
    let id = ConnectionId("conn_vault_nonce".into());
    for (shape, c) in credential_shapes("nonce") {
        let first = sealed(vault, CASE, &alice, &id, &c).await;
        let second = sealed(vault, CASE, &alice, &id, &c).await;
        assert_ne!(
            first, second,
            "vault/{CASE}: sealing {shape} twice must give different bytes"
        );
        for s in [first, second] {
            let opened = vault
                .open(&alice, &id, &s)
                .await
                .unwrap_or_else(|e| panic!("vault/{CASE}: {shape} didn't open: {e}"));
            assert!(
                same_credential(&opened, &c),
                "vault/{CASE}: {shape} opened to other values"
            );
        }
    }
}

async fn bound_to_user<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "bound_to_user";
    let alice = user("vault-bound-alice@example.com");
    let bob = user("vault-bound-bob@example.com");
    let id = ConnectionId("conn_vault_bound_1".into());
    for (shape, c) in credential_shapes("user-bound") {
        let s = sealed(vault, CASE, &alice, &id, &c).await;
        let what = format!("{shape} sealed for alice and opened as bob");
        refused(vault, CASE, &what, &bob, &id, &s).await;
    }
}

async fn bound_to_connection<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "bound_to_connection";
    let alice = user("vault-bound-alice@example.com");
    let bob = user("vault-bound-bob@example.com");
    let id = ConnectionId("conn_vault_bound_1".into());
    let other = ConnectionId("conn_vault_bound_2".into());
    for (shape, c) in credential_shapes("connection-bound") {
        let s = sealed(vault, CASE, &alice, &id, &c).await;
        let what = format!("{shape} sealed for connection 1 and opened as connection 2");
        refused(vault, CASE, &what, &alice, &other, &s).await;
        let what = format!("{shape} opened as another user and connection");
        refused(vault, CASE, &what, &bob, &other, &s).await;
    }
}

async fn unambiguous_binding<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "unambiguous_binding";
    // Joined without a separator, both pairs read "macro|a@b.test.test1".
    let (short, long) = (user("a@b.test"), user("a@b.test.test"));
    let (short_id, long_id) = (ConnectionId(".test1".into()), ConnectionId("1".into()));
    for (shape, c) in credential_shapes("binding") {
        let s = sealed(vault, CASE, &short, &short_id, &c).await;
        let what =
            format!("{shape} sealed for (a@b.test, .test1) and opened as (a@b.test.test, 1)");
        refused(vault, CASE, &what, &long, &long_id, &s).await;
        let s = sealed(vault, CASE, &long, &long_id, &c).await;
        let what =
            format!("{shape} sealed for (a@b.test.test, 1) and opened as (a@b.test, .test1)");
        refused(vault, CASE, &what, &short, &short_id, &s).await;
    }
}

async fn tampered<V: Vault + ?Sized>(vault: &V) {
    const CASE: &str = "tampered";
    let alice = user("vault-tamper-alice@example.com");
    let id = ConnectionId("conn_vault_tamper".into());
    for (shape, c) in credential_shapes("tamper") {
        let good = sealed(vault, CASE, &alice, &id, &c).await;
        let len = good.0.len();
        assert!(len > 0, "vault/{CASE}: {shape} sealed to nothing");

        let mut bad: Vec<(String, Vec<u8>)> = Vec::new();
        let mut positions = vec![0, 1, len / 3, len / 2, 2 * len / 3, len - 2, len - 1];
        positions.retain(|p| *p < len);
        positions.dedup();
        for p in positions {
            for bit in [0x01u8, 0x80] {
                let mut bytes = good.0.clone();
                bytes[p] ^= bit;
                bad.push((format!("bit {bit:#04x} of byte {p} flipped"), bytes));
            }
        }
        bad.push(("last byte cut".into(), good.0[..len - 1].to_vec()));
        bad.push(("cut in half".into(), good.0[..len / 2].to_vec()));
        bad.push(("empty".into(), Vec::new()));
        let mut longer = good.0.clone();
        longer.push(0);
        bad.push(("a byte appended".into(), longer));
        bad.push(("all zeros".into(), vec![0; len]));

        for (how, bytes) in bad {
            let what = format!("{shape} with {how}");
            refused(vault, CASE, &what, &alice, &id, &Sealed(bytes)).await;
        }
    }
}
