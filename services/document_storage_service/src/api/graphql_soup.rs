mod telemetry;

use std::sync::Arc;

use crate::api::context::{ApiContext, AuthorizationService};
use crate::api::folders_query::DssFoldersQueryReader;
use agent_session_outbound::postgres::PgAgentSessionRepo;
use async_graphql::{Data, http::GraphiQLSource};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use axum::{
    Router,
    body::HttpBody,
    extract::{OriginalUri, State},
    http::{StatusCode, request::Parts},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use axum_extra::extract::Cached;
use bots_outbound::pg_bots_repo::PgBotsRepo;
use complete_graph::{GraphqlRequestParts, MAIL_CACHE_PROFILE_HEADER, MailCacheProfile};
use entity_registry_core::OwnerGrantPolicy;
use entity_registry_db_utils::OwnedEntityRegistrar;
use graphql_soup::email_mutation_thread_loader;
use macro_user_id::user_id::MacroUserIdStr;
use soup_sync_stream::PageBudget;
use uuid::Uuid;
use {
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_inbound::OptionalMacroAuthorizationExtractor,
    macro_authorization_inbound::UserOrInternalService,
    macro_authorization_inbound::UserOrInternalServiceAuthorization,
};

pub(crate) mod stream;
mod websocket;

use websocket::GraphqlWebSocketUpgrade;

pub(crate) const GRAPHQL_PATH: &str = "/soup/graphql";
pub(crate) const GRAPHQL_SUBSCRIPTION_PATH: &str = "/soup/graphql/ws";
/// Streamed cache sync: paged Soup and calendar queries as one NDJSON response.
const GRAPHQL_STREAM_PATH: &str = "/soup/graphql/stream";

pub(crate) fn router() -> Router<ApiContext> {
    Router::new()
        .route(GRAPHQL_PATH, get(graphiql).post(graphql_handler))
        .route(GRAPHQL_SUBSCRIPTION_PATH, get(subscription_handler))
        .route(GRAPHQL_STREAM_PATH, post(stream::sync_stream_handler))
}

async fn graphiql(OriginalUri(uri): OriginalUri) -> Html<String> {
    Html(graphiql_source(uri.path()))
}

fn graphiql_source(endpoint: &str) -> String {
    let subscription_endpoint = format!("{endpoint}/ws");
    GraphiQLSource::build()
        .endpoint(endpoint)
        .subscription_endpoint(&subscription_endpoint)
        .finish()
}

async fn graphql_handler(
    State(state): State<ApiContext>,
    Cached(auth): Cached<
        OptionalMacroAuthorizationExtractor<AuthorizationService, UserOrInternalService>,
    >,
    request_parts: Parts,
    request: GraphQLRequest,
) -> Response {
    let acting_user = auth
        .authorization
        .as_ref()
        .and_then(UserOrInternalServiceAuthorization::acting_user);
    let mail_profile = MailCacheProfile::from_advertised(
        request_parts
            .headers
            .get(MAIL_CACHE_PROFILE_HEADER)
            .and_then(|value| value.to_str().ok()),
    );
    let person_session = person_session(auth.authorization.as_ref(), &request_parts.headers);
    let result = telemetry::observe(request.into_inner(), acting_user.is_some(), |request| {
        let mut request = graphql_query_context_data(
            request,
            &state,
            acting_user.map(|user| user.macro_user_id.clone()),
            acting_user.and_then(|user| user.user_context.organization_id.map(i64::from)),
            acting_user.and_then(opaque_viewer_id),
            acting_user.is_some_and(|user| user.account_manager().is_some()),
            None,
        );
        if let Some(person_session) = person_session {
            request = request.data(person_session);
        }
        state.graphql_soup_schema.execute(
            request
                .data(mail_profile)
                .data(passwords_viewer(auth.authorization.as_ref()))
                .data(GraphqlRequestParts::new(request_parts)),
        )
    })
    .await;
    graphql_response(result)
}

#[tracing::instrument(skip_all, name = "graphql.serialize", fields(response_bytes = tracing::field::Empty))]
fn graphql_response(result: async_graphql::Response) -> Response {
    let response = GraphQLResponse::from(result).into_response();
    if let Some(bytes) = response.body().size_hint().exact() {
        tracing::Span::current().record("response_bytes", bytes);
    }
    response
}

/// The span records the account the socket is authenticated as, by its opaque
/// id. The client's identity check compares Macro user ids and records only a
/// SHA-256 of the signed-in one (`user.id_hash`), so matching a mismatched
/// socket to its upgrade goes through `macro_user`, which holds both ids.
#[tracing::instrument(
    skip_all,
    name = "graphql.websocket.upgrade",
    fields(viewer.id = tracing::field::Empty)
)]
async fn subscription_handler(
    State(state): State<ApiContext>,
    Cached(auth): Cached<
        OptionalMacroAuthorizationExtractor<AuthorizationService, UserOrInternalService>,
    >,
    upgrade: GraphqlWebSocketUpgrade,
) -> Response {
    let Some(acting_user) = auth
        .authorization
        .as_ref()
        .and_then(UserOrInternalServiceAuthorization::acting_user)
    else {
        return (
            StatusCode::UNAUTHORIZED,
            "authentication required for GraphQL Soup subscriptions",
        )
            .into_response();
    };
    // A subscription socket is authenticated once and would outlive a
    // revoked account manager; the SDK a manager drives doesn't subscribe.
    if let Err(refused) = macro_authorization_inbound::refuse_account_manager(acting_user) {
        return refused.into_response();
    }
    let macro_user_id = acting_user.macro_user_id.clone();
    let organization_id = acting_user.user_context.organization_id.map(i64::from);
    let viewer_id = opaque_viewer_id(acting_user);
    if let Some(viewer_id) = viewer_id {
        tracing::Span::current().record("viewer.id", tracing::field::display(viewer_id));
    }

    let schema = state.graphql_soup_schema.clone();
    let mut data =
        graphql_subscription_context_data(&state, macro_user_id, organization_id, viewer_id, false);
    data.insert(passwords_viewer(auth.authorization.as_ref()));
    upgrade.serve(schema, data)
}

