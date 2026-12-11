//! HTTP + real PostgreSQL contract checks; only identity and external calendar are controlled.
use super::*;
use calendar_scheduling_outbound::postgres::PostgresRepository;
use chrono::{DateTime, Duration, Utc};
use model_user::UserContext;
use rootcause::Report;
use std::sync::atomic::{AtomicBool, Ordering};
use {
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
};

/// CI clones every test database from a `template1` that already holds the macrodb
/// schema (`just setup_test_template`). These tests build their own schema, so they
/// start from an empty `public` schema.
const EMPTY_PUBLIC_SCHEMA: &str = "DROP SCHEMA public CASCADE; CREATE SCHEMA public;";

mod hang_up;

/// The scheduling tables, and the host user and team tables they reference.
async fn scheduling_schema(pool: &sqlx::PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(pool)
        .await
        .unwrap();
    sqlx::raw_sql("CREATE TABLE \"User\" (id text PRIMARY KEY); CREATE TABLE team (id uuid PRIMARY KEY); INSERT INTO \"User\" VALUES ('macro|host@example.test');").execute(pool).await.unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../../macro_db/macro_db_client/migrations/20260918164303_calendar_scheduling.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
    sqlx::raw_sql(include_str!(
        "../../../../../macro_db/macro_db_client/migrations/20260918175703_scheduling_recovery.sql"
    ))
    .execute(pool)
    .await
    .unwrap();
}

#[derive(Clone)]
struct Identity;
impl MacroAuthorizationService for Identity {
    async fn authorize(&self, jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        if !matches!(jwt, "host" | "member" | "stranger") {
            return Err(Report::new(MacroAuthorizationError::InvalidCredentials));
        }
        Ok(UserContext {
            user_id: format!("macro|{jwt}@example.test"),
            fusion_user_id: jwt.into(),
            ..Default::default()
        })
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
        _: &str,
        _: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        Err(Report::new(MacroAuthorizationError::InvalidCredentials))
    }
}
struct People;
impl Directory for People {
    async fn user_teams(&self, _: &str) -> Result<Vec<Uuid>, Error> {
        Ok(vec![])
    }
    async fn members(&self, _: Uuid) -> Result<Vec<TeamMember>, Error> {
        Ok(vec![
            TeamMember {
                user_id: "macro|host@example.test".into(),
                admin: true,
            },
            TeamMember {
                user_id: "macro|member@example.test".into(),
                admin: false,
            },
        ])
    }
    async fn user_name(&self, _: &str) -> Result<Option<String>, Error> {
        Ok(Some("Host Person".into()))
    }
    async fn team_name(&self, _: Uuid) -> Result<Option<String>, Error> {
        Ok(Some("Host Team".into()))
    }
}
struct Calendar(AtomicBool);
impl Calendars for Calendar {
    async fn creation_calendar(&self, _: &str, _: Option<Uuid>) -> Result<Uuid, Error> {
        Ok(Uuid::nil())
    }
    async fn busy(
        &self,
        _: &[String],
        _: DateTime<Utc>,
        _: DateTime<Utc>,
        _: Option<Uuid>,
        _: Option<Uuid>,
    ) -> Result<Vec<BusyRange>, Error> {
        Ok(vec![])
    }
    async fn create(&self, r: &BookingRecord, _: &EventType) -> Result<(Uuid, String), Error> {
        if self.0.swap(false, Ordering::SeqCst) {
            return Err(Error::CalendarUnavailable);
        }
        Ok((r.booking.id, "Test location".into()))
    }
    async fn cancel(&self, _: &BookingRecord) -> Result<(), Error> {
        Ok(())
    }
    async fn reschedule(&self, _: &BookingRecord) -> Result<(), Error> {
        Ok(())
    }
}
impl BookingAccounts for Calendar {
    async fn booking_accounts(
        &self,
        _: &str,
    ) -> Result<Vec<calendar_scheduling_core::booking_link_models::BookingAccount>, Error> {
        // The host's connected calendar: a personal page starts only with one.
        Ok(vec![
            calendar_scheduling_core::booking_link_models::BookingAccount {
                email_link_id: Uuid::from_u128(1),
                email_address: "host@example.test".into(),
                video_meetings: false,
            },
        ])
    }
}

