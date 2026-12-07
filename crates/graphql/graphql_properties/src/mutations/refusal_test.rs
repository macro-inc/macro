//! A refused property write reaches clients as its own message and code,
//! never the report's source locations or tracing spans.

use async_graphql::{EmptySubscription, Schema};

use super::*;

/// Minimal query root needed by the mutation schema.
struct Query;

#[Object]
impl Query {
    /// Whether the fixture schema is available.
    async fn ready(&self) -> bool {
        true
    }
}

/// How the fixture writer fails a set.
#[derive(Clone, Copy)]
enum Refusal {
    OneAgent,
    UnusableAgent,
    NoEditAccess,
    Untyped,
}

/// Writer that refuses every set the way the properties service would.
struct RefusingWriter(Refusal);

impl crate::catalog::PropertyCatalogWriter for RefusingWriter {}

impl EntityPropertyWriter for RefusingWriter {
    async fn apply_entity_property_options(
        &self,
        _entity: entity_kind::Entity<'static>,
        _updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!("unexpected option write"))
    }

    async fn delete_entity_property(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _entity_property_id: Uuid,
    ) -> Result<(), rootcause::Report> {
        Err(rootcause::report!("unexpected delete"))
    }

    async fn set_entity_property(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, rootcause::Report> {
        Err(match self.0 {
            Refusal::OneAgent => rootcause::report!(PropertiesErr::Validation(
                "A task can have one agent: Bid Assistant is already assigned".to_owned()
            ))
            .into_dynamic(),
            Refusal::UnusableAgent => rootcause::report!(PropertiesErr::Validation(
                "You can't assign this agent".to_owned()
            ))
            .into_dynamic(),
            Refusal::NoEditAccess => rootcause::report!(AccessError::Unauthorized).into_dynamic(),
            Refusal::Untyped => rootcause::report!("the write was refused"),
        })
    }

    async fn set_task_property(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _value: Option<SetPropertyValue>,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        Err(rootcause::report!("unexpected task property write"))
    }

    async fn apply_task_dependency_delta(
        &self,
        _task_id: Uuid,
        _property_definition_id: Uuid,
        _delta: properties_core::model::TaskDependencyDelta,
    ) -> Result<properties_core::model::EntityPropertyMutation, rootcause::Report> {
        Err(rootcause::report!("unexpected dependency delta"))
    }

    async fn update_entity_property_options(
        &self,
        _entity_type: entity_kind::EntityType,
        _entity_id: String,
        _updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, rootcause::Report> {
        Err(rootcause::report!("unexpected option write"))
    }
}

/// The one error a refused `setEntityProperty` answers: message and code.
async fn refusal(refusal: Refusal) -> (String, Option<async_graphql::Value>) {
    let schema = Schema::build(
        Query,
        PropertiesMutationRoot::<RefusingWriter>::new(),
        EmptySubscription,
    )
    .data(RefusingWriter(refusal))
    .finish();
    let response = schema
        .execute(
            r#"mutation {
                setEntityProperty(input: {
                    entityType: DOCUMENT,
                    entityId: "task-1",
                    propertyDefinitionId: "00000001-0000-0000-0000-000000000001",
                    value: { multiEntityReference: [
                        { entityType: USER, entityId: "bot|00000000-0000-0000-0000-000000000002" }
                    ] }
                }) { id }
            }"#,
        )
        .await;
    assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
    let error = &response.errors[0];
    let code = error
        .extensions
        .as_ref()
        .and_then(|extensions| extensions.get("code"))
        .cloned();
    (error.message.clone(), code)
}

#[tokio::test]
async fn agent_refusals_answer_their_message_as_a_bad_request() {
    assert_eq!(
        refusal(Refusal::OneAgent).await,
        (
            "A task can have one agent: Bid Assistant is already assigned".to_owned(),
            Some(async_graphql::Value::from("BAD_REQUEST")),
        )
    );
    assert_eq!(
        refusal(Refusal::UnusableAgent).await,
        (
            "You can't assign this agent".to_owned(),
            Some(async_graphql::Value::from("BAD_REQUEST")),
        )
    );
}

#[tokio::test]
async fn a_denied_edit_is_forbidden() {
    let (message, code) = refusal(Refusal::NoEditAccess).await;
    assert_eq!(code, Some(async_graphql::Value::from("FORBIDDEN")));
    assert_eq!(message, AccessError::Unauthorized.to_string());
}

#[tokio::test]
async fn any_other_failure_quotes_no_source_location_or_span() {
    let (message, code) = refusal(Refusal::Untyped).await;
    assert_eq!(message, "the write was refused");
    assert_eq!(code, None);
}
