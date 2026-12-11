use std::sync::{Arc, Mutex};

use async_graphql::{
    Context, EmptySubscription, MaybeUndefined, Object, Request, Schema, SimpleObject, value,
};
use entity_kind::{Entity, EntityType};
use entity_mutation_core::{
    EntityMutationActor, EntityMutationEffect, UnavailableEntityMutationService,
};
use graphql_permission::GraphqlEntityAccessLevel;
use graphql_soup::SoupEntityEdges;
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::{LinkShare, access_level::AccessLevel};
use tracing::{
    field::{Field, Visit},
    span::{Attributes, Id, Record},
};
use tracing_subscriber::{
    Layer, Registry,
    layer::{Context as LayerContext, SubscriberExt},
};

/// Minimal composed Soup edge object used by the isolated mutation schema.
#[derive(Clone, SimpleObject)]
struct TestSoupEdges {
    /// Keeps the GraphQL object non-empty.
    available: bool,
}

/// Minimal email-specific edge object used by the isolated mutation schema.
#[derive(Clone, SimpleObject)]
struct TestEmailThreadEdges {
    /// Keeps the GraphQL object non-empty.
    available: bool,
}

/// Minimal agent-session-specific edge object used by the isolated schema.
#[derive(Clone, SimpleObject)]
struct TestAgentSessionEdges {
    /// Keeps the GraphQL object non-empty.
    available: bool,
}

impl SoupEntityEdges for TestSoupEdges {
    type Property = String;
    type Notification = String;
    type NotificationFilter = String;
    type ActivityEvent = String;
    type TaskDependencyState = bool;

    async fn resolve_task_dependencies(
        _ctx: &Context<'_>,
        _task_id: uuid::Uuid,
    ) -> async_graphql::Result<Option<bool>> {
        Ok(None)
    }

    async fn resolve_dependent_tasks(
        _ctx: &Context<'_>,
        _task_id: uuid::Uuid,
    ) -> async_graphql::Result<Vec<bool>> {
        Ok(vec![])
    }

    async fn resolve_blocker_tasks(
        _ctx: &Context<'_>,
        _task_id: uuid::Uuid,
    ) -> async_graphql::Result<Vec<bool>> {
        Ok(vec![])
    }
    type EmailThreadEdges = TestEmailThreadEdges;
    type CrmRecordEdges = TestEmailThreadEdges;
    type InitiativeEdges = TestEmailThreadEdges;
    type AgentSessionEdges = TestAgentSessionEdges;
    type DocumentEdges = TestEmailThreadEdges;

    fn document_edges(_document_id: uuid::Uuid, _is_task: bool) -> Self::DocumentEdges {
        TestEmailThreadEdges { available: true }
    }

    fn from_entity(_entity: Entity<'static>) -> Self {
        Self { available: true }
    }

    fn initiative_edges(_initiative_id: uuid::Uuid) -> Self::InitiativeEdges {
        TestEmailThreadEdges { available: true }
    }

    fn email_thread_edges(_email_thread_id: uuid::Uuid) -> Self::EmailThreadEdges {
        TestEmailThreadEdges { available: true }
    }

    fn crm_record_edges(_record: entity_kind::Entity<'static>) -> Self::CrmRecordEdges {
        TestEmailThreadEdges { available: true }
    }

    async fn resolve_email_cache_projection(
        &self,
        _ctx: &Context<'_>,
        _email_thread_id: uuid::Uuid,
    ) -> async_graphql::Result<Option<String>> {
        Ok(None)
    }

    fn agent_session_edges(
        _session_id: uuid::Uuid,
        _bot_id: uuid::Uuid,
    ) -> Self::AgentSessionEdges {
        TestAgentSessionEdges { available: true }
    }

    async fn resolve_properties(
        &self,
        _ctx: &Context<'_>,
    ) -> async_graphql::Result<Vec<Self::Property>> {
        Ok(Vec::new())
    }

    async fn resolve_notifications(
        &self,
        _ctx: &Context<'_>,
        _filter: Option<String>,
        _limit: Option<i32>,
    ) -> async_graphql::Result<Vec<Self::Notification>> {
        Ok(Vec::new())
    }

