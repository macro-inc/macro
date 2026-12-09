//! CRM-scoped email (`crm_domains`) through the Soup service: which email
//! authorization failures leave the email source out of the page and which
//! still fail the request.
use super::*;
use email_core::models::EmailThreadPreview;
use item_filters::ast::{
    calendar_event::CalendarEventLiteral, call::CallLiteral, chat::ChatLiteral,
    document::DocumentLiteral, project::ProjectLiteral,
};

const USER: &str = "macro|test@example.com";
const TEAM: Uuid = Uuid::from_u128(0x7e);
const DOCUMENT: Uuid = Uuid::from_u128(0xd0c);

/// Builds the error a stubbed email service fails with.
type MakeEmailErr = fn() -> EmailErr;

/// Fails every email preview request with the error `make` builds.
struct FailingEmailPreviewService {
    make: MakeEmailErr,
    calls: Arc<Mutex<usize>>,
}

impl EmailPreviewServiceReadOnly for FailingEmailPreviewService {
    async fn get_email_thread_previews(
        &self,
        req: email_core::models::GetEmailsRequest,
    ) -> Result<PaginatedCursor<EnrichedEmailThreadPreview, Uuid, SimpleSortMethod, ()>, EmailErr>
    {
        assert!(req.crm_scope.is_some(), "the request carries the CRM scope");
        *self.calls.lock().unwrap() += 1;
        Err((self.make)())
    }
}

async fn crm_domain_soup(make: MakeEmailErr) -> (Result<Vec<String>, SoupErr>, usize) {
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let mut soup_mock = MockSoupRepo::new();
    soup_mock
        .expect_unexpanded_generic_cursor_soup()
        .returning(|_params| {
            Box::pin(async move {
                Ok(vec![SoupItem::Document(soup_document_uuid_with_updated(
                    DOCUMENT,
                    Default::default(),
                ))])
            })
        });
    let calls = Arc::new(Mutex::new(0));
    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );

    let result = SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        FailingEmailPreviewService {
            make,
            calls: calls.clone(),
        },
        NoopCommsService,
        NoopCallRecordQueryService,
        NoOpCrmService,
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::default(),
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: vec![Uuid::from_u128(0x11)],
            soup_type: SoupType::UnExpanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(
                SimpleSortMethod::UpdatedAt,
                EntityFilters {
                    email_filters: item_filters::EmailFilters {
                        crm_domains: vec!["example.com".to_string()],
                        ..item_filters::EmailFilters::default()
                    },
                    ..EntityFilters::default()
                },
            ),
            user,
        },
        Some(team_receipt),
    )
    .await
    .map(|output| {
        output
            .type_erase()
            .items
            .iter()
            .map(|item| item.entity().entity_id.to_string())
            .collect()
    });
    let calls = *calls.lock().unwrap();
    (result, calls)
}

#[tokio::test]
async fn unknown_crm_domain_omits_email_threads() {
    let (result, calls) =
        crm_domain_soup(|| EmailErr::CrmDomainNotFound("example.com".to_string())).await;

    let ids = result.expect("an unknown CRM domain is not a server error");
    assert_eq!(calls, 1);
    assert_eq!(
        ids,
        vec![DOCUMENT.to_string()],
        "other sources keep their items"
    );
}

#[tokio::test]
async fn not_permitted_crm_domain_omits_email_threads() {
    let (result, calls) =
        crm_domain_soup(|| EmailErr::CrmDomainNotPermitted("example.com".to_string())).await;

    let ids = result.expect("an archived company's domain is not a server error");
    assert_eq!(calls, 1);
    assert_eq!(
        ids,
        vec![DOCUMENT.to_string()],
        "other sources keep their items"
    );
}

#[tokio::test]
async fn other_email_errors_still_fail_the_request() {
    let cases: [(MakeEmailErr, &str); 5] = [
        (|| EmailErr::CrmDisabledForTeam, "CrmDisabledForTeam"),
        (|| EmailErr::Unauthorized, "Unauthorized"),
        (
            || EmailErr::CrmAddressNotFound("contact@example.com".to_string()),
            "CrmAddressNotFound",
        ),
        (
            || EmailErr::CrmAddressNotPermitted("contact@example.com".to_string()),
            "CrmAddressNotPermitted",
        ),
        (
            || EmailErr::RepoErr(anyhow::anyhow!("database unavailable")),
            "RepoErr",
        ),
    ];
    for (make, name) in cases {
        let (result, _) = crm_domain_soup(make).await;
        let err = result.expect_err(name);
        assert!(
            matches!(err, SoupErr::EmailErr(_)),
            "{name} should stay an email error, got {err:?}"
        );
    }
}

