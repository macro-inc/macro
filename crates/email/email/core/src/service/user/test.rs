use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use chrono::Utc;
use macro_user_id::{email::EmailStr, user_id::MacroUserIdStr};
use uuid::Uuid;

use crate::{
    models::{
        EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET, EmailBackfillStatus, EmailInboxDetails,
        EmailSyncStatus, Link, LinkLabel, RawEmailRecipientScore, UserEmailLinkSettings,
        UserProvider,
    },
    ports::{EmailUserRepo, EmailUserService},
};

use super::super::EmailServiceImpl;
use super::draft_sender_is_signal;
use crate::models::EmailFilter;

mod senders;

type ScoreRequest = (Vec<Uuid>, Vec<String>, usize, usize);

#[derive(Clone, Default)]
struct FakeUserRepo {
    inboxes: Vec<Link>,
    usable_inboxes: Option<Vec<Link>>,
    labels: HashMap<Uuid, Vec<LinkLabel>>,
    details: Vec<EmailInboxDetails>,
    raw_recipient_scores: Vec<RawEmailRecipientScore>,
    requested_users: Arc<Mutex<Vec<MacroUserIdStr<'static>>>>,
    requested_label_links: Arc<Mutex<Vec<Uuid>>>,
    requested_score_args: Arc<Mutex<Vec<ScoreRequest>>>,
}