    async fn resolve_is_favorited(&self, _ctx: &Context<'_>) -> async_graphql::Result<bool> {
        Ok(false)
    }

    async fn resolve_viewer_permission(
        &self,
        _ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_permission::GraphqlEntityPermission>> {
        Ok(None)
    }

    async fn resolve_share_provenance(
        &self,
        _ctx: &Context<'_>,
    ) -> async_graphql::Result<Option<graphql_soup::GraphqlShareProvenance>> {
        Ok(None)
    }

    async fn resolve_activity(
        &self,
        _ctx: &Context<'_>,
        _limit: Option<i32>,
    ) -> async_graphql::Result<Vec<Self::ActivityEvent>> {
        Ok(Vec::new())
    }
}

/// A returned row whose field fails for the row numbered 1.
struct Row(i32);

#[Object]
impl Row {
    /// The row number, or an error for row 1.
    async fn number(&self) -> async_graphql::Result<i32> {
        if self.0 == 1 {
            return Err("the row could not be read".into());
        }
        Ok(self.0)
    }
}

/// A returned row that nests a row whose field can fail.
struct Outer(i32);

#[Object]
impl Outer {
    /// The nested row.
    async fn inner(&self) -> Row {
        Row(self.0)
    }
}

/// Minimal query root used to exercise the mutation module in isolation.
struct QueryRoot;

#[Object]
impl QueryRoot {
    /// Return a trivial value so the test schema has a valid query root.
    async fn health(&self) -> bool {
        true
    }

    /// Exercise input coercion, adapter validation, and conversion without a domain service.
    async fn convert_share_policy(
        &self,
        input: super::UpdateEntitySharePolicyInput,
    ) -> async_graphql::Result<
        async_graphql::Json<permissions_types::share_permission::UpdateSharePermissionRequestV2>,
    > {
        super::validate_share_policy_inputs(std::slice::from_ref(&input))?;
        Ok(async_graphql::Json(input.into_model()?.policy))
    }

    /// Return a successful domain outcome whose deletion cannot be represented by Soup.
    async fn unsupported_deletion(&self) -> super::GraphqlMutationSuccess<TestSoupEdges> {
        super::GraphqlMutationSuccess {
            effects: vec![EntityMutationEffect::deleted(
                EntityType::User.with_entity_string("user-1".to_string()),
            )],
            require_effect_rows: false,
            edges: std::marker::PhantomData,
        }
    }

    /// Return committed outcomes with broken, empty, and partly readable effects.
    async fn committed_copies(&self) -> Vec<super::GraphqlEntityMutationResult<TestSoupEdges>> {
        vec![
            super::GraphqlEntityMutationResult::from_updated_entity(
                EntityType::Document.with_entity_string("committed-copy".to_string()),
            ),
            super::GraphqlEntityMutationResult::Success(super::GraphqlMutationSuccess {
                effects: Vec::new(),
                require_effect_rows: true,
                edges: std::marker::PhantomData,
            }),
            super::GraphqlEntityMutationResult::Success(super::GraphqlMutationSuccess {
                effects: vec![
                    EntityMutationEffect::updated(
                        EntityType::User.with_entity_string("missing".into()),
                    ),
                    EntityMutationEffect::deleted(
                        EntityType::Document.with_entity_string("readable-effect".into()),
                    ),
                ],
                require_effect_rows: true,
                edges: std::marker::PhantomData,
            }),
        ]
    }

    /// Return three rows whose middle one fails to resolve a nested field.
    async fn partly_readable_nested(&self) -> super::CommittedEffects<Outer> {
        super::CommittedEffects(vec![Outer(0), Outer(1), Outer(2)])
    }

    /// Return three rows whose middle one fails to resolve a field.
    async fn partly_readable_rows(&self) -> super::CommittedEffects<Row> {
        super::CommittedEffects(vec![Row(0), Row(1), Row(2)])
    }

