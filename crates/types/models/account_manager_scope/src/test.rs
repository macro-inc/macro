use agent_attribution::scope::SessionScope;

use super::*;
use AccountManagerScope::*;

#[test]
fn a_scope_is_stored_by_its_snake_case_name() {
    for scope in AccountManagerScope::ALL {
        assert_eq!(scope.as_str().parse::<AccountManagerScope>(), Ok(scope));
        assert_eq!(scope.to_string(), scope.as_str());
    }
    assert_eq!(MailRead.as_str(), "mail_read");
    assert_eq!(MailSend.as_str(), "mail_send");
}

#[test]
fn a_set_serializes_as_its_names_in_stored_order() {
    let set = ScopeSet::of(&[Databases, MailRead, Tasks]);
    assert_eq!(
        serde_json::to_string(&set).unwrap(),
        r#"["mail_read","tasks","databases"]"#
    );
    let parsed: ScopeSet = serde_json::from_str(r#"["tasks","databases","mail_read"]"#).unwrap();
    assert_eq!(parsed, set);
    assert_eq!(set.to_string(), "mail_read,tasks,databases");
}

#[test]
fn wire_input_refuses_an_unknown_name() {
    assert!(serde_json::from_str::<ScopeSet>(r#"["documents","crm"]"#).is_err());
}

#[test]
fn stored_names_this_build_does_not_know_are_dropped() {
    assert_eq!(
        ScopeSet::from_names_lossy(["documents", "crm", "mail_send"]),
        ScopeSet::of(&[Documents, MailSend])
    );
    assert!(ScopeSet::from_names_lossy(["crm"]).is_empty());
}

#[test]
fn a_request_that_names_no_scopes_asks_for_everything_but_sending_mail() {
    assert!(!ScopeSet::DEFAULT_REQUEST.contains(MailSend));
    assert_eq!(
        ScopeSet::DEFAULT_REQUEST.union(ScopeSet::of(&[MailSend])),
        ScopeSet::ALL
    );
}

#[test]
fn routes_are_matched_under_a_prefix_a_version_and_percent_encoding() {
    let mail = Requirement::AnyOf(ScopeSet::of(&[MailRead]));
    assert_eq!(requirement("GET", "/email/threads/abc"), mail);
    assert_eq!(requirement("GET", "/email/email/threads/abc"), mail);
    assert_eq!(requirement("HEAD", "/email/threads/abc"), mail);
    assert_eq!(
        requirement("GET", "/dss/v1/channels/abc"),
        Requirement::AnyOf(ScopeSet::of(&[Channels]))
    );
    assert_eq!(
        requirement("GET", "/dss/%64ocuments/abc"),
        Requirement::AnyOf(ScopeSet::of(&[Documents, Tasks]))
    );
    assert_eq!(requirement("GET", "/user/me"), Requirement::Base);
}

#[test]
fn a_literal_segment_beats_a_parameter() {
    assert_eq!(
        requirement("POST", "/documents/create_task"),
        Requirement::AnyOf(ScopeSet::of(&[Tasks]))
    );
    assert_eq!(
        requirement("GET", "/events/stream"),
        Requirement::Never,
        "the event stream isn't a calendar event"
    );
}

#[test]
fn a_path_no_operation_matches_is_never() {
    assert_eq!(requirement("GET", "/not-a-route"), Requirement::Never);
    assert_eq!(requirement("DELETE", "/user/me"), Requirement::Never);
    assert_eq!(requirement("GET", "relative/path"), Requirement::Never);
    assert_eq!(
        requirement("GET", "/documents/a/b/c/d/e"),
        Requirement::Never
    );
}

#[test]
fn routes_outside_the_seven_areas_are_never() {
    for (method, path) in [
        ("POST", "/chats/abc/tool/call"),
        ("GET", "/crm/pipelines"),
        ("POST", "/account-managers"),
        ("POST", "/user-api-keys"),
        ("POST", "/items/soup"),
        ("GET", "/events/stream"),
    ] {
        assert_eq!(
            requirement(method, path),
            Requirement::Never,
            "{method} {path}"
        );
    }
}

/// Access a manager could hand out or destroy for good, which revoking it
/// wouldn't take back: every route `NotAccountManager` refuses outright is
/// `NEVER` here too, so no grant reaches it.
#[test]
fn routes_that_outlast_revocation_are_never() {
    for (method, path) in [
        ("DELETE", "/documents/abc/permanent"),
        ("DELETE", "/projects/abc/permanent"),
        ("DELETE", "/chat/abc/permanent"),
        ("GET", "/channels/abc/join-link"),
        ("POST", "/channels/abc/participants"),
        ("DELETE", "/initiatives/abc"),
        ("POST", "/channels/abc/webhook"),
        ("GET", "/databases/abc/webhooks"),
        ("POST", "/bots"),
        ("POST", "/connectors"),
        ("POST", "/ai-billing/credits/purchase"),
    ] {
        assert_eq!(
            requirement(method, path),
            Requirement::Never,
            "{method} {path}"
        );
    }
}

#[test]
fn a_grant_meets_a_requirement_with_any_listed_scope() {
    let documents = ScopeSet::of(&[Documents]);
    assert_eq!(Requirement::Base.check(ScopeSet::EMPTY), Ok(()));
    assert_eq!(
        Requirement::AnyOf(ScopeSet::of(&[Documents, Tasks])).check(documents),
        Ok(())
    );
    assert_eq!(
        Requirement::AnyOf(ScopeSet::of(&[MailSend])).check(documents),
        Err(ScopeRefusal::Needs(ScopeSet::of(&[MailSend])))
    );
    assert_eq!(
        Requirement::Never.check(ScopeSet::ALL),
        Err(ScopeRefusal::NotForManagers)
    );
}

#[test]
fn the_fullest_form_of_a_path_decides() {
    assert_eq!(
        requirement("PATCH", "/email/threads/archived"),
        Requirement::AnyOf(ScopeSet::of(&[MailRead])),
        "not the channel thread route under an /email prefix"
    );
    assert_eq!(
        requirement("PATCH", "/dss/threads/abc"),
        Requirement::AnyOf(ScopeSet::of(&[Channels]))
    );
}

/// Sending mail is exactly what reaches others from the mailbox: every mail
/// send a run that sends nothing is refused, plus the two steps that finish
/// a pending send. The other mail entries in that list are refused to
/// managers outright.
#[test]
fn sending_mail_covers_the_mail_sends() {
    let never = [
        "/email/fusionauth_resend",
        "/email/agent-mailbox/messages",
        "/email/agent-mailbox/messages/{id}/reply",
        "/email/agent-mailbox/me/snapshots",
        "/email/links/imap",
        "/email/links/imap/discover",
    ];
    let mail_send = Requirement::AnyOf(ScopeSet::of(&[MailSend]));
    for (method, path) in SessionScope::sends() {
        if !path.starts_with("/email/") {
            continue;
        }
        let expected = if never.contains(path) {
            Requirement::Never
        } else {
            mail_send
        };
        assert_eq!(requirement(method, path), expected, "{method} {path}");
    }
    let finishing = [
        ("POST", "/email/drafts/{id}/resolve"),
        ("POST", "/email/draft-transfers/{id}/recover"),
    ];
    for (method, path, requirement) in catalog() {
        if *requirement != mail_send {
            continue;
        }
        let sends = SessionScope::sends().iter().any(|(listed, template)| {
            listed == method && agent_attribution::scope::matches(path, template)
        });
        assert!(
            sends || finishing.contains(&(*method, *path)),
            "{method} {path} sends mail but isn't a send"
        );
    }
}

#[test]
fn mail_read_reaches_receipt_history_but_never_names_the_managed_person() {
    for path in [
        "/email/read-receipts",
        "/email/threads/thread/read-receipts",
        "/email/threads/thread/read-receipts/message",
    ] {
        assert!(
            requirement("GET", path)
                .check(ScopeSet::of(&[MailRead]))
                .is_ok()
        );
        assert!(
            requirement("GET", path)
                .check(ScopeSet::of(&[Tasks]))
                .is_err()
        );
    }
    assert!(
        requirement("POST", "/email/threads/thread/read-receipts/message/open")
            .check(ScopeSet::ALL)
            .is_err()
    );
}