#[derive(Debug, Clone)]
struct RecordedEmailCall {
    crm_scope: Option<item_filters::ast::CrmScope>,
    has_team_receipt: bool,
    link_ids: Vec<Uuid>,
    filter: Option<Arc<Expr<EmailLiteral>>>,
}

#[derive(Clone, Default)]
struct CrmRecordEmailService {
    calls: Arc<Mutex<Vec<RecordedEmailCall>>>,
    scoped_rows: Arc<Vec<EmailThreadPreview>>,
    viewer_rows: Arc<Vec<EmailThreadPreview>>,
}

impl EmailPreviewServiceReadOnly for CrmRecordEmailService {
    async fn get_email_thread_previews(
        &self,
        req: email_core::models::GetEmailsRequest,
    ) -> Result<PaginatedCursor<EnrichedEmailThreadPreview, Uuid, SimpleSortMethod, ()>, EmailErr>
    {
        self.calls.lock().unwrap().push(RecordedEmailCall {
            crm_scope: req.crm_scope.clone(),
            has_team_receipt: req.team_receipt.is_some(),
            link_ids: req.link_ids.clone(),
            filter: req.query.filter().clone(),
        });
        let rows = if req.crm_scope.is_some() {
            &self.scoped_rows
        } else {
            &self.viewer_rows
        };
        let (cursor_id, cursor_ts) = req.query.vals();
        let mut eligible: Vec<EnrichedEmailThreadPreview> = rows
            .iter()
            .filter(|row| match (cursor_ts, cursor_id) {
                (Some(ts), Some(id)) => (row.updated_at, row.id) < (*ts, *id),
                _ => true,
            })
            .cloned()
            .map(EnrichedEmailThreadPreview::plain)
            .collect();
        eligible.sort_by_key(|row| std::cmp::Reverse((row.thread.updated_at, row.thread.id)));
        let limit = req.limit.unwrap_or(100) as usize;
        Ok(eligible
            .into_iter()
            .paginate_on(limit, SimpleSortMethod::UpdatedAt)
            .into_page())
    }
}

fn preview_row(id: Uuid, updated_secs: i64, link_id: Uuid) -> EmailThreadPreview {
    let ts = DateTime::from_timestamp(updated_secs, 0).unwrap();
    EmailThreadPreview {
        id,
        provider_id: None,
        owner_id: MacroUserIdStr::parse_from_str(USER).unwrap(),
        inbox_visible: true,
        is_read: true,
        is_draft: false,
        is_important: false,
        is_signal: true,
        name: Some(format!("Thread {id}")),
        snippet: None,
        sender_email: Some("carrier@insurer.example".to_string()),
        sender_name: None,
        sender_photo_url: None,
        sort_ts: ts,
        created_at: ts,
        updated_at: ts,
        viewed_at: None,
        project_id: None,
        link_id,
    }
}

fn record_emails_ast(
    record: item_filters::ast::crm_association::CrmAssociation,
    domains: Vec<String>,
    caller_tree: Option<Expr<EmailLiteral>>,
) -> EntityFilterAst {
    let crm = item_filters::ast::email::expand_crm_scope(domains, Vec::new()).unwrap();
    let (tree, crm_scope) = match (caller_tree, crm) {
        (Some(caller), Some((scope_tree, scope))) => {
            (Some(Arc::new(Expr::and(caller, scope_tree))), Some(scope))
        }
        (None, Some((scope_tree, scope))) => (Some(Arc::new(scope_tree)), Some(scope)),
        (caller, None) => (caller.map(Arc::new), None),
    };
    EntityFilterAst {
        crm_association: Some(record),
        calendar_event_filter: Some(Arc::new(Expr::val(CalendarEventLiteral::Id(Uuid::nil())))),
        document_filter: Some(Arc::new(Expr::val(DocumentLiteral::Id(Uuid::nil())))),
        project_filter: Some(Arc::new(Expr::val(ProjectLiteral::ProjectIdSelf(
            Uuid::nil(),
        )))),
        chat_filter: Some(Arc::new(Expr::val(ChatLiteral::ChatId(Uuid::nil())))),
        email_filter: item_filters::ast::EmailFilterAst { tree, crm_scope },
        channel_filter: Some(Arc::new(Expr::val(ChannelLiteral::ChannelId(Uuid::nil())))),
        channel_thread_filter: Some(Arc::new(Expr::val(ChannelThreadLiteral::ThreadId(
            Uuid::nil(),
        )))),
        call_filter: Some(Arc::new(Expr::val(CallLiteral::CallId(Uuid::nil())))),
        crm_company_filter: Some(Arc::new(Expr::val(
            item_filters::ast::crm_company::CrmCompanyLiteral::Id(Uuid::nil()),
        ))),
        foreign_entity_filter: Some(Arc::new(Expr::val(ForeignEntityLiteral::Id(Uuid::nil())))),
        ..EntityFilterAst::default()
    }
}