    /// Return a successful outcome that trashes a database and a form.
    async fn database_and_form_effects(&self) -> super::GraphqlMutationSuccess<TestSoupEdges> {
        super::GraphqlMutationSuccess {
            effects: vec![
                EntityMutationEffect::deleted(
                    EntityType::Database.with_entity_string("database-1".to_string()),
                ),
                EntityMutationEffect::deleted(
                    EntityType::Form.with_entity_string("form-1".to_string()),
                ),
            ],
            require_effect_rows: true,
            edges: std::marker::PhantomData,
        }
    }

    /// A committed appearance write whose Soup loader is unavailable.
    async fn appearance_with_unavailable_soup(
        &self,
    ) -> super::GraphqlMutationSuccess<TestSoupEdges> {
        super::GraphqlMutationSuccess::new(vec![EntityMutationEffect::updated(
            EntityType::Document.with_entity_string("document-1".to_owned()),
        )])
    }
}

#[tokio::test]
async fn appearance_preserves_a_committed_write_when_soup_hydration_fails() {
    let schema = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .data(EntityMutationActor {
            user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
            organization_id: None,
            account_manager: false,
        })
        .finish();
    let response = schema
        .execute("{ appearanceWithUnavailableSoup { __typename effects { __typename } } }")
        .await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].path.last(),
        Some(&async_graphql::PathSegment::Field("effects".into()))
    );
    assert_eq!(
        response.data,
        value!({ "appearanceWithUnavailableSoup": {
            "__typename": "GraphqlMutationSuccess", "effects": []
        } })
    );
}

#[tokio::test]
async fn appearance_requires_an_actor_and_preserves_domain_refusals() {
    const OPERATION: &str = r#"
        mutation {
          setEntityAppearance(input: {
            entity: { type: INITIATIVE, id: "fixture-initiative" }
            icon: { emoji: "🌿" }
            color: GREEN
          }) {
            effects { __typename }
          }
        }
    "#;
    let schema = Schema::build(
        QueryRoot,
        crate::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .data(Arc::new(UnavailableEntityMutationService))
    .finish();

    let response = schema.execute(OPERATION).await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("EntityMutationActor"));
    let response = schema
        .execute(Request::new(OPERATION).data(EntityMutationActor {
            user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
            organization_id: None,
            account_manager: false,
        }))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].message,
        "Operation is not supported for this entity",
    );
    assert_eq!(
        response.errors[0]
            .extensions
            .as_ref()
            .and_then(|extensions| extensions.get("code")),
        Some(&async_graphql::resolver_utils::enum_value(
            super::GraphqlEntityMutationErrorCode::UnsupportedOperation,
        ))
    );
}

#[tokio::test]
async fn mutation_results_return_typed_errors() {
    let service = Arc::new(UnavailableEntityMutationService);
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: Some(42),
        account_manager: false,
    };
    let request = Request::new(
        r#"
        mutation {
          renameEntities(
            inputs: [{
              entity: { type: DOCUMENT, id: "document-1" }
              displayName: "Renamed"
            }]
          ) {
            results {
              __typename
              ... on GraphqlMutationSuccess {
                effects {
                  __typename
                  ... on GraphqlCacheDeletion { graphqlTypeName entityId }
                }
              }
              ... on GraphqlMutationError {
                errorCode
                message
              }
            }
          }
        }
        "#,
    )
    .data(service)
    .data(actor);

    let response = Schema::build(
        QueryRoot,
        crate::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .finish()
    .execute(request)
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({
            "renameEntities": {
                "results": [{
                    "__typename": "GraphqlMutationError",
                    "errorCode": "UNSUPPORTED_OPERATION",
                    "message": "Operation is not supported for this entity",
                }],
            },
        })
    );
}

#[tokio::test]
async fn unsupported_soup_deletion_is_a_graphql_error() {
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: Some(42),
        account_manager: false,
    };
    let response = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .finish()
        .execute(Request::new("{ unsupportedDeletion { effects { __typename } } }").data(actor))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert!(
        response.errors[0]
            .message
            .contains("cannot be represented as a Soup cache deletion")
    );
}

