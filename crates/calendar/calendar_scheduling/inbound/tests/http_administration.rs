//! Real HTTP adapter/router contract with in-memory scheduling persistence.
#![cfg(feature = "client")]

use calendar_scheduling_core::testing::*;
use calendar_scheduling_core::{
    administration::SchedulingAdministration, insights::InsightQuery, management::BookingChange,
    models::*,
};
use calendar_scheduling_inbound::router::{RouterState, router};
use calendar_scheduling_outbound::administration_client::SchedulingAdministrationClient;
use model_user::UserContext;
use rootcause::Report;
use std::sync::Arc;
use uuid::Uuid;
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::ports::MacroAuthorizationService,
    macro_authorization_inbound::MacroAuthorizationState,
};

#[derive(Clone)]
struct Identity;
impl MacroAuthorizationService for Identity {
    async fn authorize(&self, _: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        Report<MacroAuthorizationError>,
    > {
        self.authorize(jwt)
            .await
            .map(macro_authorization_core::models::ValidatedCredential::session)
    }
    async fn authorize_internal(
        &self,
        key: &str,
        claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if key != "test-key" {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(claims.user_id.map(|user_id| UserContext {
            user_id,
            ..Default::default()
        }))
    }
}

#[tokio::test]
async fn client_and_router_preserve_authority_and_all_management_workflows() {
    let user = "macro|host@example.com";
    let service = Arc::new(TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    ));
    let app = axum::Router::new().nest(
        "/calendar/scheduling",
        router(RouterState::new(
            service.clone(),
            MacroAuthorizationState::new(Arc::new(Identity)),
        )),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/calendar", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = SchedulingAdministrationClient::new(url.clone(), "test-key".into());
    let initial = client.settings(user, None).await.unwrap();
    assert_eq!(initial.revision, 0);
    let mut wanted = profile(None);
    wanted.id = initial.id;
    wanted.event_types[0].hosts = vec![user.into()];
    let saved = client.save(user, None, wanted.clone()).await.unwrap();
    assert_eq!(saved.revision, 1);
    assert!(matches!(
        client.save(user, None, wanted).await,
        Err(Error::Conflict)
    ));
    let record = service
        .book(saved.id, saved.event_types[0].id, request())
        .await
        .unwrap();
    let date = record.booking.starts_at.date_naive();
    let bookings = client
        .bookings_in_range(user, None, record.booking.starts_at, record.booking.ends_at)
        .await
        .unwrap();
    assert_eq!(bookings.len(), 1);
    let insights = client
        .booking_insights(
            user,
            None,
            InsightQuery {
                from: date,
                to: date,
                time_zone: chrono_tz::UTC,
                event_type_id: None,
                host_id: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(insights.current.counts.total, 1);
    assert_eq!(insights.current.counts.completed, 0);
    let id = record.booking.id;
    assert!(matches!(
        client
            .change_booking("macro|outsider@example.com", id, BookingChange::Cancel)
            .await,
        Err(Error::Forbidden)
    ));
    let slots = client.host_replacement_slots(user, id, date).await.unwrap();
    let next = slots
        .iter()
        .find(|s| s.starts_at != record.booking.starts_at)
        .unwrap();
    let moved = client
        .change_booking(
            user,
            id,
            BookingChange::Reschedule {
                starts_at: next.starts_at,
            },
        )
        .await
        .unwrap();
    assert_eq!(moved.reschedule_count, 1);
    let cancelled = client
        .change_booking(user, id, BookingChange::Cancel)
        .await
        .unwrap();
    assert_eq!(cancelled.status, BookingStatus::Cancelled);
    let unauthenticated = SchedulingAdministrationClient::new(url, "wrong-key".into());
    assert!(matches!(
        unauthenticated.settings(user, None).await,
        Err(Error::Forbidden)
    ));
    server.abort();
}

#[tokio::test]
async fn public_replacements_forward_time_zone_and_preserve_legacy_dates() {
    let service = Arc::new(TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    ));
    let p = service.save("admin", None, profile(None)).await.unwrap();
    let record = service
        .book(p.id, p.event_types[0].id, request())
        .await
        .unwrap();
    let app = router(RouterState::new(
        service,
        MacroAuthorizationState::new(Arc::new(Identity)),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://{}/public/bookings/{}/slots",
        listener.local_addr().unwrap(),
        record.booking.id
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::new();
    let date = record.booking.starts_at.date_naive();
    for (suffix, zone) in [
        ("&timeZone=Asia%2FTokyo", chrono_tz::Asia::Tokyo),
        (
            "&timeZone=America%2FLos_Angeles",
            chrono_tz::America::Los_Angeles,
        ),
        ("", chrono_tz::UTC),
    ] {
        let response = client
            .get(format!("{url}?date={date}{suffix}"))
            .bearer_auth(record.token)
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json::<serde_json::Value>()
            .await
            .unwrap();
        let slots: Vec<Slot> = serde_json::from_value(response["slots"].clone()).unwrap();
        assert!(!slots.is_empty());
        assert!(
            slots
                .iter()
                .all(|s| s.starts_at.with_timezone(&zone).date_naive() == date)
        );
    }
    let invalid = client
        .get(format!("{url}?date={date}&timeZone=not-a-zone"))
        .bearer_auth(record.token)
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), reqwest::StatusCode::BAD_REQUEST);
    let forbidden = client
        .get(format!("{url}?date={date}&timeZone=Asia%2FTokyo"))
        .bearer_auth(Uuid::new_v4())
        .send()
        .await
        .unwrap();
    assert_eq!(forbidden.status(), reqwest::StatusCode::NOT_FOUND);
    server.abort();
}
