use super::*;

fn reason(messages: &[&str]) -> Reason {
    let messages = messages
        .iter()
        .map(|message| SecretString::new((*message).to_owned()))
        .collect::<Vec<_>>();
    Reason::classify(&messages)
}

#[test]
fn known_openbao_messages_classify_to_their_reason() {
    for (message, expected) in [
        ("Vault is sealed", Reason::Sealed),
        (
            "local node not active but active cluster node not found",
            Reason::Standby,
        ),
        ("permission denied", Reason::PermissionDenied),
        (
            "1 error occurred:\n\t* permission denied\n\n",
            Reason::PermissionDenied,
        ),
        (
            "role \"provisioner\" could not be found",
            Reason::RoleNotFound,
        ),
        (
            "error validating token: invalid audience (aud) claim: audience claim does not match any expected audience",
            Reason::JwtRejected,
        ),
        (
            "error validating claims: claim \"team_id\" does not match any associated bound claim values",
            Reason::JwtRejected,
        ),
        ("failed to verify id token signature", Reason::JwtRejected),
        ("invalid token", Reason::InvalidToken),
        ("namespace not found", Reason::NamespaceNotFound),
        ("path is already in use at passwords/", Reason::PathInUse),
        (
            "namespace \"team-x/\" is being created or deleted",
            Reason::NamespaceBusy,
        ),
        (
            "check-and-set parameter did not match the current version",
            Reason::CasMismatch,
        ),
        (
            "1 error occurred:\n\t* unsupported path\n\n",
            Reason::UnsupportedPath,
        ),
        (
            "request path \"x\": rate limit quota exceeded",
            Reason::RateLimited,
        ),
        ("internal error", Reason::InternalError),
    ] {
        assert_eq!(reason(&[message]), expected, "{message}");
    }
}

#[test]
fn matching_ignores_case_and_scans_every_message() {
    assert_eq!(reason(&["OpenBao IS SEALED"]), Reason::Sealed);
    assert_eq!(
        reason(&["something unrelated", "permission denied"]),
        Reason::PermissionDenied
    );
}

#[test]
fn sealed_wins_over_the_generic_messages_it_comes_with() {
    assert_eq!(
        reason(&["permission denied", "Vault is sealed"]),
        Reason::Sealed
    );
}

#[test]
fn no_messages_and_unknown_messages_have_their_own_reasons() {
    assert_eq!(reason(&[]), Reason::NoMessage);
    assert_eq!(reason(&["synthetic-provider-secret"]), Reason::Unrecognized);
}

#[test]
fn transport_failures_name_their_kind() {
    assert_eq!(Error::local(Cause::Timeout).reason(), Reason::Timeout);
    assert_eq!(Error::local(Cause::Transport).reason(), Reason::Transport);
    assert_eq!(
        Error::local(Cause::InvalidResponse).reason(),
        Reason::InvalidResponse
    );
    assert_eq!(
        Error::local(Cause::InvalidInput).reason(),
        Reason::InvalidInput
    );
}

#[test]
fn formatting_names_the_reason_never_the_message() {
    let error = Error::response(
        Cause::Authentication,
        403,
        vec![SecretString::new(
            "permission denied for synthetic-secret".into(),
        )],
    );
    let text = format!("{error} {error:?}");
    assert!(text.contains("permission_denied"), "{text}");
    assert!(text.contains("403"), "{text}");
    assert!(!text.contains("synthetic-secret"), "{text}");
}

#[test]
fn outside_a_call_span_no_operation_is_claimed() {
    let error = Error::local(Cause::Transport);
    assert_eq!(error.operation(), None);
}