fn tree_contains(expr: &Expr<EmailLiteral>, check: &impl Fn(&EmailLiteral) -> bool) -> bool {
    match expr {
        Expr::Literal(lit) => check(lit),
        Expr::And(a, b) | Expr::Or(a, b) => tree_contains(a, check) || tree_contains(b, check),
        Expr::Not(a) => tree_contains(a, check),
    }
}

#[tokio::test]
async fn crm_scoped_email_unions_domain_mail_with_viewer_readable_linked_threads() {
    use super::crm_association::{COMPANY, FakeCrm, ReferencingComms};
    use crate::models::CrmPropertyEdge;
    use properties_types::EntityType as PropertyEntityType;

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let link = Uuid::from_u128(0x11);
    let domain_only = Uuid::from_u128(0x101);
    let linked_only = Uuid::from_u128(0x202);
    let both = Uuid::from_u128(0x303);

    let comms = ReferencingComms::default();
    let mut soup_mock = MockSoupRepo::new();
    soup_mock.expect_crm_property_edges().times(1).returning(
        move |_, _, entity_types, custom_task_properties| {
            assert_eq!(
                entity_types,
                [PropertyEntityType::Thread],
                "email-only CRM lists read only THREAD property edges"
            );
            assert!(
                !custom_task_properties,
                "email-only CRM lists skip custom task property probes"
            );
            Box::pin(async move {
                Ok(vec![
                    CrmPropertyEdge {
                        entity_type: PropertyEntityType::Thread,
                        entity_id: linked_only.to_string(),
                    },
                    CrmPropertyEdge {
                        entity_type: PropertyEntityType::Thread,
                        entity_id: both.to_string(),
                    },
                ])
            })
        },
    );
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(vec![
            preview_row(both, 300, link),
            preview_row(domain_only, 100, link),
        ]),
        viewer_rows: Arc::new(vec![
            preview_row(both, 300, link),
            preview_row(linked_only, 200, link),
        ]),
    };

    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Company(COMPANY),
        vec!["acme.example.com".to_string()],
        None,
    );

    let output = SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service.clone(),
        comms.clone(),
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::Desc,
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: vec![link],
            soup_type: SoupType::Expanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
            user,
        },
        Some(team_receipt),
    )
    .await
    .expect("company emails page succeeds");

    let ids: Vec<String> = output
        .type_erase()
        .items
        .iter()
        .map(|item| item.entity().entity_id.to_string())
        .collect();
    assert_eq!(
        ids,
        vec![
            both.to_string(),
            linked_only.to_string(),
            domain_only.to_string()
        ],
        "linked and domain threads merge newest-first without duplicating threads that match both"
    );

    assert!(
        comms.targets.lock().unwrap().is_empty(),
        "email-only CRM lists must skip comms reference queries"
    );
    let calls = email_service.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 2, "runs scoped leg and viewer-associated leg");
    let scoped = calls
        .iter()
        .find(|call| call.crm_scope.is_some())
        .expect("CRM-scoped leg");
    assert!(scoped.has_team_receipt);
    let scoped_filter = scoped.filter.as_ref().expect("scoped filter");
    assert!(
        !tree_contains(scoped_filter, &|lit| matches!(
            lit,
            EmailLiteral::ThreadId(_)
        )),
        "CRM-scoped leg must not be narrowed to property-linked thread ids"
    );
    let associated = calls
        .iter()
        .find(|call| call.crm_scope.is_none())
        .expect("viewer-only associated leg");
    assert!(
        !associated.has_team_receipt,
        "associated leg must not widen to teammates' unshared mailboxes"
    );
    let associated_filter = associated.filter.as_ref().expect("associated filter");
    assert!(tree_contains(associated_filter, &|lit| {
        matches!(
            lit,
            EmailLiteral::Shared(item_filters::SharedEmailFilter::Include)
        )
    }));
}

