use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{DateTime, TimeZone, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::{MAX_ATTEMPTS, PreviewPorts, PreviewService, STALE_AFTER};
use crate::domain::error::ArtifactError;
use crate::domain::models::VersionNumber;
use crate::domain::origins::ContentOrigins;
use crate::domain::preview::api::{PreviewRendering, PreviewsApi};
use crate::domain::preview::models::{DuePreview, PreviewSubject, RenderFailure, RenderRequest};
use crate::domain::preview::ports::{
    PreviewImages, PreviewRenderer, PreviewStore, PreviewSubjects,
};
use crate::domain::runtime_models::{CredentialScope, IssuedCredential};
use crate::domain::runtime_ports::CredentialIssuer;
use crate::domain::token::ContentTokens;

const ARTIFACT: &str = "5b2c8f4e-1f3a-4d6b-9a0e-7c1d2e3f4a5b";
const DATABASE: &str = "0190f5a0-0000-7000-8000-0000000000db";

/// The smallest bytes that pass for a WebP image.
fn webp() -> bytes::Bytes {
    let mut image = b"RIFF\0\0\0\0WEBPVP8 ".to_vec();
    image.extend_from_slice(&[0; 16]);
    bytes::Bytes::from(image)
}

fn ava() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|ava@example.com".to_owned()).unwrap()
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 1, 12, 0, 0).unwrap()
}

#[derive(Default)]
struct Store {
    due: Mutex<Vec<DuePreview>>,
    stale_requests: Mutex<Vec<DateTime<Utc>>>,
    rendered: Mutex<Vec<VersionNumber>>,
    gave_up: Mutex<usize>,
    version: Mutex<Option<VersionNumber>>,
}

impl PreviewStore for Store {
    async fn request(
        &self,
        _document_id: &str,
        _due_at: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        Ok(())
    }

    async fn request_if_stale(
        &self,
        _document_id: &str,
        _now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> Result<bool, ArtifactError> {
        self.stale_requests.lock().unwrap().push(stale_before);
        Ok(true)
    }

    async fn claim_due(
        &self,
        _now: DateTime<Utc>,
        _lease_until: DateTime<Utc>,
        _limit: i64,
    ) -> Result<Vec<DuePreview>, ArtifactError> {
        Ok(std::mem::take(&mut *self.due.lock().unwrap()))
    }

    async fn rendered(
        &self,
        _due: &DuePreview,
        version: VersionNumber,
        _now: DateTime<Utc>,
    ) -> Result<(), ArtifactError> {
        self.rendered.lock().unwrap().push(version);
        *self.version.lock().unwrap() = Some(version);
        Ok(())
    }

    async fn gave_up(&self, _due: &DuePreview, _now: DateTime<Utc>) -> Result<(), ArtifactError> {
        *self.gave_up.lock().unwrap() += 1;
        Ok(())
    }

    async fn preview_version(
        &self,
        _document_id: &str,
    ) -> Result<Option<VersionNumber>, ArtifactError> {
        Ok(*self.version.lock().unwrap())
    }
}

#[derive(Default)]
struct Images(Mutex<HashMap<VersionNumber, bytes::Bytes>>);

impl PreviewImages for Images {
    async fn put_preview(
        &self,
        _document_id: &str,
        version: VersionNumber,
        bytes: bytes::Bytes,
    ) -> Result<(), ArtifactError> {
        self.0.lock().unwrap().insert(version, bytes);
        Ok(())
    }

    async fn get_preview(
        &self,
        _document_id: &str,
        version: VersionNumber,
    ) -> Result<bytes::Bytes, ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .get(&version)
            .cloned()
            .ok_or(ArtifactError::NotFound)
    }
}

struct Renderer {
    answer: Result<bytes::Bytes, RenderFailure>,
    requests: Mutex<Vec<RenderRequest>>,
}

impl Renderer {
    fn answering(answer: Result<bytes::Bytes, RenderFailure>) -> Self {
        Self {
            answer,
            requests: Mutex::new(Vec::new()),
        }
    }
}

impl PreviewRenderer for Renderer {
    async fn render(&self, request: &RenderRequest) -> Result<bytes::Bytes, RenderFailure> {
        self.requests.lock().unwrap().push(request.clone());
        self.answer.clone()
    }
}

struct Subjects(Option<PreviewSubject>);

impl PreviewSubjects for Subjects {
    async fn subject(&self, _document_id: &str) -> Result<Option<PreviewSubject>, ArtifactError> {
        Ok(self.0.clone())
    }
}

#[derive(Default)]
struct Issuer(Mutex<Vec<(String, CredentialScope)>>);

impl CredentialIssuer for Issuer {
    async fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        _artifact_id: uuid::Uuid,
        scope: CredentialScope,
        _lifetime: Duration,
    ) -> Result<IssuedCredential, ArtifactError> {
        self.0
            .lock()
            .unwrap()
            .push((user.as_ref().to_owned(), scope));
        Ok(IssuedCredential {
            token: "signed".to_owned(),
            expires_at: now(),
        })
    }
}

type Service = PreviewService<Store, Images, Renderer, Subjects, Issuer>;

