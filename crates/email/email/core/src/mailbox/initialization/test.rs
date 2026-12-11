use super::*;

fn fixtures() -> (
    InitializeMailbox,
    VerifiedMailboxGrant,
    InitializationSnapshot,
) {
    let actor = MacroUserIdStr::try_from("macro|actor@example.com".to_owned()).unwrap();
    let owner = Uuid::now_v7();
    (
        InitializeMailbox {
            attempt: Uuid::now_v7(),
            actor,
            actor_fusion_id: owner,
            completion: None,
            force_share: false,
        },
        VerifiedMailboxGrant {
            scopes: vec![
                "User.Read".into(),
                "Mail.ReadWrite".into(),
                "Mail.Send".into(),
            ],
            calendar_requested: false,
            id: Uuid::now_v7(),
            generation: 1,
            owner,
            email: "mailbox@example.com".into(),
            tenant_id: "tenant".into(),
            mailbox_id: "mailbox".into(),
        },
        InitializationSnapshot {
            entitlement: crate::inbox_entitlement::InboxConnectionFacts {
                professional: false,
                accessible_inboxes: 0,
                reconnecting: false,
            },
            existing: Some(ExistingMailbox {
                id: Uuid::now_v7(),
                owner: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
                grant_id: Some(Uuid::now_v7()),
                grant_generation: 1,
                sync_generation: 1,
                tenant_id: Some("tenant".into()),
                mailbox_id: Some("mailbox".into()),
                actor_has_access: false,
                owner_account_exists: true,
                being_removed: false,
            }),
            account_for_email: None,
        },
    )
}

#[test]
fn another_users_secondary_inbox_requires_explicit_sharing() {
    let (mut request, grant, snapshot) = fixtures();
    assert!(matches!(
        decide(&request, &grant, &snapshot),
        Err(InitializationError::SharingConfirmation { .. })
    ));
    request.force_share = true;
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Promote
    );
}

#[test]
fn sharing_consent_cannot_replace_a_different_microsoft_identity() {
    let (mut request, mut grant, snapshot) = fixtures();
    request.force_share = true;
    grant.mailbox_id = "recycled-address".into();
    assert!(matches!(
        decide(&request, &grant, &snapshot),
        Err(InitializationError::IdentityConflict)
    ));
}

#[test]
fn existing_delegate_can_reconnect_without_promoting_the_owner() {
    let (request, grant, mut snapshot) = fixtures();
    snapshot.existing.as_mut().unwrap().actor_has_access = true;
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Reconnect
    );
}

#[test]
fn verified_mailbox_account_uses_existing_scoped_delegation() {
    let (request, grant, mut snapshot) = fixtures();
    snapshot.existing.as_mut().unwrap().owner =
        MacroUserIdStr::try_from("macro|mailbox@example.com".to_owned()).unwrap();
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Delegate
    );
}

#[test]
fn new_mailbox_uses_existing_macro_identity_without_moving_the_oauth_owner() {
    let (request, grant, mut snapshot) = fixtures();
    snapshot.existing = None;
    let owner = MacroUserIdStr::try_from("macro|mailbox@example.com".to_owned()).unwrap();
    snapshot.account_for_email = Some(owner.clone());
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Create { owner }
    );
    assert_eq!(grant.owner, request.actor_fusion_id);
}

#[test]
fn the_addresss_own_account_takes_its_inbox_over_instead_of_sharing_it() {
    let (mut request, mut grant, mut snapshot) = fixtures();
    grant.email = "actor@example.com".into();
    snapshot.account_for_email = Some(request.actor.clone());
    for force_share in [false, true] {
        request.force_share = force_share;
        assert_eq!(
            decide(&request, &grant, &snapshot).unwrap(),
            InitializationDecision::Rehome {
                owner: request.actor.clone()
            }
        );
    }
}

#[test]
fn another_connector_hands_the_inbox_to_the_addresss_account() {
    let (request, grant, mut snapshot) = fixtures();
    let account = MacroUserIdStr::try_from("macro|mailbox@example.com".to_owned()).unwrap();
    snapshot.account_for_email = Some(account.clone());
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Rehome { owner: account }
    );
}

#[test]
fn an_inbox_whose_owner_account_is_gone_has_no_one_to_share_with() {
    let (mut request, grant, mut snapshot) = fixtures();
    snapshot.existing.as_mut().unwrap().owner_account_exists = false;
    for force_share in [false, true] {
        request.force_share = force_share;
        assert_eq!(
            decide(&request, &grant, &snapshot).unwrap(),
            InitializationDecision::Rehome {
                owner: request.actor.clone()
            }
        );
    }
    let existing = snapshot.existing.as_mut().unwrap();
    existing.owner = MacroUserIdStr::try_from("macro|mailbox@example.com".to_owned()).unwrap();
    assert_eq!(
        decide(&request, &grant, &snapshot).unwrap(),
        InitializationDecision::Rehome {
            owner: request.actor.clone()
        },
        "an edge to the deleted address account cannot be written"
    );
}