#[tokio::test]
async fn an_effect_error_preserves_committed_batch_outcomes() {
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: None,
        account_manager: false,
    };
    let response = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .finish()
        .execute(
            Request::new(
                "{ committedCopies { __typename ... on GraphqlMutationSuccess { effects { __typename } } } }",
            )
            .data(actor),
        )
        .await;

    assert_eq!(response.errors.len(), 2);
    assert_eq!(
        response.errors[0].path,
        [
            async_graphql::PathSegment::Field("committedCopies".into()),
            async_graphql::PathSegment::Index(0),
            async_graphql::PathSegment::Field("effects".into()),
        ],
    );
    assert_eq!(
        response.errors[1].path,
        [
            async_graphql::PathSegment::Field("committedCopies".into()),
            async_graphql::PathSegment::Index(2),
            async_graphql::PathSegment::Field("effects".into()),
        ],
    );
    assert_eq!(
        response.data,
        value!({
            "committedCopies": [
                { "__typename": "GraphqlMutationSuccess", "effects": [] },
                { "__typename": "GraphqlMutationSuccess", "effects": [] },
                { "__typename": "GraphqlMutationSuccess", "effects": [{"__typename": "GraphqlCacheDeletion"}] },
            ],
        }),
    );
}

#[tokio::test]
async fn duplicate_rejects_two_folder_roots_before_dispatched_writes() {
    let response = Schema::build(
        QueryRoot,
        super::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .finish()
    .execute(
        r#"mutation {
            duplicateEntities(inputs: [
                { entity: { type: PROJECT, id: "a" } }
                { entity: { type: PROJECT, id: "b" } }
            ]) { results { __typename } }
        }"#,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({"duplicateEntities": {"results": [
            {"__typename": "GraphqlMutationError"}, {"__typename": "GraphqlMutationError"},
        ]}})
    );
}

#[tokio::test]
async fn duplicate_caps_folder_roots_across_aliases() {
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: None,
        account_manager: false,
    };
    let response = Schema::build(
        QueryRoot,
        super::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .extension(super::FolderCopyRequestLimit)
    .data(Arc::new(UnavailableEntityMutationService))
    .data(actor)
    .finish()
    .execute(
        r#"mutation {
            a: duplicateEntities(inputs: [{ entity: { type: PROJECT, id: "a" } }])
                { results { ... on GraphqlMutationError { errorCode } } }
            b: duplicateEntities(inputs: [{ entity: { type: PROJECT, id: "b" } }])
                { results { ... on GraphqlMutationError { errorCode } } }
        }"#,
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({
            "a": { "results": [{"errorCode": "UNSUPPORTED_OPERATION"}] },
            "b": { "results": [{"errorCode": "INVALID_INPUT"}] },
        }),
    );
}

#[tokio::test]
async fn database_and_form_deletions_are_soup_cache_deletions() {
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: Some(42),
        account_manager: false,
    };
    let response = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .finish()
        .execute(
            Request::new(
                "{ databaseAndFormEffects { effects { ... on GraphqlCacheDeletion { graphqlTypeName entityId } } } }",
            )
            .data(actor),
        )
        .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data,
        value!({ "databaseAndFormEffects": { "effects": [
            { "graphqlTypeName": "GraphqlSoupDatabase", "entityId": "database-1" },
            { "graphqlTypeName": "GraphqlSoupForm", "entityId": "form-1" },
        ] } })
    );
}

#[test]
fn batch_validation_rejects_oversized_and_duplicate_requests() {
    let oversized = (0..=super::MAX_ENTITY_MUTATION_BATCH).map(|index| {
        (
            graphql_common::GraphqlEntityType::Document,
            format!("document-{index}"),
        )
    });
    let error = super::validate_batch("renameEntities", oversized).unwrap_err();
    assert!(error.message.contains("accepts at most"));

    let duplicate = [
        (
            graphql_common::GraphqlEntityType::Document,
            "document-1".to_owned(),
        ),
        (
            graphql_common::GraphqlEntityType::Document,
            "document-1".to_owned(),
        ),
    ];
    let error = super::validate_batch("renameEntities", duplicate).unwrap_err();
    assert!(error.message.contains("duplicate entity"));
}

