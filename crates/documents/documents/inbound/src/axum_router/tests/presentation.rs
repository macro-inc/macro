use super::*;
use documents_core::presentation::{
    PresentationFiles, PresentationService, PresentationWrite, StoredPresentation,
};
use pptx_engine::{Presentation, inspect::ShapeKindName};

const DECK_ID: &str = "019fd3b9-3c6c-7c05-89c2-a27f01218140";
const PROJECT_ID: Uuid = Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0456);
const DECK: &[u8] = include_bytes!(
    "../../../../../../engines/pptx/pptx_engine/tests/corpus/generated/tables-financial-statement.pptx"
);

/// Versions of one deck, newest last; version ids count from 1.
struct MemoryDeck {
    versions: Mutex<Vec<Vec<u8>>>,
}

#[async_trait]
impl PresentationFiles for MemoryDeck {
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation> {
        assert_eq!(document_id, DECK_ID);
        let versions = self.versions.lock().unwrap();
        Ok(StoredPresentation {
            bytes: versions.last().unwrap().clone(),
            version: versions.len() as i64,
        })
    }

    async fn write(
        &self,
        document_id: &str,
        bytes: Vec<u8>,
        expected: i64,
    ) -> anyhow::Result<PresentationWrite> {
        assert_eq!(document_id, DECK_ID);
        let mut versions = self.versions.lock().unwrap();
        let latest = versions.len() as i64;
        if latest != expected {
            return Ok(PresentationWrite::Conflict { latest });
        }
        versions.push(bytes);
        Ok(PresentationWrite::Saved {
            version: latest + 1,
        })
    }
}

/// A router over one stored deck, with documents reporting `file_type`.
fn deck_router(
    file_type: FileType,
) -> (
    Router,
    Arc<MemoryDeck>,
    Arc<FakeDocumentService>,
    FakeEntityAccessService,
) {
    let (mut state, documents, access, _) = test_state(NonUserOwners::Disabled);
    *documents.file_type.lock().unwrap() = Some(file_type);
    // Someone else's document, so the caller's access is checked.
    *documents.document_owner.lock().unwrap() =
        Some(Owner::from_principal_str("macro|file-owner@example.com").unwrap());
    let deck = Arc::new(MemoryDeck {
        versions: Mutex::new(vec![DECK.to_vec()]),
    });
    state.presentations = Arc::new(PresentationService::new(deck.clone()));
    (router_for(state), deck, documents, access)
}

/// The first slide's id and its first text shape's id.
fn first_text_shape(bytes: &[u8]) -> (u32, u32) {
    let mut presentation = Presentation::open(bytes.to_vec()).unwrap();
    let outline = presentation.outline().unwrap();
    let slide = &outline.slides[0];
    let shape = slide
        .shapes
        .iter()
        .find(|shape| shape.text_editable && shape.kind != ShapeKindName::Table)
        .unwrap();
    (slide.id, shape.id)
}

fn texts(bytes: &[u8]) -> Vec<String> {
    let mut presentation = Presentation::open(bytes.to_vec()).unwrap();
    let outline = presentation.outline().unwrap();
    outline
        .slides
        .iter()
        .flat_map(|slide| slide.shapes.iter())
        .flat_map(|shape| shape.paragraphs.iter().map(|p| p.text.clone()))
        .collect()
}

