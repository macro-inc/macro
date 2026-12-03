use std::sync::Mutex;

use axum::{body::Body, http::Request};
use chrono_tz::Tz;
use http_body_util::BodyExt;
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
    macro_authorization_core::ports::MacroAuthorizationService,
};

use super::*;
use calendar_events_core::time_zone::{ResolvedTimeZone, TimeZoneSource};

const REQUESTER: &str = "macro|requester@example.com";
const VALID_JWT: &str = "valid";

#[derive(Clone)]
struct FakeAuthorizationService;

impl MacroAuthorizationService for FakeAuthorizationService {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if jwt != VALID_JWT {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(UserContext {
            user_id: REQUESTER.to_string(),
            fusion_user_id: "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb".to_string(),
            permissions: None,
            organization_id: None,
        })
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        self.authorize(jwt).await.map(ValidatedCredential::session)
    }

    async fn authorize_internal(
        &self,
        _provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}

/// Settings held in memory, with every change it was asked to store.
#[derive(Default)]
struct FakeService {
    changes: Mutex<Vec<(String, TimeZoneSettingsChange)>>,
}

impl CalendarTimeZoneService for FakeService {
    async fn time_zone_settings(&self, _: &str) -> Result<TimeZoneSettings, Report> {
        Ok(TimeZoneSettings {
            time_zone: Some(ResolvedTimeZone {
                time_zone: Tz::America__New_York,
                source: TimeZoneSource::PrimaryCalendar,
            }),
            ask_to_update: true,
        })
    }

    async fn set_time_zone_settings(
        &self,
        requester_id: &str,
        change: TimeZoneSettingsChange,
    ) -> Result<TimeZoneSettings, Report> {
        self.changes
            .lock()
            .unwrap()
            .push((requester_id.to_owned(), change));
        let time_zone = match change.time_zone {
            TimeZoneUpdate::Set(time_zone) => Some(ResolvedTimeZone {
                time_zone,
                source: TimeZoneSource::Setting,
            }),
            TimeZoneUpdate::Keep | TimeZoneUpdate::Clear => None,
        };
        Ok(TimeZoneSettings {
            time_zone,
            ask_to_update: change.ask_to_update.unwrap_or(true),
        })
    }
}

async fn send(
    service: Arc<FakeService>,
    request: Request<Body>,
) -> (StatusCode, serde_json::Value) {
    let router: Router = time_zone_router(CalendarTimeZoneRouterState::new(
        service,
        MacroAuthorizationState::new(Arc::new(FakeAuthorizationService)),
    ));
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn put(body: serde_json::Value) -> Request<Body> {
    Request::put("/time-zone")
        .header(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {VALID_JWT}"),
        )
        .header(axum::http::header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn reading_returns_the_resolved_zone_and_its_source() {
    let request = Request::get("/time-zone")
        .header(
            axum::http::header::AUTHORIZATION,
            format!("Bearer {VALID_JWT}"),
        )
        .body(Body::empty())
        .unwrap();

    let (status, body) = send(Arc::new(FakeService::default()), request).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({
            "timeZone": { "timeZone": "America/New_York", "source": "primaryCalendar" },
            "askToUpdate": true,
        })
    );
}

#[tokio::test]
async fn storing_a_zone_stores_it_for_the_caller() {
    let service = Arc::new(FakeService::default());

    let (status, body) = send(
        service.clone(),
        put(serde_json::json!({ "timeZone": "America/Edmonton" })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["timeZone"]["source"], "setting");
    assert_eq!(
        *service.changes.lock().unwrap(),
        vec![(
            REQUESTER.to_owned(),
            TimeZoneSettingsChange {
                time_zone: TimeZoneUpdate::Set(Tz::America__Edmonton),
                ask_to_update: None,
            },
        )]
    );
}

#[tokio::test]
async fn a_name_that_is_not_an_iana_zone_is_refused_unstored() {
    let service = Arc::new(FakeService::default());

    let (status, _) = send(
        service.clone(),
        put(serde_json::json!({ "timeZone": "Mountain Time" })),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(service.changes.lock().unwrap().is_empty());
}

#[tokio::test]
async fn turning_the_prompt_off_keeps_the_zone() {
    let service = Arc::new(FakeService::default());

    let (status, _) = send(
        service.clone(),
        put(serde_json::json!({ "askToUpdate": false })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        *service.changes.lock().unwrap(),
        vec![(
            REQUESTER.to_owned(),
            TimeZoneSettingsChange {
                time_zone: TimeZoneUpdate::Keep,
                ask_to_update: Some(false),
            },
        )]
    );
}

#[tokio::test]
async fn null_forgets_the_zone_so_the_calendar_answers_again() {
    let service = Arc::new(FakeService::default());

    let (status, _) = send(
        service.clone(),
        put(serde_json::json!({ "timeZone": null })),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        *service.changes.lock().unwrap(),
        vec![(
            REQUESTER.to_owned(),
            TimeZoneSettingsChange {
                time_zone: TimeZoneUpdate::Clear,
                ask_to_update: None,
            },
        )]
    );
}