#[tokio::test]
async fn graphql_team_share_variables_preserve_undefined_null_and_values() {
    let schema = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription).finish();
    for (variables, expected) in [
        (value!({}), value!({ "channelSharePermissions": null })),
        (
            value!({ "teamShareAccessLevel": null }),
            value!({ "teamShareAccessLevel": null, "channelSharePermissions": null }),
        ),
        (
            value!({ "teamShareAccessLevel": "VIEW" }),
            value!({ "teamShareAccessLevel": "view", "channelSharePermissions": null }),
        ),
        (
            value!({ "teamShareAccessLevel": "COMMENT" }),
            value!({ "teamShareAccessLevel": "comment", "channelSharePermissions": null }),
        ),
        (
            value!({ "teamShareAccessLevel": "EDIT" }),
            value!({ "teamShareAccessLevel": "edit", "channelSharePermissions": null }),
        ),
        // The adapter forwards OWNER so the domain can reject it per entity.
        (
            value!({ "teamShareAccessLevel": "OWNER" }),
            value!({ "teamShareAccessLevel": "owner", "channelSharePermissions": null }),
        ),
    ] {
        let response = schema
            .execute(
                Request::new(
                    r#"query($policy: EntitySharePolicyInput!) {
                        convertSharePolicy(input: {
                            entity: { type: DOCUMENT, id: "document-1" }
                            policy: $policy
                        })
                    }"#,
                )
                .variables(async_graphql::Variables::from_value(
                    value!({ "policy": variables }),
                )),
            )
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data, value!({ "convertSharePolicy": expected }));
    }
}

#[tokio::test]
async fn graphql_team_share_literals_are_independent_of_link_sharing() {
    let schema = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription).finish();
    for (policy, expected) in [
        ("{}", value!({ "channelSharePermissions": null })),
        (
            "{ teamShareAccessLevel: null, linkShare: PUBLIC, linkShareAccessLevel: VIEW }",
            value!({
                "teamShareAccessLevel": null,
                "linkShare": "PUBLIC",
                "linkShareAccessLevel": "view",
                "channelSharePermissions": null,
            }),
        ),
        (
            "{ teamShareAccessLevel: EDIT, linkShare: null, linkShareAccessLevel: null }",
            value!({
                "teamShareAccessLevel": "edit",
                "linkShare": null,
                "linkShareAccessLevel": null,
                "channelSharePermissions": null,
            }),
        ),
        (
            "{ linkShare: TEAM, linkShareAccessLevel: COMMENT }",
            value!({
                "linkShare": "TEAM",
                "linkShareAccessLevel": "comment",
                "channelSharePermissions": null,
            }),
        ),
    ] {
        let response = schema
            .execute(format!(
                r#"{{ convertSharePolicy(input: {{
                    entity: {{ type: DOCUMENT, id: "document-1" }}
                    policy: {policy}
                }}) }}"#,
            ))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(response.data, value!({ "convertSharePolicy": expected }));
    }
}

fn share_policy_input(
    link_share: MaybeUndefined<super::GraphqlLinkShare>,
    link_share_access_level: MaybeUndefined<GraphqlEntityAccessLevel>,
) -> super::EntitySharePolicyInput {
    super::EntitySharePolicyInput {
        link_share,
        link_share_access_level,
        team_share_access_level: MaybeUndefined::Undefined,
        channel_share_permissions: None,
    }
}

fn share_policy_update_input(
    link_share: MaybeUndefined<super::GraphqlLinkShare>,
    link_share_access_level: MaybeUndefined<GraphqlEntityAccessLevel>,
) -> super::UpdateEntitySharePolicyInput {
    super::UpdateEntitySharePolicyInput {
        entity: super::EntityRefInput {
            entity_type: graphql_common::GraphqlEntityType::Document,
            id: "document-1".into(),
        },
        policy: share_policy_input(link_share, link_share_access_level),
    }
}

#[test]
fn share_policy_input_preserves_undefined_and_null_link_updates() {
    let unchanged =
        share_policy_input(MaybeUndefined::Undefined, MaybeUndefined::Undefined).into_model();
    assert_eq!(unchanged.link_share, None);
    assert_eq!(unchanged.link_share_access_level, None);

    let disabled = share_policy_input(MaybeUndefined::Null, MaybeUndefined::Null).into_model();
    assert_eq!(disabled.link_share, Some(None));
    assert_eq!(disabled.link_share_access_level, Some(None));
}

