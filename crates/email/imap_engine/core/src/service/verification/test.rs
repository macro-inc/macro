use super::*;

/// A verification request for `owner` signing in as `username`.
pub fn request(owner: &str, username: &str) -> VerifyRequest {
    let login = Login {
        endpoint: Endpoint {
            host: "mail.example.net".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: username.into(),
        },
        password: Secret("synthetic-password".into()),
    };
    VerifyRequest {
        user_id: owner.into(),
        email: "owner@example.net".to_owned().try_into().unwrap(),
        imap: login.clone(),
        smtp: login,
        confirmed_hosts: vec!["mail.example.net".into()],
    }
}

#[test]
fn owner_scope_is_stable_but_changes_with_key_or_purpose() {
    let first = VerificationScopeKey::derive("synthetic-first-auth-key").unwrap();
    let same = VerificationScopeKey::derive("synthetic-first-auth-key").unwrap();
    let rotated = VerificationScopeKey::derive("synthetic-rotated-auth-key").unwrap();
    let digest = first.owner_scope("owner").unwrap();
    assert_eq!(digest, same.owner_scope("owner").unwrap());
    assert_ne!(digest, rotated.owner_scope("owner").unwrap());
    assert_ne!(digest, first.discovery_scope("owner").unwrap());
    let mut different_purpose =
        Hmac::<Sha256>::new_from_slice(b"synthetic-first-auth-key").unwrap();
    different_purpose.update(b"macro/imap/different-purpose/v1");
    let other = VerificationScopeKey(Zeroizing::new(
        different_purpose.finalize().into_bytes().into(),
    ));
    assert_ne!(digest, other.owner_scope("owner").unwrap());
}

#[test]
fn one_owner_trying_another_users_login_never_counts_against_that_user() {
    let key = VerificationScopeKey::derive("synthetic-test-auth-key").unwrap();
    let attacker = admission(&request("attacker", "victim@example.net"), &key).unwrap();
    let victim = admission(&request("victim", "victim@example.net"), &key).unwrap();
    assert_eq!(
        attacker.attempts,
        [(key.owner_scope("attacker").unwrap(), 10)]
    );
    assert!(
        !attacker
            .attempts
            .iter()
            .chain(&attacker.failures)
            .any(|scope| victim.attempts.contains(scope))
    );
    // Rejected logins count only against the provider host, shared by all.
    let host = format!("{:x}", Sha256::digest("host:mail.example.net"));
    for admitted in [&attacker, &victim] {
        assert_eq!(
            admitted.failures,
            [(host.clone(), 1000)],
            "identical protocol endpoints share one host window"
        );
    }
    assert!(
        !attacker
            .failures
            .iter()
            .any(|(scope, _)| scope.contains("victim"))
    );
}

#[test]
fn an_empty_auth_key_cannot_initialize_verification_admission() {
    assert!(matches!(
        VerificationScopeKey::derive(" "),
        Err(Error::Invalid)
    ));
}

#[test]
fn stored_owner_scope_cannot_be_reconstructed_from_an_email_dictionary() {
    let input = request("macro|owner@example.net", "mailbox@example.net");
    let key = VerificationScopeKey::derive("synthetic-test-auth-key").unwrap();
    let admitted = admission(&input, &key).unwrap();
    let reversible = format!("{:x}", Sha256::digest("owner:macro|owner@example.net"));
    assert!(
        !admitted
            .attempts
            .iter()
            .chain(&admitted.failures)
            .any(|(scope, _)| scope == &reversible || scope.contains("owner@example.net"))
    );
}

#[test]
fn discovery_has_its_own_bounded_window_per_owner() {
    let key = VerificationScopeKey::derive("synthetic-test-auth-key").unwrap();
    let (owner, limit) = discovery_scope("owner", &key).unwrap();
    assert_eq!(limit, 30);
    assert_ne!(owner, discovery_scope("other", &key).unwrap().0);
    let verification = admission(&request("owner", "mailbox@example.net"), &key).unwrap();
    assert!(
        !verification
            .attempts
            .iter()
            .any(|(scope, _)| scope == &owner)
    );
    assert!(!owner.contains("owner"));
}