#[sqlx::test(migrations = false)]
async fn http_booking_receipt_recovery_reschedule_cancel_and_team_auth(pool: sqlx::PgPool) {
    scheduling_schema(&pool).await;
    let service = Arc::new(Service::new(
        PostgresRepository::new(pool.clone()),
        Calendar(AtomicBool::new(true)),
        People,
    ));
    let app: Router = router(RouterState::new(
        service.clone(),
        MacroAuthorizationState::new(Arc::new(Identity)),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::new();
    assert_eq!(
        client
            .get(format!("{base}/settings"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let response: serde_json::Value = client
        .get(format!("{base}/settings"))
        .bearer_auth("host")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id: Uuid = serde_json::from_value(response["profile"]["id"].clone()).unwrap();
    let schedule = Uuid::now_v7();
    let event = Uuid::now_v7();
    let profile = serde_json::json!({
        "id":id,"name":"Integration host","description":"","revision":0,"defaultScheduleId":schedule,
        "schedules":[{"id":schedule,"name":"Work","timeZone":"UTC","overrides":[],"weekly":(0..7).map(|day| serde_json::json!({"day":day,"windows":[{"start":"09:00","end":"17:00"}]})).collect::<Vec<_>>() }],
        "eventTypes":[{"id":event,"title":"Integration meeting","slug":"meeting","description":"","durationMinutes":30,"location":"","googleMeet":false,"enabled":true,"scheduleId":schedule,"mode":"individual","hosts":["macro|host@example.test"],"beforeMinutes":0,"afterMinutes":0,"noticeMinutes":0,"horizonDays":30,"intervalMinutes":30,"dailyLimit":null,"requiresConfirmation":false,"questions":[]}]
    });
    let saved = client
        .put(format!("{base}/settings"))
        .bearer_auth("host")
        .json(&profile)
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 200);
    assert_eq!(
        client
            .put(format!("{base}/settings"))
            .bearer_auth("stranger")
            .json(&profile)
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    let day = (Utc::now() + Duration::days(2)).date_naive();
    let today = Utc::now().date_naive();
    let days: serde_json::Value = client
        .get(format!(
            "{base}/public/{id}/{event}/days?from={today}&to={}&timeZone=UTC",
            today + Duration::days(41)
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        days["days"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(day.to_string()))
    );
    assert!(
        !days["days"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!((today + Duration::days(31)).to_string())),
        "a day past the 30-day horizon has no times"
    );
    assert_eq!(
        days["bookableThrough"],
        serde_json::json!((today + Duration::days(30)).to_string())
    );
    let used = sqlx::query_scalar!(
        "SELECT used FROM scheduling_public_budget WHERE profile_id = $1 AND kind = 'availability'",
        id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(used, 1, "six weeks of days spend one availability unit");
    assert_eq!(
        client
            .get(format!(
                "{base}/public/{id}/{event}/days?from={today}&to={}&timeZone=UTC",
                today + Duration::days(42)
            ))
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let slots: serde_json::Value = client
        .get(format!(
            "{base}/public/{id}/{event}/slots?date={day}&time_zone=UTC"
        ))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let start = slots["slots"][0]["startsAt"].as_str().unwrap();
    let request = serde_json::json!({"startsAt":start,"name":"Test Guest","email":"guest@example.test","timeZone":"UTC","answers":{},"requestId":Uuid::now_v7(),"language":"de"});
    let booked = client
        .post(format!("{base}/public/{id}/{event}/book"))
        .json(&request)
        .send()
        .await
        .unwrap();
    assert_eq!(
        booked.status(),
        200,
        "durable reservations return their receipt even on provider failure"
    );
    assert_eq!(booked.headers()["cache-control"], "private, no-store");
    let receipt: serde_json::Value = booked.json().await.unwrap();
    assert_eq!(receipt["booking"]["status"], "failed");
    // A host identity carries their sign-in address, which the booker never sees.
    assert_eq!(receipt["booking"]["hosts"], serde_json::json!([]));
    let booking = Uuid::parse_str(receipt["booking"]["id"].as_str().unwrap()).unwrap();
    let token = receipt["token"].as_str().unwrap();
    assert_eq!(
        client
            .get(format!("{base}/public/bookings/{booking}"))
            .bearer_auth(Uuid::new_v4())
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let retry: serde_json::Value = client
        .post(format!("{base}/public/{id}/{event}/book"))
        .json(&request)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(retry["booking"]["id"], receipt["booking"]["id"]);
    sqlx::query!(
        "UPDATE scheduling_booking SET recovery_at = now() - interval '1 second' WHERE id = $1",
        booking
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(service.recover_once().await.unwrap());
    let confirmed: serde_json::Value = client
        .get(format!("{base}/public/bookings/{booking}"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(confirmed["booking"]["status"], "confirmed");
    assert_eq!(confirmed["booking"]["hosts"], serde_json::json!([]));
    let listed: serde_json::Value = client
        .get(format!("{base}/bookings"))
        .bearer_auth("host")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        listed["bookings"][0]["hosts"],
        serde_json::json!(["macro|host@example.test"]),
        "the host's own views keep the hosts"
    );
    let next = slots["slots"][2]["startsAt"].as_str().unwrap();
    let moved: serde_json::Value = client
        .post(format!("{base}/public/bookings/{booking}/reschedule"))
        .json(&serde_json::json!({"token":token,"startsAt":next,"language":"tlh"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(moved["booking"]["rescheduleCount"], 1);
    assert_eq!(
        service
            .receipt(booking, Uuid::parse_str(token).unwrap())
            .await
            .unwrap()
            .language,
        Some(model_user::Language::German),
        "a page language the server doesn't know keeps the one the guest booked in"
    );
    assert_eq!(moved["booking"]["hosts"], serde_json::json!([]));
    let cancelled: serde_json::Value = client
        .post(format!("{base}/public/bookings/{booking}/cancel"))
        .json(&serde_json::json!({"token":token}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(cancelled["booking"]["status"], "cancelled");
    assert_eq!(cancelled["booking"]["hosts"], serde_json::json!([]));
    let team = Uuid::now_v7();
    assert_eq!(
        client
            .get(format!("{base}/settings?teamId={team}"))
            .bearer_auth("stranger")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    assert_eq!(
        client
            .get(format!("{base}/settings?teamId={team}"))
            .bearer_auth("member")
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    task.abort();
}

#[sqlx::test(migrations = false)]
async fn http_booking_links_require_confirmation_and_revision(pool: sqlx::PgPool) {
    scheduling_schema(&pool).await;
    let app: Router = router(RouterState::new(
        Arc::new(Service::new(
            PostgresRepository::new(pool.clone()),
            Calendar(AtomicBool::new(false)),
            People,
        )),
        MacroAuthorizationState::new(Arc::new(Identity)),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let task = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let client = reqwest::Client::new();
    let draft = serde_json::json!({
        "event": {"title":"Intro","slug":"intro","description":"","durationMinutes":30,"location":"Office","googleMeet":false,"enabled":true,"mode":"individual","hosts":["macro|host@example.test"],"beforeMinutes":0,"afterMinutes":0,"noticeMinutes":60,"horizonDays":30,"intervalMinutes":30,"dailyLimit":null,"requiresConfirmation":false,"questions":[]},
        "schedule": {"name":"Working hours","timeZone":"UTC","weekly":(0..7).map(|day| serde_json::json!({"day":day,"windows":[{"start":"09:00","end":"17:00"}]})).collect::<Vec<_>>(),"overrides":[]}
    });

    let empty: serde_json::Value = client
        .get(format!("{base}/links"))
        .bearer_auth("host")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(empty["links"], serde_json::json!([]));
    assert_eq!(empty["userId"], "macro|host@example.test");

    let unconfirmed = client
        .post(format!("{base}/links"))
        .bearer_auth("host")
        .json(&serde_json::json!({"draft": draft, "userConfirmation": " \n"}))
        .send()
        .await
        .unwrap();
    assert_eq!(unconfirmed.status(), 400);

    let created = client
        .post(format!("{base}/links"))
        .bearer_auth("host")
        .json(&serde_json::json!({"draft": draft, "userConfirmation": "Yes, create it."}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), 200);
    let created: serde_json::Value = created.json().await.unwrap();
    assert_eq!(created["draft"], draft);
    let link = created["eventTypeId"].as_str().unwrap().to_owned();
    let revision = created["revision"].as_i64().unwrap();

    let listed: serde_json::Value = client
        .get(format!("{base}/links?query=intro"))
        .bearer_auth("host")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed["links"][0]["eventTypeId"], link.as_str());
    assert_eq!(listed["revision"], revision);

    let mut edited = draft.clone();
    edited["event"]["title"] = serde_json::json!("Intro call");
    let saved = client
        .put(format!("{base}/links/{link}"))
        .bearer_auth("host")
        .json(&serde_json::json!({"expectedRevision": revision, "draft": edited, "userConfirmation": "Yes, rename it."}))
        .send()
        .await
        .unwrap();
    assert_eq!(saved.status(), 200);
    let saved: serde_json::Value = saved.json().await.unwrap();
    assert_eq!(saved["draft"]["event"]["title"], "Intro call");
    assert!(saved["revision"].as_i64().unwrap() > revision);

    let mut stale = draft.clone();
    stale["event"]["title"] = serde_json::json!("Stale title");
    assert_eq!(
        client
            .put(format!("{base}/links/{link}"))
            .bearer_auth("host")
            .json(&serde_json::json!({"expectedRevision": revision, "draft": stale, "userConfirmation": "Yes."}))
            .send()
            .await
            .unwrap()
            .status(),
        409
    );

    let team = Uuid::now_v7();
    assert_eq!(
        client
            .get(format!("{base}/links?teamId={team}"))
            .bearer_auth("stranger")
            .send()
            .await
            .unwrap()
            .status(),
        403
    );
    task.abort();
}
