use std::sync::Mutex;

use crate::{
    NewGraphqlTask, TaskCreation, TaskCreationContext, TaskCreationError, TaskCreationFuture,
};

use super::*;

/// Records each create it is asked for and answers with `refusal`, if set.
#[derive(Default)]
struct RecordingTaskCreation {
    creates: Mutex<Vec<NewGraphqlTask>>,
    refusal: Mutex<Option<TaskCreationError>>,
}

impl TaskCreation for Arc<RecordingTaskCreation> {
    fn create_task(&self, task: NewGraphqlTask) -> TaskCreationFuture<'_> {
        Box::pin(async move {
            self.creates.lock().unwrap().push(task);
            match self.refusal.lock().unwrap().take() {
                Some(refusal) => Err(refusal),
                None => Ok(()),
            }
        })
    }
}

fn soup_task(id: Uuid) -> SoupItem<()> {
    match soup_document(id) {
        SoupItem::Document(mut document) => {
            document.sub_type = Some(models_soup::document::SoupDocumentSubType::Task {
                is_completed: false,
            });
            SoupItem::Document(document)
        }
        other => other,
    }
}

async fn create(
    harness: &TestHarness,
    creation: &Arc<RecordingTaskCreation>,
    id: &str,
) -> async_graphql::Response {
    let viewer = MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap();
    let mutation = format!(
        r#"mutation {{ createTask(input: {{
            id: "{id}"
            name: "Ship it"
            properties: [{{ propertyDefinitionId: "status", value: {{ string: "open" }} }}]
            pinnedPropertyDefinitionIds: ["status"]
        }}) {{ __typename id name }} }}"#
    );
    harness
        .schema
        .execute(
            harness
                .request(&mutation, authenticated_parts())
                .data(viewer)
                .data(TaskCreationContext::new(Arc::clone(creation))),
        )
        .await
}

fn error_code(response: &async_graphql::Response) -> Option<String> {
    let extensions = response.errors.first()?.extensions.as_ref()?;
    match extensions.get("code")? {
        async_graphql::Value::String(code) => Some(code.clone()),
        _ => None,
    }
}

#[tokio::test]
async fn a_task_is_created_under_the_client_id_and_read_back_from_the_primary() {
    let harness = harness();
    let id = Uuid::now_v7();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(id)]);
    let creation = Arc::new(RecordingTaskCreation::default());

    let response = create(&harness, &creation, &id.to_string()).await;

    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["createTask"],
        serde_json::json!({
            "__typename": "GraphqlSoupDocument",
            "id": id.to_string(),
            "name": format!("Document {id}"),
        })
    );
    let creates = creation.creates.lock().unwrap();
    let [task] = creates.as_slice() else {
        panic!("expected one create, got {creates:?}");
    };
    assert_eq!(task.id, id);
    assert_eq!(task.name, "Ship it");
    assert_eq!(task.property_values.len(), 1);
    assert_eq!(task.property_values[0].0, "status");
    assert_eq!(
        task.pinned_property_definition_ids,
        Some(vec!["status".to_owned()])
    );
    assert_eq!(task.share_with_team, None);
}

#[tokio::test]
async fn only_a_uuid_v7_names_a_task() {
    let harness = harness();
    let creation = Arc::new(RecordingTaskCreation::default());

    for id in [Uuid::new_v4().to_string(), "not-a-uuid".to_owned()] {
        let response = create(&harness, &creation, &id).await;

        assert_eq!(error_code(&response).as_deref(), Some("INVALID"), "{id}");
    }
    assert!(creation.creates.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_id_in_use_by_anything_else_is_a_conflict() {
    let harness = harness();
    let creation = Arc::new(RecordingTaskCreation::default());
    *creation.refusal.lock().unwrap() = Some(TaskCreationError::Conflict);

    let response = create(&harness, &creation, &Uuid::now_v7().to_string()).await;

    assert_eq!(error_code(&response).as_deref(), Some("CONFLICT"));
}

#[tokio::test]
async fn a_created_task_the_primary_cannot_read_back_is_not_found() {
    let harness = harness();
    harness.primary_soup_service.set_raw_response(vec![]);
    let creation = Arc::new(RecordingTaskCreation::default());

    let response = create(&harness, &creation, &Uuid::now_v7().to_string()).await;

    assert_eq!(error_code(&response).as_deref(), Some("NOT_FOUND"));
    assert_eq!(creation.creates.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_create_still_running_asks_for_a_retry_and_reads_nothing() {
    let harness = harness();
    let creation = Arc::new(RecordingTaskCreation::default());
    *creation.refusal.lock().unwrap() = Some(TaskCreationError::StillRunning);

    let response = create(&harness, &creation, &Uuid::now_v7().to_string()).await;

    assert_eq!(error_code(&response).as_deref(), Some("CREATE_IN_PROGRESS"));
}

#[tokio::test]
async fn an_internal_failure_hides_its_cause() {
    let harness = harness();
    let creation = Arc::new(RecordingTaskCreation::default());
    *creation.refusal.lock().unwrap() = Some(TaskCreationError::Internal(rootcause::report!(
        "database password=hunter2"
    )));

    let response = create(&harness, &creation, &Uuid::now_v7().to_string()).await;

    assert_eq!(error_code(&response).as_deref(), Some("INTERNAL"));
    assert_eq!(response.errors[0].message, "task create failed");
}

#[tokio::test]
async fn one_request_creates_at_most_one_task() {
    let harness = harness();
    let first = Uuid::now_v7();
    harness
        .primary_soup_service
        .set_raw_response(vec![soup_task(first)]);
    let creation = Arc::new(RecordingTaskCreation::default());
    let viewer = MacroUserIdStr::parse_from_str(VALID_USER_ID).unwrap();
    let mutation = format!(
        r#"mutation {{
            a: createTask(input: {{ id: "{first}", name: "One" }}) {{ id }}
            b: createTask(input: {{ id: "{}", name: "Two" }}) {{ id }}
        }}"#,
        Uuid::now_v7()
    );

    let response = harness
        .schema
        .execute(
            harness
                .request(&mutation, authenticated_parts())
                .data(viewer)
                .data(TaskCreationContext::new(Arc::clone(&creation))),
        )
        .await;

    assert_eq!(error_code(&response).as_deref(), Some("INVALID"));
    let creates = creation.creates.lock().unwrap();
    let [task] = creates.as_slice() else {
        panic!("expected one create, got {creates:?}");
    };
    assert_eq!(task.id, first);
}
