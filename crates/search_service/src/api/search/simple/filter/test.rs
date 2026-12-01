use super::*;
use axum::http::StatusCode;
use axum::response::IntoResponse;

#[test]
fn search_rejects_the_crm_email_filters_with_a_bad_request() {
    for (filters, field) in [
        (
            item_filters::EmailFilters {
                crm_domains: vec!["example.com".into()],
                ..Default::default()
            },
            "crm_domains",
        ),
        (
            item_filters::EmailFilters {
                crm_addresses: vec!["someone@example.com".into()],
                ..Default::default()
            },
            "crm_addresses",
        ),
    ] {
        let error = reject_unsupported_email_filters(&filters).unwrap_err();
        assert!(error.to_string().contains(field));
        assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
    }
}

#[test]
fn search_accepts_email_filters_it_applies() {
    let filters = item_filters::EmailFilters {
        project_ids: vec!["folder".into()],
        ..Default::default()
    };
    assert!(reject_unsupported_email_filters(&filters).is_ok());
}

#[test]
fn search_rejects_more_folders_than_it_scopes_to() {
    let filters = item_filters::EmailFilters {
        project_ids: (0..=MAX_EMAIL_PROJECTS).map(|n| n.to_string()).collect(),
        ..Default::default()
    };
    let error = reject_unsupported_email_filters(&filters).unwrap_err();
    assert!(error.to_string().contains("project_ids"));
    assert_eq!(error.into_response().status(), StatusCode::BAD_REQUEST);
}

#[test]
fn from_me_asks_for_mail_from_the_callers_own_inboxes() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(mail_senders(None, Vec::new(), &[]), MailSenders::Anyone);
    assert_eq!(
        mail_senders(Some(true), own.clone(), &[]),
        MailSenders::Only(EmailSenderCondition {
            addresses: own.clone(),
            exclude: false,
        })
    );
    assert_eq!(
        mail_senders(Some(false), own.clone(), &[]),
        MailSenders::Only(EmailSenderCondition {
            addresses: own,
            exclude: true,
        })
    );
    assert_eq!(
        mail_senders(Some(true), Vec::new(), &[]),
        MailSenders::Nobody,
        "a caller who owns no inbox sent no mail"
    );
    assert_eq!(
        mail_senders(Some(false), Vec::new(), &[]),
        MailSenders::Anyone
    );
}

fn joined(me: bool, addresses: &[&str]) -> MailFrom {
    MailFrom {
        me,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    }
}

fn only(addresses: &[&str]) -> MailSenders {
    MailSenders::Only(EmailSenderCondition {
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
        exclude: false,
    })
}

#[test]
fn senders_joined_by_or_ask_for_mail_from_any_of_them() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(
        mail_senders(None, own.clone(), &[joined(true, &["bo@example.com"])]),
        only(&["ana@example.com", "ana@example.org", "bo@example.com"]),
        "me or Bo"
    );
    assert_eq!(
        mail_senders(
            None,
            Vec::new(),
            &[joined(false, &["bo@example.com", "cy@example.com"])]
        ),
        only(&["bo@example.com", "cy@example.com"])
    );
    assert_eq!(
        mail_senders(None, Vec::new(), &[joined(true, &["bo@example.com"])]),
        only(&["bo@example.com"]),
        "a caller who owns no inbox still finds Bo's mail"
    );
    assert_eq!(
        mail_senders(None, own.clone(), &[joined(true, &["Ana@Example.com"])]),
        only(&["ana@example.com", "ana@example.org"]),
        "one of my own addresses is named once"
    );
}

#[test]
fn mails_own_from_me_keeps_the_joined_senders_that_are_mine_or_not() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];
    let me_or_bo = [joined(true, &["bo@example.com"])];

    assert_eq!(
        mail_senders(Some(false), own.clone(), &me_or_bo),
        only(&["bo@example.com"]),
        "never my own mail after -from:me"
    );
    assert_eq!(
        mail_senders(Some(true), own.clone(), &me_or_bo),
        only(&["ana@example.com", "ana@example.org"]),
        "only my own mail after from:me"
    );
    assert_eq!(
        mail_senders(
            Some(true),
            own.clone(),
            &[joined(false, &["Ana@Example.org", "bo@example.com"])]
        ),
        only(&["Ana@Example.org"]),
        "my own address among them is me"
    );
    assert_eq!(
        mail_senders(
            Some(true),
            own.clone(),
            &[joined(false, &["bo@example.com"])]
        ),
        MailSenders::Nobody,
        "no mail is from me and from Bo"
    );
    assert_eq!(
        mail_senders(Some(false), own, &[joined(false, &["ana@example.org"])]),
        MailSenders::Nobody
    );
}

#[test]
fn every_from_joined_by_or_must_hold() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(false, &["cy@example.com", "bo@example.com"]),
                joined(true, &["Bo@Example.com"]),
            ]
        ),
        only(&["bo@example.com"])
    );
    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(true, &["cy@example.com"]),
                joined(true, &["bo@example.com"])
            ]
        ),
        only(&["ana@example.com", "ana@example.org"])
    );
    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(true, &["cy@example.com"]),
                joined(false, &["ana@example.org", "bo@example.com"]),
            ]
        ),
        only(&["ana@example.org"]),
        "my own address in one is me in the other"
    );
    assert_eq!(
        mail_senders(
            None,
            own,
            &[
                joined(false, &["bo@example.com"]),
                joined(false, &["cy@example.com"])
            ]
        ),
        MailSenders::Nobody,
        "a message has one sender"
    );
}

#[test]
fn mentioned_users_match_as_the_index_stores_them_whichever_form_they_arrive_in() {
    assert_eq!(
        super::user_mentions(&[
            "macro|ada@example.com".to_string(),
            "user:macro|bo@example.com".to_string(),
        ]),
        ["user:macro|ada@example.com", "user:macro|bo@example.com"]
    );
}
