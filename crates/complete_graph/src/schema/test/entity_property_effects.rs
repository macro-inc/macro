use async_graphql::{EmptySubscription, Object, Request, Schema, Variables};
use graphql_properties::{EntityPropertyOptionDelta, PropertyCatalogWriter};
use graphql_soup::PrimarySoupItemLoader;
use model_entity::Entity;
use models_properties::{
    api::requests::SetPropertyValue,
    service::entity_property_with_definition::EntityPropertyWithDefinition,
};

use super::*;
use crate::entity_property_effects::EntityPropertyEffectsRoot;

type TestEdges = SoupEdges<
    NoOpSoupNotificationEdgeReader,
    NoOpEntityPropertyReader,
    NoOpSoupEmailContentEdgeReader,
    NoOpEntityFavoriteEdgeReader,
    NoOpEntityPermissionEdgeReader,
    NoOpActivityReader,
>;

struct TestQuery;

#[Object]
impl TestQuery {
    async fn health(&self) -> bool {
        true
    }
}

struct Writer(CountingSoupService);

impl PropertyCatalogWriter for Writer {}

impl EntityPropertyWriter for Writer {
    async fn apply_entity_property_options(
        &self,
        entity: Entity<'static>,
        updates: Vec<EntityPropertyOptionDelta>,
    ) -> Result<(), Report> {
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].property_definition_id, Uuid::from_u128(2));
        assert_eq!(updates[0].add_option_ids, vec![Uuid::from_u128(3)]);
        assert!(updates[0].remove_option_ids.is_empty());
        let id = entity.entity_id.parse().expect("entity ID");
        let row = match entity.entity_type {
            ModelEntityType::Document => soup_document(id),
            ModelEntityType::Project => soup_project(id),
            _ => panic!("unexpected property target"),
        };
        // The row becomes visible to hydration once the write completes.
        self.0.set_raw_response(vec![row]);
        Ok(())
    }

    async fn delete_entity_property(
        &self,
        _: ModelEntityType,
        _: String,
        _: Uuid,
    ) -> Result<(), Report> {
        unreachable!()
    }

    async fn set_entity_property(
        &self,
        _: ModelEntityType,
        _: String,
        _: Uuid,
        _: Option<SetPropertyValue>,
    ) -> Result<EntityPropertyWithDefinition, Report> {
        unreachable!()
    }

    async fn set_task_property(
        &self,
        _: Uuid,
        _: Uuid,
        _: Option<SetPropertyValue>,
    ) -> Result<properties::domain::model::EntityPropertyMutation, Report> {
        unreachable!()
    }

    async fn apply_task_dependency_delta(
        &self,
        _: Uuid,
        _: Uuid,
        _: properties::domain::model::TaskDependencyDelta,
    ) -> Result<properties::domain::model::EntityPropertyMutation, Report> {
        unreachable!()
    }

    async fn update_entity_property_options(
        &self,
        _: ModelEntityType,
        _: String,
        _: Vec<EntityPropertyOptionDelta>,
    ) -> Result<Vec<EntityPropertyWithDefinition>, Report> {
        unreachable!()
    }
}