fn service(subject: Option<PreviewSubject>, renderer: Renderer) -> Service {
    PreviewService::new(
        PreviewPorts {
            store: Store::default(),
            images: Images::default(),
            renderer,
            subjects: Subjects(subject),
            credentials: Issuer::default(),
        },
        ContentTokens::new(b"secret".to_vec()),
        ContentOrigins::new(
            "https",
            "artifacts.test",
            vec!["https://app.test".to_owned()],
        ),
    )
}

fn owned_by_ava(version: VersionNumber) -> Option<PreviewSubject> {
    Some(PreviewSubject {
        owner: Some(ava()),
        version,
    })
}

fn due(attempts: u8) -> DuePreview {
    DuePreview {
        document_id: ARTIFACT.to_owned(),
        lease_until: now(),
        attempts,
        own_database_id: Some(uuid::Uuid::parse_str(DATABASE).unwrap()),
    }
}

#[tokio::test]
async fn renders_the_current_version_as_its_owner_held_to_reads() {
    let service = service(owned_by_ava(3), Renderer::answering(Ok(webp())));
    service.ports.store.due.lock().unwrap().push(due(1));

    assert_eq!(service.render_due(now(), 10).await.unwrap(), 1);

    let requests = service.ports.renderer.requests.lock().unwrap();
    let request = &requests[0];
    assert_eq!(request.version, 3);
    assert_eq!(request.credential.as_deref(), Some("signed"));
    assert_eq!(
        request.own_database_id.map(|id| id.to_string()).as_deref(),
        Some(DATABASE)
    );
    assert!(
        request
            .frame_url
            .starts_with(&format!("https://frame.artifacts.test/{ARTIFACT}?v=3#"))
    );
    assert_eq!(
        *service.ports.credentials.0.lock().unwrap(),
        vec![("macro|ava@example.com".to_owned(), CredentialScope::View)]
    );
    assert_eq!(*service.ports.store.rendered.lock().unwrap(), vec![3]);
    assert_eq!(
        service.preview(ARTIFACT, now()).await.unwrap().bytes,
        webp()
    );
}

#[tokio::test]
async fn an_artifact_no_person_owns_renders_with_no_credential() {
    let subject = Some(PreviewSubject {
        owner: None,
        version: 1,
    });
    let service = service(subject, Renderer::answering(Ok(webp())));
    service.ports.store.due.lock().unwrap().push(due(1));

    service.render_due(now(), 10).await.unwrap();

    let requests = service.ports.renderer.requests.lock().unwrap();
    assert_eq!(requests[0].credential, None);
    assert!(service.ports.credentials.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn stores_nothing_that_is_not_a_preview_and_retries_until_the_last_attempt() {
    let not_an_image = bytes::Bytes::from_static(b"<html>");
    let service = service(owned_by_ava(2), Renderer::answering(Ok(not_an_image)));
    service.ports.store.due.lock().unwrap().push(due(1));
    service.render_due(now(), 10).await.unwrap();
    assert!(service.ports.images.0.lock().unwrap().is_empty());
    assert_eq!(*service.ports.store.gave_up.lock().unwrap(), 0);

    service
        .ports
        .store
        .due
        .lock()
        .unwrap()
        .push(due(MAX_ATTEMPTS));
    service.render_due(now(), 10).await.unwrap();
    assert_eq!(*service.ports.store.gave_up.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_render_that_died_on_its_last_attempt_is_given_up() {
    let service = service(owned_by_ava(2), Renderer::answering(Ok(webp())));
    service
        .ports
        .store
        .due
        .lock()
        .unwrap()
        .push(due(MAX_ATTEMPTS + 1));
    service.render_due(now(), 10).await.unwrap();
    assert!(service.ports.renderer.requests.lock().unwrap().is_empty());
    assert_eq!(*service.ports.store.gave_up.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_page_that_never_gets_ready_stores_nothing() {
    let service = service(
        owned_by_ava(2),
        Renderer::answering(Err(RenderFailure::PageNotReady)),
    );
    service.ports.store.due.lock().unwrap().push(due(1));
    service.render_due(now(), 10).await.unwrap();
    assert!(service.ports.store.rendered.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_artifact_gone_or_in_the_trash_is_not_rendered() {
    let service = service(None, Renderer::answering(Ok(webp())));
    service.ports.store.due.lock().unwrap().push(due(1));
    service.render_due(now(), 10).await.unwrap();
    assert!(service.ports.renderer.requests.lock().unwrap().is_empty());
    assert_eq!(*service.ports.store.gave_up.lock().unwrap(), 1);
}

#[tokio::test]
async fn reading_a_preview_asks_again_once_a_day_has_passed() {
    let service = service(owned_by_ava(1), Renderer::answering(Ok(webp())));
    assert!(matches!(
        service.preview(ARTIFACT, now()).await,
        Err(ArtifactError::NotFound)
    ));
    let stale_before = now() - chrono::Duration::from_std(STALE_AFTER).unwrap();
    assert_eq!(
        *service.ports.store.stale_requests.lock().unwrap(),
        vec![stale_before]
    );
}