/// The vault actor: only a person's own signed-in session, as the REST vault
/// routes require. API keys, SDK and program tokens, bots acting for a user and
/// internal services read no vault.
fn passwords_viewer(
    authorization: Option<&UserOrInternalServiceAuthorization>,
) -> graphql_passwords::PasswordsViewer {
    graphql_passwords::PasswordsViewer(match authorization {
        Some(UserOrInternalServiceAuthorization::User(user))
            if user.origin == macro_authorization_core::models::CredentialOrigin::Session =>
        {
            Some(passwords_core::models::Actor {
                user_id: user.macro_user_id.clone(),
            })
        }
        _ => None,
    })
}

/// Whether the person's own signed-in session sent the request, judged as
/// CRM's REST routes judge it: no agent, routine, code-mode run, API key, MCP
/// token, account manager, bot or internal service. Only it may delete CRM
/// records.
fn person_session(
    authorization: Option<&UserOrInternalServiceAuthorization>,
    headers: &axum::http::HeaderMap,
) -> Option<graphql_crm::PersonSession> {
    match authorization {
        Some(UserOrInternalServiceAuthorization::User(user))
            if user.is_human_session()
                && !macro_authorization_inbound::is_program_run(user.attribution(), headers) =>
        {
            Some(graphql_crm::PersonSession)
        }
        _ => None,
    }
}

/// The viewer's opaque account id (`macro_user.id`, the FusionAuth user id),
/// logged in place of the email-bearing Macro user id.
fn opaque_viewer_id(user: &MacroUserAuthentication) -> Option<Uuid> {
    Uuid::parse_str(&user.user_context.fusion_user_id).ok()
}

