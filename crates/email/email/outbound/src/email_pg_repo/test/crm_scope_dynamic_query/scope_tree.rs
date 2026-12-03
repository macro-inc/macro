//! A CRM-scoped read returns only the scope's own records: the preview
//! service matches the scope's domains or addresses in any direction,
//! whatever tree the request carries beside the tag.
use super::*;
use email_core::{models::GetEmailsRequest, ports::NoOpEnqueuer, service::EmailServiceImpl};
use item_filters::ast::{CrmScope, LiteralTree};
use macro_event_broker_core::NoopMacroEventBroker;
use pagination_types::{CursorVal, CursorWithValAndFilter};
use {
    crm_core::service::CrmServiceImpl, crm_outbound::companies_repo::CompaniesRepositoryImpl,
    crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver,
};
use {
    entity_access_core::models::Entity, entity_access_core::models::EntityAccessAuth,
    entity_access_core::models::EntityAccessReceipt, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::MemberTeamRole,
    entity_access_core::models::TeamRole,
};
use {
    frecency_core::services::FrecencyQueryServiceImpl,
    frecency_outbound::postgres::FrecencyPgStorage,
};

const ALICE: &str = "macro|alice@team.example.com";

type Ids = std::collections::BTreeSet<String>;

/// The same read in Inbox, which the general builder serves, and in All Mail,
/// which the team read serves: both must return the same threads.
async fn previews(
    pool: &Pool<Postgres>,
    query: Query<Uuid, SimpleSortMethod, LiteralTree<EmailLiteral>>,
    crm_scope: CrmScope,
) -> anyhow::Result<Ids> {
    let inbox = PreviewView::StandardLabel(PreviewViewStandardLabel::Inbox);
    let all = PreviewView::StandardLabel(PreviewViewStandardLabel::All);
    let in_inbox = previews_in(pool, inbox, query.clone(), crm_scope.clone()).await?;
    let in_all_mail = previews_in(pool, all, query, crm_scope).await?;
    assert_eq!(
        in_inbox, in_all_mail,
        "Inbox and All Mail read the same threads"
    );
    Ok(in_inbox)
}

async fn previews_in(
    pool: &Pool<Postgres>,
    view: PreviewView,
    query: Query<Uuid, SimpleSortMethod, LiteralTree<EmailLiteral>>,
    crm_scope: CrmScope,
) -> anyhow::Result<Ids> {
    let service = EmailServiceImpl::from(email_core::service::EmailServiceParts {
        email_repo: EmailPgRepo::new(
            pool.clone(),
            std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
                pool.clone(),
            )),
        ),
        frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool.clone())),
        enqueuer: NoOpEnqueuer,
        crm_service: CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(pool.clone()),
            NoOpCompanyMetadataResolver,
        ),
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 0,
        sender_provider: Arc::new(email_core::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: Arc::new(email_core::shared_thread_replies::NoSharedThreadReplies),
    });
    let user = MacroUserIdStr::parse_from_str(ALICE)?.into_owned();
    let team_receipt = EntityAccessReceipt::<MemberTeamRole>::try_new(
        EntityAccessAuth::Authenticated(user.clone()),
        Entity {
            entity_type: EntityType::Team,
            entity_id: TEAM_ALPHA_ID.to_string(),
        },
        EntityPermission::TeamRole {
            role: TeamRole::Owner,
        },
    )?;
    let page = service
        .get_email_thread_previews_impl(GetEmailsRequest {
            view,
            link_ids: vec![Uuid::parse_str(ALICE_LINK_ID)?],
            macro_id: user,
            limit: Some(100),
            query,
            include_frecency: false,
            team_receipt: Some(team_receipt),
            crm_scope: Some(crm_scope),
        })
        .await?;
    Ok(page
        .items
        .into_iter()
        .map(|preview| preview.thread.id.to_string())
        .collect())
}

fn acme() -> CrmScope {
    CrmScope::Domains(vec!["acme.example.com".to_string()])
}

fn set(ids: &[&str]) -> Ids {
    ids.iter().map(|id| id.to_string()).collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_dynamic_query_crm_scope", "email_crm_scope_company")
    )
)]
async fn a_scope_without_its_tree_reads_only_the_scopes_threads(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let ids = previews(
        &pool,
        Query::new(None, SimpleSortMethod::UpdatedAt, None),
        acme(),
    )
    .await?;
    assert_eq!(ids, set(&[TA1_ALICE_INBOX_ACME, TB1_BOB_INBOX_ACME]));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_dynamic_query_crm_scope", "email_crm_scope_company")
    )
)]
async fn a_scope_beside_another_tree_still_requires_the_scope(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let other = Some(Arc::new(Expr::Literal(EmailLiteral::Sender(
        Email::Domain("onlybob.com".to_string()),
    ))));
    let ids = previews(
        &pool,
        Query::new(None, SimpleSortMethod::UpdatedAt, other),
        acme(),
    )
    .await?;
    assert_eq!(ids, set(&[]));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_dynamic_query_crm_scope", "email_crm_scope_company")
    )
)]
async fn a_continuation_without_the_scopes_tree_reads_only_the_scopes_threads(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let cursor = CursorWithValAndFilter {
        id: Uuid::max(),
        limit: 100,
        val: CursorVal {
            sort_type: SimpleSortMethod::UpdatedAt,
            last_val: chrono::Utc::now() + chrono::Duration::days(1),
        },
        filter: None,
    };
    let ids = previews(&pool, Query::Cursor(cursor), acme()).await?;
    assert_eq!(ids, set(&[TA1_ALICE_INBOX_ACME, TB1_BOB_INBOX_ACME]));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_dynamic_query_crm_scope", "email_crm_scope_company")
    )
)]
async fn a_scope_with_its_tree_reads_the_same_threads(pool: Pool<Postgres>) -> anyhow::Result<()> {
    // The shape the typed REST filters build: the tree already ANDs the scope.
    let (tree, scope) =
        item_filters::ast::email::expand_crm_scope(vec!["acme.example.com".to_string()], vec![])?
            .expect("a scope");
    let ids = previews(
        &pool,
        Query::new(None, SimpleSortMethod::UpdatedAt, Some(Arc::new(tree))),
        scope,
    )
    .await?;
    assert_eq!(ids, set(&[TA1_ALICE_INBOX_ACME, TB1_BOB_INBOX_ACME]));
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../../fixtures",
        scripts("email_dynamic_query_crm_scope", "email_crm_scope_company")
    )
)]
async fn hydrating_thread_ids_under_a_scope_keeps_only_the_scopes_threads(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // The notified-at leg's shape: the request's tree with candidate thread
    // ids ANDed in, here a tag with no tree, one id in scope and one outside.
    let ids = Expr::or(
        Expr::val(EmailLiteral::ThreadId(Uuid::parse_str(TB1_BOB_INBOX_ACME)?)),
        Expr::val(EmailLiteral::ThreadId(Uuid::parse_str(
            TB3_BOB_INBOX_ONLYBOB,
        )?)),
    );
    let ids = previews(
        &pool,
        Query::new(None, SimpleSortMethod::UpdatedAt, Some(Arc::new(ids))),
        acme(),
    )
    .await?;
    assert_eq!(ids, set(&[TB1_BOB_INBOX_ACME]));
    Ok(())
}
