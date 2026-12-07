//! The operator's teammate runtime routes: the teammates control plane's
//! `POST /internal/admin` (`teammates_admin runtime`, `hosts`, `computers`,
//! `proxies`, `agents` and `images`), and the release
//! channel and runtime update routes it replaces (`teammates_admin
//! channels`), over MacroDB and the release catalog in
//! `TEAMMATE_RUNTIME_BUCKET`, and, where this deployment drives a fleet, the
//! computer operator. The control plane's `mail` area is forwarded to
//! email_service, which holds the mail provider key. Internal callers only,
//! so the operator needs neither database nor AWS access.

use std::sync::Arc;

use authentication_service_rpc::client::AuthRpcClient;
use axum::Router;
use entity_access_core::ports::EntityAccessService;
use hosted_runtimes_core::channel_admin::ChannelAdmin;
use hosted_runtimes_core::computer_admin::ComputerAdmin;
use hosted_runtimes_core::host_admin::HostAdmin;
use hosted_runtimes_core::image_admin::ImageAdmin;
use hosted_runtimes_core::runtime_admin::RuntimeAdmin;
use hosted_runtimes_core::service::SystemClock;
use hosted_runtimes_inbound::operator_router::{
    ReleaseChannelsRouterState, RuntimeUpdatesRouterState, release_channels_router,
    runtime_updates_router,
};
use hosted_runtimes_outbound::pg::{PgComputerRepo, PgReleaseChannels};
use hosted_runtimes_outbound::runtime_release_catalog::S3RuntimeReleaseCatalog;
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::MacroAuthorizationState;
use service_urls::EmailServiceUrl;
use sqlx::PgPool;
use team_agents_core::agent_admin::AgentAdmin;
use team_agents_core::proxy_admin::ProxyAdmin;
use team_agents_outbound::email_service_mail::EmailServiceMailReader;
use team_agents_outbound::pg_team_agents_repo::PgTeamAgentsRepo;
use teammates_control_core::ControlPlane;
use teammates_control_inbound::admin_router::{self, AdminRouterState, OperatorKey};
use teammates_control_outbound::PgAdminAudit;
use teammates_control_outbound::mail::EmailServiceMail;

use crate::agent_invites::AuthAgentInvites;
use crate::agent_removals::AuthAgentRemovals;
use crate::browser_proxies::BrowserProxies;
use crate::browser_proxies::agent_computers;
use crate::computers::Operator;
use crate::config::Config;

/// `/internal/admin`, `/internal/release-channels*`, and
/// `/internal/runtime-updates*` when `operator` is present.
pub(crate) async fn router<Auth: MacroAuthorizationService, Access: EntityAccessService>(
    config: &Config,
    auth_rpc: AuthRpcClient,
    pool: &PgPool,
    operator: Option<Arc<Operator>>,
    proxies: Arc<BrowserProxies>,
    access: Arc<Access>,
    authorization_state: MacroAuthorizationState<Auth>,
) -> anyhow::Result<Router> {
    let catalog = S3RuntimeReleaseCatalog::from_client(
        macro_aws_config::s3_client().await,
        config.teammate_runtime_bucket.clone(),
    );
    let control_plane = admin_router::router(AdminRouterState {
        control_plane: Arc::new(
            ControlPlane::new(
                PgAdminAudit::new(pool.clone()),
                RuntimeAdmin::new(
                    PgReleaseChannels::new(pool.clone()),
                    catalog.clone(),
                    SystemClock,
                    operator.clone(),
                ),
            )
            .with_hosts(HostAdmin::new(PgComputerRepo::new(pool.clone())))
            .with_computers(ComputerAdmin::new(operator.clone()))
            .with_proxies(ProxyAdmin::new(Arc::clone(&proxies)))
            .with_agents(AgentAdmin {
                repository: PgTeamAgentsRepo::new(pool.clone()),
                computers: agent_computers(pool),
                invites: AuthAgentInvites::new(&config.authentication_service_secret_key, access)?,
                removals: AuthAgentRemovals(auth_rpc),
                mail: EmailServiceMailReader::new(
                    &EmailServiceUrl::new()?,
                    config.internal_api_key.clone(),
                )
                .map_err(|report| anyhow::anyhow!("{report}"))?,
                pool: proxies,
                operations: operator.clone(),
            })
            .with_mail(EmailServiceMail::new(
                EmailServiceUrl::new()?.as_str(),
                &config.internal_api_key,
            )?)
            .with_images(ImageAdmin::new(
                PgComputerRepo::new(pool.clone()),
                SystemClock,
            )),
        ),
        operator_key: OperatorKey::new(config.teammates_operator_key.as_ref().to_owned()),
    });
    let channels = release_channels_router(ReleaseChannelsRouterState {
        admin: Arc::new(ChannelAdmin::new(
            PgReleaseChannels::new(pool.clone()),
            catalog,
            SystemClock,
        )),
        authorization_state: authorization_state.clone(),
    })
    .merge(control_plane);
    Ok(match operator {
        Some(updates) => channels.merge(runtime_updates_router(RuntimeUpdatesRouterState {
            updates,
            authorization_state,
        })),
        None => channels,
    })
}