fn graphql_subscription_context_data(
    state: &ApiContext,
    user: MacroUserIdStr<'static>,
    organization_id: Option<i64>,
    viewer_id: Option<Uuid>,
    account_manager: bool,
) -> Data {
    let mut data = Data::default();
    insert_graphql_context_data(
        &mut data,
        state,
        Some(user),
        organization_id,
        viewer_id,
        account_manager,
        None,
    );
    data
}

/// The email-content budget of one request: a stream page of the
/// email-content lane loads that lane's page, everything else one
/// operation's.
fn email_content_limits(stream_page: Option<PageBudget>) -> complete_graph::EmailContentLimits {
    match stream_page {
        Some(PageBudget::EmailContent { threads, messages }) => {
            complete_graph::EmailContentLimits {
                max_keys: threads as usize,
                max_messages: messages as usize,
            }
        }
        Some(PageBudget::Operation) | None => complete_graph::EmailContentLimits::PER_OPERATION,
    }
}

fn graphql_query_context_data(
    mut req: async_graphql::Request,
    state: &ApiContext,
    macro_user_id: Option<MacroUserIdStr<'static>>,
    organization_id: Option<i64>,
    viewer_id: Option<Uuid>,
    account_manager: bool,
    stream_page: Option<PageBudget>,
) -> async_graphql::Request {
    let share_provenance = macro_user_id.clone().map(|user| {
        graphql_soup::share_provenance_loader(user, state.entity_access_service.clone())
    });
    insert_graphql_context_data(
        &mut req.data,
        state,
        macro_user_id,
        organization_id,
        viewer_id,
        account_manager,
        stream_page,
    );
    if let Some(loader) = share_provenance {
        // A stream page is one query: see `insert_graphql_context_data`.
        loader.enable_all_cache(stream_page.is_some());
        req.data.insert(loader);
    }
    req
}

