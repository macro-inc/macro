//! Composition helpers shared by the service's binaries: concrete adapters
//! from other crates are built here, never inside an adapter.

use std::sync::Arc;

use attention_feed_outbound::soup::SoupCandidateSource;
use call_core::service::CallRecordQueryServiceImpl;
use call_outbound::pg_call_repo::PgCallRepo;
use channels_core::list_service::ChannelListServiceImpl;
use channels_outbound::channel_name::PgChannelNames;
use channels_outbound::pg_channels_repo::PgChannelsRepo;
use {crm_core::service::CrmServiceImpl, crm_core::service::NoOpCrmService};
use crm_outbound::companies_repo::CompaniesRepositoryImpl;
use crm_outbound::no_op_resolver::NoOpCompanyMetadataResolver;
use {email_core::ports::NoOpEnqueuer, email_core::ports::ReadonlyEmailPreviewAdapter};
use email_core::service::EmailServiceImpl;
use email_outbound::EmailPgRepo;
use entity_access_management_core::service::EntityAccessManagementServiceImpl;
use entity_access_outbound::PgAccessRepository;
use foreign_entity_core::service::ForeignEntityServiceImpl;
use foreign_entity_outbound::pg_foreign_entity_repo::PgForeignEntityRepo;
use frecency_core::services::FrecencyQueryServiceImpl;
use frecency_outbound::postgres::FrecencyPgStorage;
use github_pull_requests_core::service::GithubPullRequestServiceImpl;
use github_pull_requests_outbound::pg_github_pull_request_repo::PgGithubPullRequestRepo;
use readonly_pool::ReadOnlyPool;
use soup_core::service::SoupImpl;
use soup_outbound::pg_soup_repo::PgSoupRepo;
use sqlx::PgPool;

type Frecency = FrecencyQueryServiceImpl<FrecencyPgStorage>;
type Mail = EmailServiceImpl<
    EmailPgRepo,
    Frecency,
    NoOpEnqueuer,
    NoOpCrmService,
    EntityAccessManagementServiceImpl<entity_access_management_outbound::PgRepository>,
>;
type Soup = SoupImpl<
    PgSoupRepo,
    Frecency,
    ReadonlyEmailPreviewAdapter<Mail>,
    ChannelListServiceImpl<PgChannelsRepo, PgChannelsRepo, FrecencyPgStorage>,
    CallRecordQueryServiceImpl<PgCallRepo>,
    CrmServiceImpl<CompaniesRepositoryImpl, NoOpCompanyMetadataResolver>,
    GithubPullRequestServiceImpl<
        ForeignEntityServiceImpl<PgForeignEntityRepo>,
        PgGithubPullRequestRepo,
    >,
>;

/// The feeds' candidate source.
pub(crate) type SoupCandidates = SoupCandidateSource<Arc<Soup>, Mail>;

/// Soup's candidate source over `primary`. It must be the primary: a send
/// right after a share or a create would otherwise be refused while a replica
/// catches up.
pub(crate) fn soup_candidates(primary: PgPool) -> SoupCandidates {
    let frecency_storage = FrecencyPgStorage::new(primary.clone());
    let frecency = FrecencyQueryServiceImpl::new(frecency_storage.clone());
    let mail = EmailServiceImpl::new(
        EmailPgRepo::new(
            primary.clone(),
            Arc::new(PgAccessRepository::new(primary.clone())),
        ),
        frecency.clone(),
        NoOpEnqueuer,
        NoOpCrmService,
        EntityAccessManagementServiceImpl::new(
            entity_access_management_outbound::PgRepository::new(primary.clone()),
        ),
        0,
    );
    let soup = SoupImpl::new(
        PgSoupRepo::new(ReadOnlyPool(primary.clone())),
        frecency,
        ReadonlyEmailPreviewAdapter(mail.clone()),
        ChannelListServiceImpl::new(
            PgChannelsRepo::new(primary.clone()),
            PgChannelsRepo::new(primary.clone()),
            frecency_storage,
        ),
        CallRecordQueryServiceImpl::new(PgCallRepo::new(
            primary.clone(),
            Arc::new(PgChannelNames::new(primary.clone())),
        )),
        // The real one: the inbox lists CRM records through it.
        CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(primary.clone()),
            NoOpCompanyMetadataResolver,
        ),
        GithubPullRequestServiceImpl::new(
            ForeignEntityServiceImpl::new(PgForeignEntityRepo::new(primary.clone())),
            PgGithubPullRequestRepo::new(primary),
        ),
    );
    SoupCandidateSource::new(Arc::new(soup), Arc::new(mail))
}
