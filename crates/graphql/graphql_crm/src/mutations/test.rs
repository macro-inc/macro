use async_graphql::{Context, EmptySubscription, Object, Request, Schema, SimpleObject, Value};
use entity_kind::Entity;
use graphql_soup::SoupEntityEdges;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

use super::CrmMutationRoot;
use crate::PersonSession;

/// Minimal query root for the isolated mutation schema.
struct QueryRoot;

#[Object]
impl QueryRoot {
    async fn health(&self) -> bool {
        true
    }
}

/// Minimal composed edge object needed by the shared mutation result.
#[derive(Clone, SimpleObject)]
struct TestSoupEdges {
    available: bool,
}

/// Minimal email edge object needed by the Soup edge trait.
#[derive(Clone, SimpleObject)]
struct TestEmailEdges {
    available: bool,
}

/// Minimal agent-session edge object needed by the Soup edge trait.
#[derive(Clone, SimpleObject)]
struct TestAgentSessionEdges {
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
    type EmailThreadEdges = TestEmailEdges;
    type CrmRecordEdges = TestEmailEdges;
    type InitiativeEdges = TestEmailEdges;
    type AgentSessionEdges = TestAgentSessionEdges;
    type DocumentEdges = TestEmailEdges;

    fn document_edges(_document_id: uuid::Uuid, _is_task: bool) -> Self::DocumentEdges {
        TestEmailEdges { available: true }
    }

    fn from_entity(_entity: Entity<'static>) -> Self {
        Self { available: true }
    }

    fn initiative_edges(_initiative_id: Uuid) -> Self::InitiativeEdges {
        TestEmailEdges { available: true }
    }

    fn email_thread_edges(_email_thread_id: Uuid) -> Self::EmailThreadEdges {
        TestEmailEdges { available: true }
    }

    fn crm_record_edges(_record: entity_kind::Entity<'static>) -> Self::CrmRecordEdges {
        TestEmailEdges { available: true }
    }

    async fn resolve_email_cache_projection(
        &self,
        _ctx: &Context<'_>,
        _email_thread_id: Uuid,
    ) -> async_graphql::Result<Option<String>> {
        Ok(None)
    }

    fn agent_session_edges(_session_id: Uuid, _bot_id: Uuid) -> Self::AgentSessionEdges {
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
        Ok(true)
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

fn delete_records(company: Uuid) -> Request {
    let viewer = MacroUserIdStr::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .into_owned();
    Request::new(format!(
        r#"mutation {{ deleteCrmRecords(input: {{
            records: [{{recordType: COMPANY, id: "{company}"}}],
            revision: "r1",
            requestKey: "{key}"
        }}) {{ removalId }} }}"#,
        key = Uuid::now_v7(),
    ))
    .data(viewer)
}

fn error_code(response: &async_graphql::Response) -> Option<Value> {
    response
        .errors
        .first()?
        .extensions
        .as_ref()?
        .get("code")
        .cloned()
}

#[tokio::test]
async fn only_the_persons_own_session_may_delete_records() {
    let schema = Schema::build(
        QueryRoot,
        CrmMutationRoot::<TestSoupEdges>::default(),
        EmptySubscription,
    )
    .finish();

    let refused = schema.execute(delete_records(Uuid::now_v7())).await;
    assert_eq!(
        error_code(&refused),
        Some(Value::from("confirmation_required")),
        "{:?}",
        refused.errors
    );

    let person = schema
        .execute(delete_records(Uuid::now_v7()).data(PersonSession))
        .await;
    assert_ne!(
        error_code(&person),
        Some(Value::from("confirmation_required")),
        "{:?}",
        person.errors
    );
}

fn create_record(field: &str, visibility: &str) -> Request {
    let viewer = MacroUserIdStr::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .into_owned();
    Request::new(format!(
        r#"mutation {{ {field}(input: {{
            requestId: "{key}",
            name: "Draft",
            visibility: {visibility}
        }}) {{ recordId }} }}"#,
        key = Uuid::now_v7(),
    ))
    .data(viewer)
}

#[tokio::test]
async fn only_the_persons_own_session_may_create_a_record_kept_to_them() {
    let schema = Schema::build(
        QueryRoot,
        CrmMutationRoot::<TestSoupEdges>::default(),
        EmptySubscription,
    )
    .finish();
    let refused = Some(Value::from("PRIVATE_RECORDS_UNAVAILABLE"));
    for field in ["createCrmCompany", "createCrmContact"] {
        let program = schema.execute(create_record(field, "PRIVATE")).await;
        assert_eq!(error_code(&program), refused, "{:?}", program.errors);
        for request in [
            create_record(field, "PRIVATE").data(PersonSession),
            create_record(field, "TEAM"),
        ] {
            let allowed = schema.execute(request).await;
            assert_ne!(error_code(&allowed), refused, "{:?}", allowed.errors);
        }
    }
}