#[test]
fn an_inbox_being_removed_is_neither_shared_nor_reconnected() {
    let (request, grant, mut snapshot) = fixtures();
    let existing = snapshot.existing.as_mut().unwrap();
    existing.being_removed = true;
    existing.owner = request.actor.clone();
    assert!(matches!(
        decide(&request, &grant, &snapshot),
        Err(InitializationError::InboxBeingRemoved)
    ));
}

#[test]
fn a_departing_link_holds_its_address_for_a_different_mailbox_until_it_is_gone() {
    let (request, mut grant, mut snapshot) = fixtures();
    grant.mailbox_id = "recycled-address".into();
    for (being_removed, owner_account_exists) in [(true, true), (false, false)] {
        let existing = snapshot.existing.as_mut().unwrap();
        existing.being_removed = being_removed;
        existing.owner_account_exists = owner_account_exists;
        assert!(matches!(
            decide(&request, &grant, &snapshot),
            Err(InitializationError::InboxBeingRemoved)
        ));
    }
}

const ADOPTED: Uuid = Uuid::from_u128(7);

/// A repository whose attempt stored `completion`, and that adopts the
/// mailbox into [`ADOPTED`] once asked to commit.
struct Attempt {
    receipt: Option<Uuid>,
    completion: Option<LinkCompletionDigest>,
    committed: std::sync::Mutex<bool>,
}

impl Attempt {
    fn completed_by(token: &LinkCompletionToken) -> Self {
        Self {
            receipt: None,
            completion: Some(token.digest()),
            committed: std::sync::Mutex::new(false),
        }
    }
    fn committed(&self) -> bool {
        *self.committed.lock().unwrap()
    }
}

impl MailboxInitializationRepository for Attempt {
    async fn recognizes(&self, _: &InitializeMailbox) -> Result<bool, InitializationError> {
        Ok(true)
    }
    async fn completed(&self, _: &InitializeMailbox) -> Result<Option<Uuid>, InitializationError> {
        Ok(self.receipt)
    }
    async fn completion(
        &self,
        _: &InitializeMailbox,
    ) -> Result<Option<LinkCompletionDigest>, InitializationError> {
        Ok(self.completion)
    }
    async fn inspect(
        &self,
        _: &InitializeMailbox,
        _: &VerifiedMailboxGrant,
    ) -> Result<InitializationSnapshot, InitializationError> {
        let (_, _, mut snapshot) = fixtures();
        snapshot.existing = None;
        Ok(snapshot)
    }
    async fn commit(
        &self,
        _: &InitializeMailbox,
        _: &VerifiedMailboxGrant,
        _: &InitializationSnapshot,
        _: InitializationDecision,
    ) -> Result<Uuid, InitializationError> {
        *self.committed.lock().unwrap() = true;
        Ok(ADOPTED)
    }
}

struct Grant(VerifiedMailboxGrant);

impl CompletedMailboxGrantSource for Grant {
    async fn completed_grant(
        &self,
        _: Uuid,
        _: Uuid,
    ) -> Result<VerifiedMailboxGrant, InitializationError> {
        Ok(self.0.clone())
    }
}

async fn initialize(
    repo: Attempt,
    completion: Option<LinkCompletionToken>,
) -> (Result<Uuid, InitializationError>, bool) {
    let (mut request, grant, _) = fixtures();
    request.completion = completion;
    let service = MailboxInitializationService::new(repo, Grant(grant));
    let result = service.initialize(request).await;
    (result, service.repo.committed())
}

#[tokio::test]
async fn the_consenting_browsers_token_finishes_the_attempt() {
    let token = LinkCompletionToken::generate();
    let (result, committed) = initialize(Attempt::completed_by(&token), Some(token)).await;
    assert_eq!(result.unwrap(), ADOPTED);
    assert!(committed);
}

#[tokio::test]
async fn an_owner_without_the_consenting_browsers_token_adopts_nothing() {
    let token = LinkCompletionToken::generate();
    for presented in [None, Some(LinkCompletionToken::generate())] {
        let (result, committed) = initialize(Attempt::completed_by(&token), presented).await;
        assert!(matches!(result, Err(InitializationError::InvalidAttempt)));
        assert!(!committed);
    }

    let mut unproven = Attempt::completed_by(&token);
    unproven.completion = None;
    let (result, committed) = initialize(unproven, Some(token)).await;
    assert!(matches!(result, Err(InitializationError::InvalidAttempt)));
    assert!(!committed);
}

#[tokio::test]
async fn a_retry_after_adoption_reads_its_receipt_without_the_token() {
    let mut adopted = Attempt::completed_by(&LinkCompletionToken::generate());
    adopted.receipt = Some(ADOPTED);
    let (result, committed) = initialize(adopted, None).await;
    assert_eq!(result.unwrap(), ADOPTED);
    assert!(!committed);
}