#[tokio::test]
async fn crm_scoped_email_strips_domain_tree_but_preserves_me_and_signal_on_linked_leg() {
    use super::crm_association::{CONTACT, FakeCrm};
    use crate::models::CrmPropertyEdge;
    use properties_types::EntityType as PropertyEntityType;

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let primary_link = Uuid::from_u128(0x11);
    let linked_only = Uuid::from_u128(0x202);

    let mut soup_mock = MockSoupRepo::new();
    soup_mock.expect_crm_property_edges().times(1).returning(
        move |_, _, entity_types, custom_task_properties| {
            assert_eq!(entity_types, [PropertyEntityType::Thread]);
            assert!(!custom_task_properties);
            Box::pin(async move {
                Ok(vec![CrmPropertyEdge {
                    entity_type: PropertyEntityType::Thread,
                    entity_id: linked_only.to_string(),
                }])
            })
        },
    );
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(Vec::new()),
        viewer_rows: Arc::new(vec![preview_row(linked_only, 200, primary_link)]),
    };

    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    let caller = Expr::and(
        Expr::val(EmailLiteral::Importance(true)),
        Expr::val(EmailLiteral::Owner(primary_link)),
    );
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Contact(CONTACT),
        vec!["client.example.com".to_string()],
        Some(caller),
    );

    SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service.clone(),
        NoopCommsService,
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::Desc,
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: vec![primary_link],
            soup_type: SoupType::Expanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
            user,
        },
        Some(team_receipt),
    )
    .await
    .expect("contact emails page succeeds");

    let calls = email_service.calls.lock().unwrap().clone();
    let associated = calls
        .iter()
        .find(|call| call.crm_scope.is_none())
        .expect("viewer-only associated leg");
    let filter = associated.filter.as_ref().expect("associated filter");
    assert!(
        tree_contains(filter, &|lit| matches!(lit, EmailLiteral::Importance(true))),
        "Signal filter preserved on linked leg"
    );
    assert!(
        tree_contains(filter, &|lit| {
            matches!(lit, EmailLiteral::Owner(owner) if *owner == primary_link)
        }),
        "Me owner filter preserved on linked leg"
    );
    assert!(
        !tree_contains(filter, &|lit| {
            matches!(
                lit,
                EmailLiteral::Sender(_)
                    | EmailLiteral::Recipient(_)
                    | EmailLiteral::Cc(_)
                    | EmailLiteral::Bcc(_)
            )
        }),
        "CRM domain/address scope tree stripped from linked leg"
    );
}

#[tokio::test]
async fn associated_email_reaches_shared_threads_without_viewer_mailbox_or_domains() {
    use super::crm_association::{COMPANY, FakeCrm};
    use crate::models::CrmPropertyEdge;
    use properties_types::EntityType as PropertyEntityType;

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let shared_thread = Uuid::from_u128(0x404);
    let sharer_link = Uuid::from_u128(0x99);

    let mut soup_mock = MockSoupRepo::new();
    soup_mock.expect_crm_property_edges().times(1).returning(
        move |_, _, entity_types, custom_task_properties| {
            assert_eq!(entity_types, [PropertyEntityType::Thread]);
            assert!(!custom_task_properties);
            Box::pin(async move {
                Ok(vec![CrmPropertyEdge {
                    entity_type: PropertyEntityType::Thread,
                    entity_id: shared_thread.to_string(),
                }])
            })
        },
    );
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(Vec::new()),
        viewer_rows: Arc::new(vec![preview_row(shared_thread, 250, sharer_link)]),
    };

    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Company(COMPANY),
        Vec::new(),
        None,
    );

    let output = SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service.clone(),
        NoopCommsService,
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::Desc,
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: Vec::new(),
            soup_type: SoupType::Expanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
            user,
        },
        Some(team_receipt),
    )
    .await
    .expect("domain-less company emails page succeeds");

    let ids: Vec<String> = output
        .type_erase()
        .items
        .iter()
        .map(|item| item.entity().entity_id.to_string())
        .collect();
    assert_eq!(ids, vec![shared_thread.to_string()]);

    let calls = email_service.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    assert!(calls[0].crm_scope.is_none());
    assert!(calls[0].link_ids.is_empty());
    let filter = calls[0].filter.as_ref().expect("shared filter");
    assert!(tree_contains(filter, &|lit| {
        matches!(
            lit,
            EmailLiteral::Shared(item_filters::SharedEmailFilter::Only)
        )
    }));
}