#[test]
fn share_policy_input_converts_public_and_team_link_updates() {
    let public = share_policy_input(
        MaybeUndefined::Value(super::GraphqlLinkShare::Public),
        MaybeUndefined::Value(GraphqlEntityAccessLevel::View),
    )
    .into_model();
    assert_eq!(public.link_share, Some(Some(LinkShare::Public)));
    assert_eq!(
        public.link_share_access_level,
        Some(Some(AccessLevel::View))
    );

    let team = share_policy_input(
        MaybeUndefined::Value(super::GraphqlLinkShare::Team),
        MaybeUndefined::Value(GraphqlEntityAccessLevel::Edit),
    )
    .into_model();
    assert_eq!(team.link_share, Some(Some(LinkShare::Team)));
    assert_eq!(team.link_share_access_level, Some(Some(AccessLevel::Edit)));
}

#[test]
fn share_policy_validation_allows_undefined_and_null_link_updates() {
    let unchanged = [share_policy_update_input(
        MaybeUndefined::Undefined,
        MaybeUndefined::Undefined,
    )];
    super::validate_share_policy_inputs(&unchanged).unwrap();

    let disabled = [share_policy_update_input(
        MaybeUndefined::Null,
        MaybeUndefined::Undefined,
    )];
    super::validate_share_policy_inputs(&disabled).unwrap();
}

#[test]
fn share_policy_validation_requires_access_levels_for_public_and_team_links() {
    for link_share in [
        super::GraphqlLinkShare::Public,
        super::GraphqlLinkShare::Team,
    ] {
        for link_share_access_level in [MaybeUndefined::Undefined, MaybeUndefined::Null] {
            let inputs = [share_policy_update_input(
                MaybeUndefined::Value(link_share),
                link_share_access_level,
            )];
            let error = super::validate_share_policy_inputs(&inputs).unwrap_err();
            assert!(error.message.contains("linkShareAccessLevel is required"));
        }

        let inputs = [share_policy_update_input(
            MaybeUndefined::Value(link_share),
            MaybeUndefined::Value(GraphqlEntityAccessLevel::View),
        )];
        super::validate_share_policy_inputs(&inputs).unwrap();
    }
}

#[test]
fn share_policy_validation_requires_access_levels_for_channel_grants() {
    let inputs = [super::UpdateEntitySharePolicyInput {
        entity: super::EntityRefInput {
            entity_type: graphql_common::GraphqlEntityType::Document,
            id: "document-1".into(),
        },
        policy: super::EntitySharePolicyInput {
            link_share: MaybeUndefined::Undefined,
            link_share_access_level: MaybeUndefined::Undefined,
            team_share_access_level: MaybeUndefined::Undefined,
            channel_share_permissions: Some(vec![super::ChannelSharePolicyInput {
                operation: super::GraphqlSharePolicyOperation::Add,
                channel_id: "channel-1".into(),
                access_level: None,
            }]),
        },
    }];
    let error = super::validate_share_policy_inputs(&inputs).unwrap_err();
    assert!(error.message.contains("accessLevel is required"));
}

/// Captures every span field value, including values recorded after creation.
#[derive(Clone, Default)]
struct RecordedSpanFields(Arc<Mutex<Vec<(String, String)>>>);

impl RecordedSpanFields {
    fn get(&self, name: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.clone())
    }
}

impl Visit for RecordedSpanFields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .push((field.name().to_string(), format!("{value:?}")));
    }
}

impl<S: tracing::Subscriber> Layer<S> for RecordedSpanFields {
    fn on_new_span(&self, attrs: &Attributes<'_>, _id: &Id, _ctx: LayerContext<'_, S>) {
        attrs.record(&mut self.clone());
    }

    fn on_record(&self, _id: &Id, values: &Record<'_>, _ctx: LayerContext<'_, S>) {
        values.record(&mut self.clone());
    }
}