fn post_json(path: &str, body: Value) -> Request<Body> {
    with_jwt(Request::post(path).header("content-type", "application/json"))
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn read_describes_only_the_requested_slides_with_view_access() {
    let (router, _, _, access) = deck_router(FileType::Pptx);

    let (status, body) = send(
        &router,
        with_jwt(Request::get(format!("/{DECK_ID}/presentation?slide=2")))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let content = body["content"].as_str().unwrap();
    assert!(content.starts_with("Presentation: "), "{content}");
    assert!(content.contains("\nSlide 2 (id "), "{content}");
    assert!(!content.contains("\nSlide 1 (id "), "{content}");
    assert_eq!(
        access
            .document_access_calls()
            .iter()
            .map(|call| (
                call.user_id.as_str(),
                call.entity_id.as_str(),
                call.entity_type
            ))
            .collect::<Vec<_>>(),
        [(JWT_USER_ID, DECK_ID, EntityType::Document)]
    );
}

#[tokio::test]
async fn read_refuses_documents_that_are_not_decks() {
    let (router, _, _, _) = deck_router(FileType::Pdf);

    let (status, body) = send(
        &router,
        with_jwt(Request::get(format!("/{DECK_ID}/presentation")))
            .body(Body::empty())
            .unwrap(),
    )
    .await;

    assert_eq!(
        (status, body),
        (
            StatusCode::BAD_REQUEST,
            json!({ "message": "bad request: the document is not a PowerPoint (.pptx) presentation" })
        )
    );
}

#[tokio::test]
async fn edit_saves_one_new_version_and_returns_the_changed_slides() {
    let (router, deck, _, _) = deck_router(FileType::Pptx);
    let (slide, shape) = first_text_shape(DECK);

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/edits"),
            json!({ "operations": [
                { "op": "setText", "slide": slide, "shape": shape, "text": "Quarterly results, restated" }
            ] }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["documentId"], DECK_ID);
    assert_eq!(body["structureChanged"], false);
    assert!(
        body["changedSlides"]
            .as_str()
            .unwrap()
            .contains("Quarterly results, restated"),
        "{body}"
    );
    let versions = deck.versions.lock().unwrap();
    assert_eq!(versions.len(), 2);
    assert!(
        texts(&versions[1])
            .iter()
            .any(|text| text == "Quarterly results, restated")
    );
}

#[tokio::test]
async fn structure_reads_the_slides_asked_for_as_data_with_view_access() {
    let (router, _, _, access) = deck_router(FileType::Pptx);
    let (slide, shape) = first_text_shape(DECK);

    let (status, body) = send(
        &router,
        with_jwt(Request::get(format!(
            "/{DECK_ID}/presentation/structure?slide=1"
        )))
        .body(Body::empty())
        .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version"], 1);
    assert_eq!(body["slides"].as_array().unwrap().len(), 1);
    assert_eq!(body["slides"][0]["number"], 1);
    assert_eq!(body["slides"][0]["id"], slide);
    assert!(
        body["slides"][0]["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == shape),
        "{body}"
    );
    assert!(!body["layouts"].as_array().unwrap().is_empty());
    assert_eq!(access.document_access_calls().len(), 1);
}

#[tokio::test]
async fn structure_refuses_a_slide_outside_the_deck() {
    let (router, _, _, _) = deck_router(FileType::Pptx);

    let (status, body) = send(
        &router,
        with_jwt(Request::get(format!(
            "/{DECK_ID}/presentation/structure?slide=999"
        )))
        .body(Body::empty())
        .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("there is no slide 999"),
        "{body}"
    );
}

#[tokio::test]
async fn structure_refuses_slide_zero() {
    let (router, _, _, _) = deck_router(FileType::Pptx);

    let status = send_status(
        &router,
        with_jwt(Request::get(format!(
            "/{DECK_ID}/presentation/structure?slide=0"
        )))
        .body(Body::empty())
        .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn edit_returns_the_new_version_and_honours_an_expected_one() {
    let (router, deck, _, _) = deck_router(FileType::Pptx);
    let (slide, shape) = first_text_shape(DECK);
    let edit = |text: &str, expected: i64| {
        post_json(
            &format!("/{DECK_ID}/presentation/edits"),
            json!({
                "operations": [{ "op": "setText", "slide": slide, "shape": shape, "text": text }],
                "expectedVersion": expected,
            }),
        )
    };

    let (status, body) = send(&router, edit("First", 1)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["version"], 2);
    assert_eq!(body["documentId"], DECK_ID);

    let (status, body) = send(&router, edit("Planned on version 1", 1)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("changed since version 1 (now 2)"),
        "{body}"
    );
    assert_eq!(deck.versions.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn an_operation_the_deck_rejects_saves_nothing() {
    let (router, deck, _, _) = deck_router(FileType::Pptx);

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/edits"),
            json!({ "operations": [
                { "op": "setText", "slide": 999_999, "shape": 2, "text": "Nowhere" }
            ] }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .ends_with("(no changes were saved)"),
        "{body}"
    );
    assert_eq!(deck.versions.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn edit_without_edit_access_saves_nothing() {
    let (router, deck, _, access) = deck_router(FileType::Pptx);
    access.deny_document_access();
    let (slide, shape) = first_text_shape(DECK);

    let status = send_status(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/edits"),
            json!({ "operations": [
                { "op": "setText", "slide": slide, "shape": shape, "text": "Denied" }
            ] }),
        ),
    )
    .await;

    assert!(status.is_client_error(), "{status}");
    assert_eq!(deck.versions.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn copy_creates_the_edited_deck_in_the_project_and_leaves_the_original() {
    let (router, deck, documents, access) = deck_router(FileType::Pptx);
    let (url, uploaded) = super::upload_file::object_storage().await;
    *documents.upload_url.lock().unwrap() = Some(url);
    let (slide, shape) = first_text_shape(DECK);

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/copy"),
            json!({
                "name": "Results (French).pptx",
                "projectId": PROJECT_ID,
                "operations": [
                    { "op": "setText", "slide": slide, "shape": shape, "text": "Résultats trimestriels" }
                ]
            }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["documentId"], "created-document");
    assert_eq!(
        *documents.created_documents.lock().unwrap(),
        [CreatedDocumentCall {
            document_name: "Results (French)".to_string(),
            file_type: Some(FileType::Pptx),
            project_id: Some(PROJECT_ID),
        }]
    );
    let uploaded = uploaded.lock().unwrap();
    assert_eq!(uploaded.len(), 1);
    assert!(
        texts(&uploaded[0])
            .iter()
            .any(|text| text == "Résultats trimestriels")
    );
    assert_eq!(deck.versions.lock().unwrap().len(), 1, "original unchanged");
    assert_eq!(
        access
            .document_access_calls()
            .iter()
            .map(|call| (call.entity_id.clone(), call.entity_type))
            .collect::<Vec<_>>(),
        [
            (DECK_ID.to_string(), EntityType::Document),
            (PROJECT_ID.to_string(), EntityType::Project),
        ]
    );
}

#[tokio::test]
async fn copy_into_a_project_without_edit_access_creates_nothing() {
    let (router, _, documents, access) = deck_router(FileType::Pptx);
    access.deny_access_to(EntityType::Project);

    let status = send_status(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/copy"),
            json!({ "name": "Copy", "projectId": PROJECT_ID }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(documents.created_documents.lock().unwrap().is_empty());
}

/// Every property name anywhere in a JSON schema document.
fn property_names(schema: &Value, names: &mut std::collections::BTreeSet<String>) {
    match schema {
        Value::Object(object) => {
            if let Some(Value::Object(properties)) = object.get("properties") {
                names.extend(properties.keys().cloned());
            }
            for value in object.values() {
                property_names(value, names);
            }
        }
        Value::Array(items) => {
            for item in items {
                property_names(item, names);
            }
        }
        _ => {}
    }
}

/// The OpenAPI schema clients are generated from names the fields serde
/// reads, as the tools' JSON Schema does.
fn assert_openapi_matches_json_schema<T: utoipa::ToSchema + schemars::JsonSchema>() {
    let mut openapi = vec![("root".to_string(), T::schema())];
    T::schemas(&mut openapi);
    let mut openapi_names = std::collections::BTreeSet::new();
    property_names(&serde_json::to_value(&openapi).unwrap(), &mut openapi_names);

    let mut json_schema_names = std::collections::BTreeSet::new();
    property_names(
        &serde_json::to_value(schemars::schema_for!(T)).unwrap(),
        &mut json_schema_names,
    );

    assert_eq!(openapi_names, json_schema_names);
}

#[test]
fn edit_operations_name_the_same_fields_in_both_schemas() {
    assert_openapi_matches_json_schema::<pptx_engine::EditOp>();
    assert_openapi_matches_json_schema::<documents_core::word_document::WordDocumentOperation>();
}

fn put_deck(path: &str, bytes: &[u8]) -> Request<Body> {
    with_jwt(Request::put(path).header(
        "content-type",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ))
    .body(Body::from(bytes.to_vec()))
    .unwrap()
}

#[tokio::test]
async fn save_stores_a_deck_based_on_the_latest_version() {
    let (router, deck, _, _) = deck_router(FileType::Pptx);

    let (status, body) = send(
        &router,
        put_deck(
            &format!("/{DECK_ID}/presentation/file?expectedVersion=1"),
            DECK,
        ),
    )
    .await;

    assert_eq!((status, body), (StatusCode::OK, json!({ "version": 2 })));
    assert_eq!(deck.versions.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn save_refuses_a_deck_based_on_an_older_version() {
    let (router, deck, _, _) = deck_router(FileType::Pptx);
    deck.versions.lock().unwrap().push(DECK.to_vec());

    let (status, body) = send(
        &router,
        put_deck(
            &format!("/{DECK_ID}/presentation/file?expectedVersion=1"),
            DECK,
        ),
    )
    .await;

    assert_eq!(
        (status, body),
        (StatusCode::CONFLICT, json!({ "latestVersion": 2 }))
    );
    assert_eq!(deck.versions.lock().unwrap().len(), 2, "nothing was stored");
}

#[tokio::test]
async fn save_refuses_documents_that_are_not_decks() {
    let (router, deck, _, _) = deck_router(FileType::Pdf);

    let (status, _) = send(
        &router,
        put_deck(
            &format!("/{DECK_ID}/presentation/file?expectedVersion=1"),
            DECK,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(deck.versions.lock().unwrap().len(), 1);
}

/// A deck router whose renders are kept in memory.
fn render_router() -> (
    Router,
    Arc<documents_core::rendered_images::fake::FakeRenderedImages>,
    FakeEntityAccessService,
) {
    let (mut state, documents, access, _) = test_state(NonUserOwners::Disabled);
    *documents.file_type.lock().unwrap() = Some(FileType::Pptx);
    *documents.document_owner.lock().unwrap() =
        Some(Owner::from_principal_str("macro|file-owner@example.com").unwrap());
    let images = Arc::new(documents_core::rendered_images::fake::FakeRenderedImages::default());
    state.presentations = Arc::new(
        PresentationService::new(Arc::new(MemoryDeck {
            versions: Mutex::new(vec![DECK.to_vec()]),
        }))
        .with_images(images.clone()),
    );
    (router_for(state), images, access)
}

#[tokio::test]
async fn render_stores_the_images_as_the_callers_files_and_returns_no_pixels() {
    let (router, images, _) = render_router();

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/render"),
            json!({ "slides": [1] }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let saved = images.saved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].owner, JWT_USER_ID);
    assert_eq!(
        saved[0].name,
        format!("presentation-{DECK_ID}-slides-1.png")
    );
    assert_eq!(
        body,
        json!({
            "slideCount": body["slideCount"],
            "images": [{
                "fileId": "file-0",
                "slides": [1],
                "width": 1568,
                "height": body["images"][0]["height"],
            }],
            "omitted": [],
        })
    );
    assert!(body.get("transientModelMedia").is_none());
}

#[tokio::test]
async fn render_refuses_a_slide_outside_the_deck() {
    let (router, _, _) = render_router();

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/render"),
            json!({ "slides": [999] }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, body) = send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/render"),
            json!({ "slides": [0] }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[tokio::test]
async fn a_stored_render_is_served_with_view_access() {
    let (router, images, _) = render_router();
    send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/render"),
            json!({ "slides": [1] }),
        ),
    )
    .await;

    let response = router
        .clone()
        .oneshot(
            with_jwt(Request::get(format!(
                "/{DECK_ID}/presentation/renders/file-0"
            )))
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-type"], "image/png");
    assert_eq!(response.headers()["x-content-type-options"], "nosniff");
    assert_eq!(response.headers()["cache-control"], "private, no-store");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(bytes.as_ref(), images.saved()[0].png.as_slice());
}

#[tokio::test]
async fn a_render_is_not_served_without_view_access() {
    let (router, _, access) = render_router();
    send(
        &router,
        post_json(
            &format!("/{DECK_ID}/presentation/render"),
            json!({ "slides": [1] }),
        ),
    )
    .await;
    access.deny_document_access();

    let status = send_status(
        &router,
        with_jwt(Request::get(format!(
            "/{DECK_ID}/presentation/renders/file-0"
        )))
        .body(Body::empty())
        .unwrap(),
    )
    .await;

    assert!(status.is_client_error(), "{status}");
}

#[tokio::test]
async fn an_unknown_render_is_not_found() {
    let (router, _, _) = render_router();

    let status = send_status(
        &router,
        with_jwt(Request::get(format!(
            "/{DECK_ID}/presentation/renders/file-7"
        )))
        .body(Body::empty())
        .unwrap(),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn create_presentation_stores_a_blank_deck_in_the_project() {
    let (router, _, documents, _) = deck_router(FileType::Pptx);
    let (url, uploaded) = super::upload_file::object_storage().await;
    *documents.upload_url.lock().unwrap() = Some(url);

    let (status, body) = send(
        &router,
        post_json(
            "/create_presentation",
            json!({ "documentName": "Quarterly review.pptx", "projectId": PROJECT_ID }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, json!({ "documentId": "created-document" }));
    assert_eq!(
        *documents.created_documents.lock().unwrap(),
        [CreatedDocumentCall {
            document_name: "Quarterly review".to_string(),
            file_type: Some(FileType::Pptx),
            project_id: Some(PROJECT_ID),
        }]
    );
    let uploaded = uploaded.lock().unwrap();
    assert_eq!(
        uploaded.as_slice(),
        [documents_core::presentation::blank_deck().unwrap()]
    );
}

#[tokio::test]
async fn create_presentation_refuses_an_empty_name() {
    let (router, _, documents, _) = deck_router(FileType::Pptx);

    let status = send_status(
        &router,
        post_json("/create_presentation", json!({ "documentName": " .pptx" })),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(documents.created_documents.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_presentation_in_a_project_without_edit_access_creates_nothing() {
    let (router, _, documents, access) = deck_router(FileType::Pptx);
    access.deny_document_access();

    let status = send_status(
        &router,
        post_json(
            "/create_presentation",
            json!({ "documentName": "Deck", "projectId": PROJECT_ID }),
        ),
    )
    .await;

    assert!(status.is_client_error(), "{status}");
    assert!(documents.created_documents.lock().unwrap().is_empty());
}