#[tokio::test]
async fn crm_scoped_email_skips_associated_leg_when_no_threads_are_linked() {
    use super::crm_association::{COMPANY, FakeCrm};

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let link = Uuid::from_u128(0x11);
    let domain_only = Uuid::from_u128(0x101);

    let mut soup_mock = MockSoupRepo::new();
    soup_mock
        .expect_crm_property_edges()
        .times(1)
        .returning(|_, _, _, _| Box::pin(async { Ok(Vec::new()) }));
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(vec![preview_row(domain_only, 100, link)]),
        viewer_rows: Arc::new(Vec::new()),
    };

    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Company(COMPANY),
        vec!["acme.example.com".to_string()],
        None,
    );

    let output = SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service.clone(),
        NoopCommsService,
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::Desc,
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: vec![link],
            soup_type: SoupType::Expanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
            user,
        },
        Some(team_receipt),
    )
    .await
    .expect("company emails page succeeds");

    let ids: Vec<String> = output
        .type_erase()
        .items
        .iter()
        .map(|item| item.entity().entity_id.to_string())
        .collect();
    assert_eq!(ids, vec![domain_only.to_string()]);

    let calls = email_service.calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "only the CRM-scoped leg runs");
    assert!(calls[0].crm_scope.is_some());
}

#[tokio::test]
async fn crm_scoped_email_preserves_caller_identical_domain_filter_on_linked_leg() {
    use super::crm_association::{COMPANY, FakeCrm};
    use crate::models::CrmPropertyEdge;
    use properties_types::EntityType as PropertyEntityType;

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let link = Uuid::from_u128(0x11);
    let linked_only = Uuid::from_u128(0x202);

    let mut soup_mock = MockSoupRepo::new();
    soup_mock.expect_crm_property_edges().times(1).returning(
        move |_, _, entity_types, custom_task_properties| {
            assert_eq!(entity_types, [PropertyEntityType::Thread]);
            assert!(!custom_task_properties);
            Box::pin(async move {
                Ok(vec![CrmPropertyEdge {
                    entity_type: PropertyEntityType::Thread,
                    entity_id: linked_only.to_string(),
                }])
            })
        },
    );
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(Vec::new()),
        viewer_rows: Arc::new(vec![preview_row(linked_only, 200, link)]),
    };

    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
        user.clone(),
        &TEAM.to_string(),
        EntityType::Team,
    );
    let (caller_identical_scope, _) = item_filters::ast::email::expand_crm_scope(
        vec!["acme.example.com".to_string()],
        Vec::new(),
    )
    .unwrap()
    .unwrap();
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Company(COMPANY),
        vec!["acme.example.com".to_string()],
        Some(caller_identical_scope),
    );

    SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service.clone(),
        NoopCommsService,
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    )
    .get_user_soup(
        SoupRequest {
            sort_direction: SoupSortDirection::Desc,
            email_preview_view: PreviewView::StandardLabel(
                email_core::models::PreviewViewStandardLabel::All,
            ),
            link_ids: vec![link],
            soup_type: SoupType::Expanded,
            limit: 20,
            cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
            user,
        },
        Some(team_receipt),
    )
    .await
    .expect("company emails page succeeds");

    let calls = email_service.calls.lock().unwrap().clone();
    let associated = calls
        .iter()
        .find(|call| call.crm_scope.is_none())
        .expect("viewer-only associated leg");
    let filter = associated.filter.as_ref().expect("associated filter");
    assert!(
        tree_contains(filter, &|lit| {
            matches!(
                lit,
                EmailLiteral::Sender(item_filters::ast::email::Email::Domain(d))
                    if d == "acme.example.com"
            )
        }),
        "caller's own identical domain filter must remain on the linked leg"
    );
}