fn insert_graphql_context_data(
    data: &mut Data,
    state: &ApiContext,
    macro_user_id: Option<MacroUserIdStr<'static>>,
    organization_id: Option<i64>,
    viewer_id: Option<Uuid>,
    account_manager: bool,
    stream_page: Option<PageBudget>,
) {
    data.insert(state.clone());
    let saved_views: std::sync::Arc<dyn saved_views_core::SavedViewApi> = state.saved_views.clone();
    data.insert(saved_views);

    let Some(macro_user_id) = macro_user_id else {
        return;
    };

    // A stream page's permission and property loaders both check its
    // documents' access: one read serves both. Only a stream page, a single
    // query, may share it; a request that mutates must see its own changes.
    let read_access = match stream_page {
        Some(_) => std::sync::Arc::new(state.entity_access_service.for_one_query()),
        None => state.entity_access_service.clone(),
    };
    let property_reader = complete_graph::PropertiesEntityPropertyReader::new(
        state.properties_service.clone(),
        read_access.clone(),
    )
    .with_database_row_hydrator(std::sync::Arc::new(EntityPropertyGraphqlHydrator(
        state.entity_property_hydrator.clone(),
    )));
    let dependencies = complete_graph::task_dependency_loader(
        macro_user_id.clone(),
        complete_graph::PropertiesTaskDependencyReader::new(
            state.task_dependency_repository.clone(),
            state.entity_access_service.clone(),
        ),
    );
    let property_writer = complete_graph::PropertiesEntityPropertyWriter::new(
        state.properties_service.clone(),
        state.entity_access_service.clone(),
        macro_user_id.clone(),
    )
    .with_managed_team_definitions(properties_core::managed::ManagedTeamDefinitions::new(
        crate::api::context::managed_team_property_definitions(),
    ));
    let email_content_reader = complete_graph::EmailServiceEmailContentReader::new(
        state.soup_router_state.email_service(),
        state.entity_access_service.clone(),
        viewer_id,
    );
    data.insert(macro_user_id.clone());
    data.insert(entity_mutation_core::EntityMutationActor {
        user_id: macro_user_id.clone(),
        organization_id,
        account_manager,
    });
    data.insert(favorites_core::models::FavoritesMutationActor {
        user_id: macro_user_id.clone(),
        organization_id,
    });
    data.insert(state.graphql_entity_mutation_service.clone());
    data.insert(state.favorites_mutation_service.clone());
    data.insert(state.favorites_service.clone());
    data.insert(graphql_soup::FoldersQuery::new(DssFoldersQueryReader {
        projects: state.projects_state.service.clone(),
        readonly_db: state.readonly_db.0.clone(),
    }));
    data.insert(complete_graph::AccessInheritanceGraphqlContext::new(
        std::sync::Arc::new(state.entity_access_management_service.clone()),
        state.entity_access_service.clone(),
    ));
    data.insert(state.channel_service.clone());
    data.insert(complete_graph::ChannelQueryContext::new(
        state.channel_service.clone(),
    ));
    data.insert(state.graphql_initiative_context.clone());
    data.insert(state.graphql_database_rows_context.clone());
    data.insert(state.graphql_database_row_search_context.clone());
    data.insert(state.graphql_scheduled_action_context.clone());
    data.insert(state.graphql_contacts_context.clone());
    data.insert(state.graphql_calendar_context.clone());
    data.insert(state.graphql_calendar_mutation_context.clone());
    data.insert(state.graphql_crm_mutation_context.clone());
    data.insert(state.graphql_work_feed_context.clone());
    data.insert(state.graphql_notification_inbox_context.clone());
    data.insert(state.graphql_active_notification_ids_context.clone());
    data.insert(state.graphql_initiative_entity_loader.clone());
    data.insert(state.graphql_agent_session_entity_loader.clone());
    data.insert(state.graphql_primary_soup_item_loader.clone());
    data.insert(state.graphql_primary_channel_soup.clone());
    data.insert(graphql_initiative::initiative_loader(
        state.graphql_initiative_context.clone(),
        macro_user_id.clone(),
    ));
    data.insert(graphql_crm::pipeline_entries_loader(
        state.graphql_crm_context.clone(),
        macro_user_id.clone(),
    ));
    data.insert(graphql_crm::project_pipeline_rows_loader(
        state.graphql_crm_context.clone(),
        macro_user_id.clone(),
    ));
    data.insert(graphql_databases::project_row_references_loader(
        state.graphql_database_references_context.clone(),
        macro_user_id.clone(),
    ));
    data.insert(state.graphql_time_tracking_context.clone());
    data.insert(state.graphql_passwords_context.clone());
    data.insert(state.graphql_password_vault_hints.clone());
    data.insert(state.graphql_time_report_context.clone());
    data.insert(state.graphql_team_agent_mail_context.clone());
    data.insert(state.graphql_team_agent_mail_hints.clone());
    data.insert(graphql_time_tracking::time_entries_loader(
        state.graphql_time_tracking_context.clone(),
        macro_user_id.clone(),
    ));
    data.insert(state.graphql_notification_reader.clone());
    data.insert(state.graphql_notification_writer.clone());
    data.insert(state.soup_router_state.email_service());
    data.insert(state.entity_access_service.clone());
    data.insert(state.graphql_soup_item_loader.clone());
    data.insert(state.agent_session_log_subscriptions.clone());
    data.insert(state.agent_session_activity_subscriptions.clone());
    data.insert(state.ai_usage_subscriptions.clone());
    // Mutation replies must read their committed state from the primary email
    // service. Ordinary Soup lists and subscriptions retain their own reader.
    data.insert(email_mutation_thread_loader(
        state.soup_router_state.email_service(),
    ));
    data.insert(complete_graph::agent_session_bot_loader(PgBotsRepo::new(
        state.readonly_db.0.clone(),
    )));
    // Read right after the session is created and after its subscription
    // starts, so the log must hold every committed row: the primary.
    data.insert(complete_graph::agent_session_log_loader(
        PgAgentSessionRepo::new(
            state.db.clone(),
            OwnedEntityRegistrar::new(OwnerGrantPolicy::new(PgBotsRepo::new(state.db.clone()))),
        ),
    ));
    let properties =
        complete_graph::entity_properties_loader(macro_user_id.clone(), property_reader);
    // Dependency states read their properties through the same loader as the
    // entity's `properties` edge, so one read serves both.
    data.insert(complete_graph::task_state_property_loader(&properties));
    data.insert(complete_graph::email_content_loader(
        macro_user_id.clone(),
        email_content_reader.clone(),
        email_content_limits(stream_page),
    ));
    let metadata = complete_graph::email_thread_metadata_loader(
        macro_user_id.clone(),
        viewer_id,
        email_content_reader.clone(),
    );
    let projections = complete_graph::email_thread_mail_projection_loader(
        macro_user_id.clone(),
        viewer_id,
        email_content_reader,
    );
    let permissions = complete_graph::entity_permission_loader(
        macro_user_id.clone(),
        organization_id,
        read_access,
    );
    // A stream page is one query (`Some`): a request or subscription
    // (`None`) may also mutate, or outlive what it read.
    if stream_page.is_some() {
        // A stream page is one query: nothing it reads changes under it. The
        // marker and these caches go together: `complete_graph` prefetches a
        // page's items into these loaders, which is wasted on a loader that
        // does not cache.
        metadata.enable_all_cache(true);
        projections.enable_all_cache(true);
        permissions.enable_all_cache(true);
        properties.enable_all_cache(true);
        dependencies.enable_all_cache(true);
        data.insert(graphql_soup::SoupPagePrefetch);
    }
    data.insert(dependencies);
    data.insert(metadata);
    data.insert(projections);
    data.insert(permissions);
    // A request gets its loader from `graphql_query_context_data`; each
    // WebSocket operation builds its own (`ShareProvenancePerOperation`).
    data.insert(graphql_soup::ShareProvenanceSource::new(
        macro_user_id.clone(),
        state.entity_access_service.clone(),
    ));
    data.insert(properties);
    data.insert(complete_graph::EmailFocusContext(
        state.email_focus_reader.clone(),
    ));
    data.insert(complete_graph::email_thread_focus_loader(
        macro_user_id.clone(),
        state.email_focus_reader.clone(),
    ));
    data.insert(complete_graph::entity_favorite_loader(
        macro_user_id.clone(),
        state.favorites_service.clone(),
    ));
    data.insert(property_writer);
    data.insert(complete_graph::entity_notifications_loader(
        macro_user_id.clone(),
        state.graphql_notification_reader.clone(),
    ));
    // The feed resolver reads the reader directly; the edge goes through
    // the request's DataLoader.
    data.insert(state.activity_reader.clone());
    let activity_properties: Arc<
        dyn activity_core::property_visibility::ActivityPropertyVisibility,
    > = state.properties_service.clone();
    data.insert(activity_properties);
    data.insert(complete_graph::entity_activity_loader(
        macro_user_id,
        state.activity_reader.clone(),
    ));
}

struct EntityPropertyGraphqlHydrator(
    Arc<databases_outbound::pg_entity_property_hydrator::PgEntityPropertyHydrator>,
);

impl complete_graph::DatabaseRowPropertyHydrator for EntityPropertyGraphqlHydrator {
    fn hydrate_database_rows<'a>(
        &'a self,
        user_id: &'a macro_user_id::user_id::MacroUserIdStr<'static>,
        rows: &'a mut std::collections::HashMap<
            Uuid,
            Vec<properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition>,
        >,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<(), rootcause::Report>> + Send + 'a>,
    > {
        Box::pin(async move {
            use databases_core::entity_property_hydration::EntityPropertyRowHydrator;
            let mut by_row_id = rows
                .drain()
                .map(|(id, props)| (databases_types::RowId::from_uuid(id), props))
                .collect();
            self.0.hydrate_rows(user_id, &mut by_row_id).await?;
            for (row_id, props) in by_row_id {
                rows.insert(row_id.into_uuid(), props);
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod test;