#[tokio::test]
async fn composer_tag_write_hydrates_the_committed_parent_from_the_primary() {
    let schema = Schema::new(
        TestQuery,
        EntityPropertyEffectsRoot::<Writer, TestEdges>::default(),
        EmptySubscription,
    );
    for (entity_type, typename) in [
        ("DOCUMENT", "GraphqlSoupDocument"),
        ("PROJECT", "GraphqlSoupProject"),
    ] {
        let primary = CountingSoupService::default();
        let id = Uuid::from_u128(1);
        let definition = Uuid::from_u128(2);
        let option = Uuid::from_u128(3);
        let request = Request::new(format!(
            "mutation {{ updateSoupEntityPropertyOptions(input: {{
                entityType: {entity_type}, entityId: \"{id}\",
                properties: [{{ propertyDefinitionId: \"{definition}\",
                    addOptionIds: [\"{option}\"], removeOptionIds: [] }}]
            }}) {{ effect {{ ... on SoupUpdated {{ item {{ __typename id }} }} }} }} }}"
        ))
        .data(Writer(primary.clone()))
        .data(MacroUserIdStr::parse_from_str(VALID_USER_ID).expect("test user"))
        .data(PrimarySoupItemLoader::new(
            primary.clone(),
            Arc::new(NoOpEmailService),
            NoOpEntityAccessService,
        ));
        let response = schema.execute(request).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().expect("JSON response");
        assert_eq!(
            data["updateSoupEntityPropertyOptions"]["effect"]["item"],
            serde_json::json!({ "__typename": typename, "id": id.to_string() })
        );
        assert_eq!(primary.raw_calls.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn composer_tag_write_reports_an_unavailable_effect_after_commit() {
    let schema = Schema::new(
        TestQuery,
        EntityPropertyEffectsRoot::<Writer, TestEdges>::default(),
        EmptySubscription,
    );
    let id = Uuid::from_u128(1);
    let definition = Uuid::from_u128(2);
    let option = Uuid::from_u128(3);
    let writer = CountingSoupService::default();
    let empty_primary = CountingSoupService::default();
    empty_primary.set_raw_response(vec![]);
    let request = Request::new(format!(
        "mutation {{ updateSoupEntityPropertyOptions(input: {{
            entityType: DOCUMENT, entityId: \"{id}\",
            properties: [{{ propertyDefinitionId: \"{definition}\",
                addOptionIds: [\"{option}\"], removeOptionIds: [] }}]
        }}) {{ effect {{ __typename }} }} }}"
    ))
    .data(Writer(writer))
    .data(MacroUserIdStr::parse_from_str(VALID_USER_ID).expect("test user"))
    .data(PrimarySoupItemLoader::new(
        empty_primary.clone(),
        Arc::new(NoOpEmailService),
        NoOpEntityAccessService,
    ));
    let response = schema.execute(request).await;
    assert_eq!(empty_primary.raw_calls.load(Ordering::SeqCst), 1);
    assert_eq!(response.errors.len(), 1);
    let error = &response.errors[0];
    assert_eq!(error.message, "Committed entity is unavailable");
    assert_eq!(
        error.path,
        [
            async_graphql::PathSegment::Field("updateSoupEntityPropertyOptions".into()),
            async_graphql::PathSegment::Field("effect".into()),
        ]
    );
    assert_eq!(
        response.data.into_json().expect("JSON response"),
        serde_json::json!({ "updateSoupEntityPropertyOptions": { "effect": null } })
    );
}

#[tokio::test]
async fn composer_tag_write_rejects_unbounded_or_duplicate_deltas_before_access() {
    let schema = Schema::new(
        TestQuery,
        EntityPropertyEffectsRoot::<Writer, TestEdges>::default(),
        EmptySubscription,
    );
    let delta = |id, add: Vec<Uuid>, remove: Vec<Uuid>| {
        serde_json::json!({
            "propertyDefinitionId": Uuid::from_u128(id),
            "addOptionIds": add,
            "removeOptionIds": remove,
        })
    };
    let option = Uuid::from_u128(3);
    let cases = [
        (
            (1..=101)
                .map(|id| delta(id, vec![], vec![]))
                .collect::<Vec<_>>(),
            "Cannot update more than 100 properties at once",
        ),
        (
            vec![delta(2, vec![option; 500], vec![option])],
            "Cannot change more than 500 options for a property at once",
        ),
        (
            vec![delta(2, vec![], vec![]), delta(2, vec![], vec![])],
            "Duplicate property id in request",
        ),
    ];
    for (properties, message) in cases {
        let response = schema
            .execute(
                Request::new(
                    "mutation Save($input: UpdateEntityPropertyOptionsInput!) {
                        updateSoupEntityPropertyOptions(input: $input) {
                            effect { __typename }
                        }
                    }",
                )
                .variables(Variables::from_json(serde_json::json!({
                    "input": {
                        "entityType": "DOCUMENT",
                        "entityId": Uuid::from_u128(1),
                        "properties": properties,
                    }
                })))
                .data(MacroUserIdStr::parse_from_str(VALID_USER_ID).expect("test user")),
            )
            .await;
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message, message);
    }
}