#[tokio::test]
async fn crm_scoped_email_merges_equal_timestamps_by_id_tiebreaker_across_pages() {
    use super::crm_association::{COMPANY, FakeCrm};
    use crate::models::CrmPropertyEdge;
    use pagination_types::CursorWithValAndFilter;
    use properties_types::EntityType as PropertyEntityType;

    let user = MacroUserIdStr::parse_from_str(USER).unwrap();
    let link = Uuid::from_u128(0x11);
    let lower_id_domain = Uuid::from_u128(0x101);
    let higher_id_linked = Uuid::from_u128(0x202);

    let mut soup_mock = MockSoupRepo::new();
    soup_mock
        .expect_crm_property_edges()
        .times(2)
        .returning(move |_, _, _, _| {
            Box::pin(async move {
                Ok(vec![CrmPropertyEdge {
                    entity_type: PropertyEntityType::Thread,
                    entity_id: higher_id_linked.to_string(),
                }])
            })
        });
    soup_mock
        .expect_expanded_generic_cursor_soup()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));

    // Both threads share timestamp 200; higher_id_linked (0x202 > 0x101) lives
    // only on the associated leg, so Desc keyset pagination with limit=1 must
    // emit 0x202 on page 1 and 0x101 on page 2 without skipping either row.
    let email_service = CrmRecordEmailService {
        calls: Arc::default(),
        scoped_rows: Arc::new(vec![preview_row(lower_id_domain, 200, link)]),
        viewer_rows: Arc::new(vec![preview_row(higher_id_linked, 200, link)]),
    };

    let soup = SoupImpl::new(
        soup_mock,
        FrecencyQueryServiceImpl::new(MockFrecencyStorage::new()),
        email_service,
        NoopCommsService,
        NoopCallRecordQueryService,
        FakeCrm::default(),
        NoopPullRequestListing,
    );

    let team_receipt_1 =
        EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
            user.clone(),
            &TEAM.to_string(),
            EntityType::Team,
        );
    let ast = record_emails_ast(
        item_filters::ast::crm_association::CrmAssociation::Company(COMPANY),
        vec!["acme.example.com".to_string()],
        None,
    );

    let page1 = soup
        .get_user_soup(
            SoupRequest {
                sort_direction: SoupSortDirection::Desc,
                email_preview_view: PreviewView::StandardLabel(
                    email_core::models::PreviewViewStandardLabel::All,
                ),
                link_ids: vec![link],
                soup_type: SoupType::Expanded,
                limit: 1,
                cursor: SoupQuery::new_sort_simple(SimpleSortMethod::UpdatedAt, ast),
                user: user.clone(),
            },
            Some(team_receipt_1),
        )
        .await
        .expect("page 1 succeeds")
        .into_simple()
        .expect("simple page");

    let page1_ids: Vec<String> = page1
        .items
        .iter()
        .map(|item| item.entity().entity_id.to_string())
        .collect();
    assert_eq!(
        page1_ids,
        vec![higher_id_linked.to_string()],
        "page 1 must pick higher thread id on timestamp tie in Desc order"
    );

    let raw_cursor: CursorWithValAndFilter<String, SimpleSortMethod, EntityFilterAst> = page1
        .next_cursor
        .expect("page 1 emits next_cursor")
        .decode_json()
        .expect("valid cursor");
    let uuid_cursor = CursorWithValAndFilter {
        id: Uuid::parse_str(&raw_cursor.id).unwrap(),
        limit: raw_cursor.limit,
        val: raw_cursor.val,
        filter: raw_cursor.filter,
    };

    let team_receipt_2 =
        EntityAccessReceipt::<MemberTeamRole>::dangerously_assert_authenticated_user(
            user.clone(),
            &TEAM.to_string(),
            EntityType::Team,
        );
    let page2 = soup
        .get_user_soup(
            SoupRequest {
                sort_direction: SoupSortDirection::Desc,
                email_preview_view: PreviewView::StandardLabel(
                    email_core::models::PreviewViewStandardLabel::All,
                ),
                link_ids: vec![link],
                soup_type: SoupType::Expanded,
                limit: 1,
                cursor: SoupQuery::Simple(crate::models::SimpleQueryInner(
                    pagination_types::Query::Cursor(uuid_cursor),
                )),
                user,
            },
            Some(team_receipt_2),
        )
        .await
        .expect("page 2 succeeds")
        .into_simple()
        .expect("simple page");

    let page2_ids: Vec<String> = page2
        .items
        .iter()
        .map(|item| item.entity().entity_id.to_string())
        .collect();
    assert_eq!(
        page2_ids,
        vec![lower_id_domain.to_string()],
        "page 2 must emit lower thread id without skipping across equal timestamps"
    );
}