#[tokio::test]
async fn batch_span_records_per_item_failures() {
    let fields = RecordedSpanFields::default();
    let _guard = tracing::subscriber::set_default(Registry::default().with(fields.clone()));
    let actor = EntityMutationActor {
        user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
        organization_id: Some(42),
        account_manager: false,
    };
    let response = Schema::build(
        QueryRoot,
        crate::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .finish()
    .execute(
        Request::new(
            r#"mutation {
              trashEntities(entities: [
                { type: DOCUMENT, id: "document-1" }
                { type: DOCUMENT, id: "document-2" }
              ]) { results { __typename } }
            }"#,
        )
        .data(Arc::new(UnavailableEntityMutationService))
        .data(actor),
    )
    .await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(fields.get("entity_mutation.count").as_deref(), Some("2"));
    assert_eq!(
        fields.get("entity_mutation.failed_count").as_deref(),
        Some("2")
    );
    assert_eq!(
        fields.get("entity_mutation.error_code").as_deref(),
        Some("UnsupportedOperation")
    );
}

#[tokio::test]
async fn a_row_that_fails_to_resolve_leaves_its_siblings() {
    let response = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .finish()
        .execute(Request::new("{ partlyReadableRows { number } }"))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].path,
        [
            async_graphql::PathSegment::Field("partlyReadableRows".into()),
            async_graphql::PathSegment::Index(1),
            async_graphql::PathSegment::Field("number".into()),
        ],
    );
    assert_eq!(
        response.data,
        value!({ "partlyReadableRows": [{ "number": 0 }, { "number": 2 }] }),
    );
}

#[tokio::test]
async fn a_row_with_a_failing_nested_field_is_left_out() {
    let response = Schema::build(QueryRoot, async_graphql::EmptyMutation, EmptySubscription)
        .finish()
        .execute(Request::new(
            "{ partlyReadableNested { inner { number } } }",
        ))
        .await;

    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].path,
        [
            async_graphql::PathSegment::Field("partlyReadableNested".into()),
            async_graphql::PathSegment::Index(1),
            async_graphql::PathSegment::Field("inner".into()),
            async_graphql::PathSegment::Field("number".into()),
        ],
    );
    assert_eq!(
        response.data,
        value!({
            "partlyReadableNested": [
                { "inner": { "number": 0 } },
                { "inner": { "number": 2 } },
            ],
        }),
    );
}

/// Neither a public link nor a permanent delete is undone by revoking an
/// account manager, so a manager's credential is refused both before the
/// service runs; the account holder reaches the service, and a manager may
/// still share with the team.
#[tokio::test]
async fn an_account_manager_opens_no_public_link_and_deletes_nothing_permanently() {
    let schema = Schema::build(
        QueryRoot,
        crate::EntityMutationRoot::<UnavailableEntityMutationService, TestSoupEdges>::new(),
        EmptySubscription,
    )
    .data(Arc::new(UnavailableEntityMutationService))
    .finish();
    let run = |operation: &'static str, account_manager: bool| {
        schema.execute(Request::new(operation).data(EntityMutationActor {
            user_id: MacroUserIdStr::parse_from_str("macro|graphql-test@example.com").unwrap(),
            organization_id: None,
            account_manager,
        }))
    };
    const PUBLIC: &str = r#"mutation {
      updateEntitySharePolicies(inputs: [{
        entity: { type: DOCUMENT, id: "document-1" }
        policy: { linkShare: PUBLIC, linkShareAccessLevel: VIEW }
      }]) { results { __typename } }
    }"#;
    const TEAM: &str = r#"mutation {
      updateEntitySharePolicies(inputs: [{
        entity: { type: DOCUMENT, id: "document-1" }
        policy: { linkShare: TEAM, linkShareAccessLevel: VIEW }
      }]) { results { __typename } }
    }"#;
    const DELETE: &str = r#"mutation {
      deleteEntitiesPermanently(entities: [{ type: DOCUMENT, id: "document-1" }]) {
        results { __typename }
      }
    }"#;

    for operation in [PUBLIC, DELETE] {
        let response = run(operation, true).await;
        assert_eq!(response.errors.len(), 1, "{operation}");
        assert_eq!(response.errors[0].message, super::ACCOUNT_MANAGER_REFUSAL);
        let response = run(operation, false).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
    }
    let response = run(TEAM, true).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
}