impl EmailUserRepo for FakeUserRepo {
    async fn user_sender_filters(
        &self,
        _link_id: Uuid,
    ) -> Result<Vec<crate::models::EmailFilter>, crate::models::EmailErr> {
        Ok(vec![])
    }
    async fn user_accessible_inboxes(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Link>, crate::models::EmailErr> {
        self.requested_users.lock().unwrap().push(macro_id);
        Ok(self.inboxes.clone())
    }

    async fn user_usable_inboxes(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<Link>, crate::models::EmailErr> {
        self.requested_users.lock().unwrap().push(macro_id);
        Ok(self
            .usable_inboxes
            .clone()
            .unwrap_or_else(|| self.inboxes.clone()))
    }

    async fn user_labels_for_link(
        &self,
        link_id: Uuid,
    ) -> Result<Vec<LinkLabel>, crate::models::EmailErr> {
        self.requested_label_links.lock().unwrap().push(link_id);
        Ok(self.labels.get(&link_id).cloned().unwrap_or_default())
    }

    async fn user_inbox_details(
        &self,
        macro_id: MacroUserIdStr<'static>,
    ) -> Result<Vec<EmailInboxDetails>, crate::models::EmailErr> {
        self.requested_users.lock().unwrap().push(macro_id);
        Ok(self.details.clone())
    }

    async fn user_email_recipient_scores_for_links(
        &self,
        link_ids: &[Uuid],
        excluded_emails: &[String],
        per_link_message_limit: usize,
        limit: usize,
    ) -> Result<Vec<RawEmailRecipientScore>, crate::models::EmailErr> {
        self.requested_score_args.lock().unwrap().push((
            link_ids.to_vec(),
            excluded_emails.to_vec(),
            per_link_message_limit,
            limit,
        ));
        Ok(self.raw_recipient_scores.clone())
    }
}

fn service(repo: FakeUserRepo) -> EmailServiceImpl<FakeUserRepo, (), (), (), (), ()> {
    EmailServiceImpl {
        email_repo: repo,
        frecency_service: (),
        enqueuer: (),
        crm_service: (),
        entity_access_management_service: (),
        macro_event_broker: (),
        sent_undo_delay_secs: 0,
        markdown_renderer: std::sync::Arc::new(
            crate::markdown_body::UnavailableMarkdownBodyRenderer,
        ),
        sender_provider: Arc::new(crate::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: Arc::new(crate::shared_thread_replies::NoSharedThreadReplies),
    }
}

fn user_id() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|viewer@example.com").unwrap()
}

fn link(id: Uuid, owner: &str) -> Link {
    Link {
        id,
        macro_id: MacroUserIdStr::try_from_email(owner).unwrap(),
        fusionauth_user_id: "internal-auth-id".to_owned(),
        email_address: EmailStr::try_from(owner.to_owned()).unwrap(),
        provider: UserProvider::Gmail,
        is_sync_active: true,
        is_primary: true,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

fn label(id: Uuid, link_id: Uuid, name: &str) -> LinkLabel {
    LinkLabel {
        id,
        link_id,
        provider_label_id: name.to_uppercase(),
        name: name.to_owned(),
        created_at: Utc::now(),
        message_list_visibility: crate::models::MessageListVisibility::Show,
        label_list_visibility: crate::models::LabelListVisibility::LabelShow,
        type_: crate::models::LabelType::User,
    }
}

#[tokio::test]
async fn labels_are_aggregated_across_owned_and_delegated_inboxes_in_order() {
    let owned = Uuid::from_u128(1);
    let delegated = Uuid::from_u128(2);
    let owned_label = label(Uuid::from_u128(10), owned, "Owned");
    let delegated_label = label(Uuid::from_u128(20), delegated, "Delegated");
    let repo = FakeUserRepo {
        inboxes: vec![
            link(owned, "viewer@example.com"),
            link(delegated, "delegate@example.com"),
        ],
        labels: HashMap::from([
            (owned, vec![owned_label.clone()]),
            (delegated, vec![delegated_label.clone()]),
        ]),
        ..Default::default()
    };
    let requested_users = Arc::clone(&repo.requested_users);
    let requested_label_links = Arc::clone(&repo.requested_label_links);

    let labels = service(repo)
        .get_user_email_labels(user_id())
        .await
        .unwrap();

    assert_eq!(
        labels.iter().map(|label| label.id).collect::<Vec<_>>(),
        vec![owned_label.id, delegated_label.id]
    );
    assert_eq!(*requested_users.lock().unwrap(), vec![user_id()]);
    assert_eq!(
        *requested_label_links.lock().unwrap(),
        vec![owned, delegated]
    );
}

#[tokio::test]
async fn links_are_scoped_to_the_user_and_enriched_by_domain_policy() {
    let link_id = Uuid::from_u128(30);
    let now = Utc::now();
    let repo = FakeUserRepo {
        details: vec![EmailInboxDetails {
            id: link_id,
            macro_id: MacroUserIdStr::try_from_email("delegate@example.com").unwrap(),
            email_address: EmailStr::try_from("delegate@example.com".to_owned()).unwrap(),
            photo_url: Some("https://example.com/photo.png".to_owned()),
            provider: UserProvider::Gmail,
            is_sync_active: true,
            removing: false,
            needs_reauth: false,
            mailbox_unavailable: false,
            settings: UserEmailLinkSettings {
                signature_on_replies_forwards: true,
                signature: Some("<p>Regards</p>".to_owned()),
                alias_signatures: vec![],
            },
            sender_name: None,
            is_primary: true,
            latest_backfill_status: Some(EmailBackfillStatus::InProgress),
            needs_calendar_permission: true,
            calendar_disabled: true,
            has_calendar_data: true,
            created_at: now,
            updated_at: now,
        }],
        ..Default::default()
    };
    let requested_users = Arc::clone(&repo.requested_users);

    let links = service(repo).get_user_email_links(user_id()).await.unwrap();

    assert_eq!(*requested_users.lock().unwrap(), vec![user_id()]);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].id, link_id);
    assert_eq!(links[0].sync_status, EmailSyncStatus::Syncing);
    assert_eq!(
        links[0].settings.signature.as_deref(),
        Some("<p>Regards</p>")
    );
}

#[test]
fn own_address_and_domain_overrides_apply_to_offline_drafts() {
    let filter = |address: Option<&str>, domain: Option<&str>, important| EmailFilter {
        id: uuid::Uuid::nil(),
        link_id: uuid::Uuid::nil(),
        created_at: chrono::Utc::now(),
        email_address: address.map(str::to_owned),
        email_domain: domain.map(str::to_owned),
        is_important: important,
    };
    assert!(draft_sender_is_signal("sender@example.com", &[]));
    let noise = filter(None, Some("EXAMPLE.COM"), false);
    assert!(!draft_sender_is_signal(
        "sender@example.com",
        std::slice::from_ref(&noise)
    ));
    assert!(draft_sender_is_signal(
        "sender@example.com",
        &[noise, filter(Some("Sender@Example.com"), None, true)]
    ));
    assert!(!draft_sender_is_signal(
        "sender@example.com",
        &[
            filter(None, Some("example.com"), true),
            filter(Some("sender@example.com"), None, false)
        ]
    ));
}

#[tokio::test]
async fn recipient_scores_aggregate_accessible_inboxes_and_filter_automated_addresses() {
    let primary_id = Uuid::from_u128(101);
    let delegated_id = Uuid::from_u128(102);
    let mut delegated = link(delegated_id, "team-shared@example.com");
    delegated.is_primary = false;
    let primary = link(primary_id, "viewer@example.com");
    let repo = FakeUserRepo {
        inboxes: vec![delegated, primary],
        raw_recipient_scores: vec![
            RawEmailRecipientScore {
                email: "no-reply@example.com".to_owned(),
                frecency_ms: 9_000,
                last_sent_ms: 9_000,
            },
            RawEmailRecipientScore {
                email: "review@noreply.example.com".to_owned(),
                frecency_ms: 8_500,
                last_sent_ms: 8_500,
            },
            RawEmailRecipientScore {
                email: "not-an-email".to_owned(),
                frecency_ms: 8_000,
                last_sent_ms: 8_000,
            },
            RawEmailRecipientScore {
                email: "frequent@example.com".to_owned(),
                frecency_ms: 5_000,
                last_sent_ms: 4_000,
            },
            RawEmailRecipientScore {
                email: "support@example.com".to_owned(),
                frecency_ms: 3_000,
                last_sent_ms: 3_000,
            },
            RawEmailRecipientScore {
                email: "third@example.com".to_owned(),
                frecency_ms: 2_000,
                last_sent_ms: 2_000,
            },
        ],
        ..Default::default()
    };
    let score_args = Arc::clone(&repo.requested_score_args);

    let scores = service(repo)
        .get_user_email_recipient_scores(user_id(), 2)
        .await
        .unwrap();

    assert_eq!(
        scores
            .iter()
            .map(|row| (row.user_id.as_ref(), row.frecency_ms, row.last_sent_ms))
            .collect::<Vec<_>>(),
        vec![
            ("macro|frequent@example.com", 5_000, 4_000),
            ("macro|support@example.com", 3_000, 3_000),
        ]
    );
    let calls = score_args.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, vec![primary_id, delegated_id]);
    assert_eq!(
        calls[0].1,
        vec![
            "team-shared@example.com".to_owned(),
            "viewer@example.com".to_owned()
        ]
    );
    assert_eq!(calls[0].2, EMAIL_RECIPIENT_SCORE_TOTAL_MESSAGE_BUDGET / 2);
    assert_eq!(calls[0].3, 102);
}

#[tokio::test]
async fn recipient_scores_skip_repository_when_user_has_no_inboxes() {
    let repo = FakeUserRepo::default();
    let score_args = Arc::clone(&repo.requested_score_args);

    let scores = service(repo)
        .get_user_email_recipient_scores(user_id(), 500)
        .await
        .unwrap();

    assert!(scores.is_empty());
    assert!(score_args.lock().unwrap().is_empty());
}

#[tokio::test]
async fn recipient_scores_keep_viewers_own_primary_inbox_ahead_of_newer_delegated_primaries() {
    let own_primary_id = Uuid::from_u128(1);
    let mut own_primary = link(own_primary_id, "viewer@example.com");
    own_primary.created_at = Utc::now() - chrono::Duration::days(365);

    let mut inboxes = vec![own_primary];
    for i in 0..22_u128 {
        let mut delegated = link(
            Uuid::from_u128(1_000 + i),
            &format!("delegated-{i}@example.com"),
        );
        delegated.macro_id =
            MacroUserIdStr::try_from_email(&format!("delegated-{i}@example.com")).unwrap();
        delegated.is_primary = true;
        delegated.created_at = Utc::now() - chrono::Duration::minutes(i as i64);
        inboxes.push(delegated);
    }

    let repo = FakeUserRepo {
        inboxes,
        ..Default::default()
    };
    let score_args = Arc::clone(&repo.requested_score_args);

    service(repo)
        .get_user_email_recipient_scores(user_id(), 500)
        .await
        .unwrap();

    let calls = score_args.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0.len(), 20);
    assert_eq!(calls[0].0[0], own_primary_id);
}

#[tokio::test]
async fn recipient_scores_read_only_usable_inboxes_excluding_removing() {
    let active_id = Uuid::from_u128(10);
    let removing_id = Uuid::from_u128(11);
    let active = link(active_id, "active@example.com");
    let removing = link(removing_id, "removing@example.com");
    let repo = FakeUserRepo {
        inboxes: vec![active.clone(), removing],
        usable_inboxes: Some(vec![active]),
        ..Default::default()
    };
    let score_args = Arc::clone(&repo.requested_score_args);

    service(repo)
        .get_user_email_recipient_scores(user_id(), 500)
        .await
        .unwrap();

    let calls = score_args.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].0, vec![active_id]);
    assert_eq!(
        calls[0].1,
        vec![
            "active@example.com".to_owned(),
            "viewer@example.com".to_owned()
        ]
    );
}
