use super::*;

#[tokio::test]
async fn computers_not_sold_answers_service_unavailable() {
    let response = ComputersHttpError::from(ComputerError::Billing(BillingError::NotAvailable))
        .into_response();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        body["message"],
        "computers are not available in this environment"
    );
}

/// The web app shows a trial team why it cannot buy, so the error carries a
/// stable code beside its message.
#[tokio::test]
async fn a_trialing_team_gets_a_coded_forbidden() {
    let response =
        ComputersHttpError::from(ComputerError::Billing(BillingError::TeamOnTrial)).into_response();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "team_on_trial");
    assert_eq!(
        body["message"],
        "Computers are available on paid plans. Your team is on a trial."
    );
}

/// A purchase refused for lack of room carries a stable code the buy dialog
/// shows its own way.
#[tokio::test]
async fn no_room_is_a_coded_conflict() {
    let response = ComputersHttpError::from(ComputerError::SoldOut).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "no_room");
    assert!(body.get("size").is_none());
}

/// A declined card is shown inline, so it carries a stable code.
#[tokio::test]
async fn a_declined_charge_is_a_coded_payment_required() {
    let response = ComputersHttpError::from(ComputerError::Billing(BillingError::PaymentFailed))
        .into_response();
    assert_eq!(response.status(), StatusCode::PAYMENT_REQUIRED);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["code"], "payment_declined");
    assert!(body.get("size").is_none());
}

use axum::{
    body::Body,
    http::{Method, Request},
};
use entity_access::domain::models::{
    AccessError, AccessLevel, BotAccessScope, BotId, CallChannelInfo, EntityPermission, EntityType,
    TeamRole, UserTeamInfo,
};
use hosted_runtimes_core::fakes::TEAM;
use hosted_runtimes_core::rollout::ComputerRollout;
use hosted_runtimes_core::service::test::availability::{
    assert_no_http_work, detached_router_service,
};
use macro_authorization::{InternalIdentityClaims, MacroAuthorizationError, ValidatedCredential};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;

#[derive(Clone)]
struct Authorization;
impl MacroAuthorizationService for Authorization {
    async fn authorize(&self, _jwt: &str) -> Result<UserContext, Report<MacroAuthorizationError>> {
        Ok(UserContext {
            user_id: "macro|admin@example.com".to_owned(),
            fusion_user_id: Uuid::from_u128(1).to_string(),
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
        provided_key: &str,
        _claims: InternalIdentityClaims,
    ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
        if provided_key == "test-internal-key" {
            Ok(None)
        } else {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }
    }
}

/// The caller's role on the team.
#[derive(Clone)]
struct TeamAccess(TeamRole);
impl EntityAccessService for TeamAccess {
    async fn generate_entity_access_receipt<T: RequiredPermission>(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
        _user_org_id: Option<i64>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("unused access method")
    }

    async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
        &self,
        _bot_id: BotId,
        _scope: BotAccessScope,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<EntityAccessReceipt<T>, AccessError> {
        unimplemented!("unused access method")
    }

    async fn get_access_level(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Option<AccessLevel>, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn check_access(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn check_public_access(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
        _required_level: AccessLevel,
    ) -> Result<AccessLevel, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_entity_permission(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
        _user_org_id: Option<i64>,
    ) -> Result<EntityPermission, AccessError> {
        Err(AccessError::Unauthorized)
    }

    async fn get_crm_entity_permission_with_team(
        &self,
        _user_id: Option<&MacroUserId<Lowercase<'_>>>,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
        unimplemented!("unused access method")
    }

    async fn get_users_by_entity(
        &self,
        _entity_id: &str,
        _entity_type: EntityType,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        Ok(Vec::new())
    }

    async fn get_call_channel(
        &self,
        _call_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_call_channel_by_channel_id(
        &self,
        _channel_id: &Uuid,
    ) -> Result<Option<CallChannelInfo>, AccessError> {
        Ok(None)
    }

    async fn get_user_team(
        &self,
        _user_id: &MacroUserId<Lowercase<'_>>,
    ) -> Result<Option<UserTeamInfo>, AccessError> {
        Ok(Some(UserTeamInfo {
            team_id: TEAM,
            role: self.0,
        }))
    }
}

#[tokio::test]
async fn registered_routes_reject_detached_fleet_without_side_effects() {
    for comped in [false, true] {
        let (service, id) = detached_router_service(comped, enabled_rollout()).await;
        let state = ComputerRouterState {
            service: service.clone(),
            entity_access_service: Arc::new(TeamAccess(TeamRole::Admin)),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        };
        let router: Router = team_router(state);
        for (method, path, body) in [
            (
                Method::POST,
                "/team/computers".to_owned(),
                r#"{"purchaseKey":"buy-dialog-1"}"#.to_owned(),
            ),
            (
                Method::GET,
                "/team/computers/offer".to_owned(),
                String::new(),
            ),
            (
                Method::GET,
                "/team/computers/purchase-offer".to_owned(),
                String::new(),
            ),
            (
                Method::POST,
                format!("/team/computers/{id}/power"),
                r#"{"on":true}"#.to_owned(),
            ),
            (
                Method::POST,
                format!("/team/computers/{id}/retry"),
                String::new(),
            ),
            (
                Method::POST,
                format!("/team/computers/{id}/cancel"),
                String::new(),
            ),
            (
                Method::DELETE,
                format!("/team/computers/{id}/cancel"),
                String::new(),
            ),
            (
                Method::POST,
                format!("/team/computers/{id}/release"),
                r#"{"confirmName":"Build box"}"#.to_owned(),
            ),
        ] {
            let request = Request::builder()
                .method(method)
                .uri(&path)
                .header("content-type", "application/json")
                .header("authorization", "Bearer test-user");
            let response = router
                .clone()
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            let status = response.status();
            let body = axum::body::to_bytes(response.into_body(), 4096)
                .await
                .unwrap();
            assert_eq!(
                status,
                StatusCode::SERVICE_UNAVAILABLE,
                "{path}: {}",
                String::from_utf8_lossy(&body)
            );
            let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(
                body,
                serde_json::json!({"message": "computers are not available"})
            );
            assert_no_http_work(&service);
        }
    }
}

#[tokio::test]
async fn registered_routes_preserve_rollout_denials() {
    let (service, _) = detached_router_service(false, ComputerRollout::default()).await;
    let state = ComputerRouterState {
        service: service.clone(),
        entity_access_service: Arc::new(TeamAccess(TeamRole::Admin)),
        authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
    };
    let router: Router = team_router(state);
    for (method, path, body) in [
        (
            Method::POST,
            "/team/computers",
            r#"{"purchaseKey":"buy-dialog-1"}"#,
        ),
        (Method::GET, "/team/computers/offer", ""),
        (Method::GET, "/team/computers/purchase-offer", ""),
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(path)
                    .header("authorization", "Bearer test-user")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    assert_no_http_work(&service);
}

#[tokio::test]
async fn rollout_reports_the_callers_rollout_even_while_the_fleet_is_detached() {
    for (rolled_out, expected) in [(true, true), (false, false)] {
        let (service, _) = detached_router_service(
            false,
            if rolled_out {
                enabled_rollout()
            } else {
                ComputerRollout::default()
            },
        )
        .await;
        let router: Router = team_router(ComputerRouterState {
            service: service.clone(),
            entity_access_service: Arc::new(TeamAccess(TeamRole::Member)),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/team/computers/rollout")
                    .header("authorization", "Bearer test-user")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), 4096)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "enabled": expected })
        );
        assert_no_http_work(&service);
    }
}

#[tokio::test]
async fn listing_answers_with_the_teams_rows_while_the_fleet_is_detached() {
    // A team that never bought a computer, and one with a computer.
    let (with_computer, id) = detached_router_service(false, ComputerRollout::default()).await;
    let without = std::sync::Arc::new(
        hosted_runtimes_core::service::ComputerService::new(
            hosted_runtimes_core::fakes::FakeRepo::default(),
            hosted_runtimes_core::service::test::FakeBilling::default(),
            hosted_runtimes_core::fakes::FixedClock,
            hosted_runtimes_core::ports::StaticFleetAttachment(
                hosted_runtimes_core::models::FleetAttachment::Detached,
            ),
        )
        .with_comp_policy(
            hosted_runtimes_core::service::test::availability::RouterCompPolicy(false),
        ),
    );
    for (service, expected) in [(without, vec![]), (with_computer, vec![id.to_string()])] {
        let state = ComputerRouterState {
            service,
            entity_access_service: Arc::new(TeamAccess(TeamRole::Admin)),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        };
        let router: Router = team_router(state);
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/team/computers")
                    .header("authorization", "Bearer test-user")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), 65536)
                .await
                .unwrap(),
        )
        .unwrap();
        let ids: Vec<String> = body
            .as_array()
            .unwrap()
            .iter()
            .map(|computer| computer["id"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(ids, expected);
    }
}

/// The buy dialog's offers name the team's card, so only those who may buy
/// see them: a member is refused before any billing read.
#[tokio::test]
async fn the_purchase_offer_is_for_admins_only() {
    for (role, expected) in [
        (TeamRole::Admin, StatusCode::OK),
        (TeamRole::Member, StatusCode::UNAUTHORIZED),
    ] {
        let service = Arc::new(
            ComputerService::new(
                hosted_runtimes_core::fakes::FakeRepo {
                    sold_units: 9,
                    ..hosted_runtimes_core::fakes::FakeRepo::default()
                },
                hosted_runtimes_core::service::test::FakeBilling::default(),
                hosted_runtimes_core::fakes::FixedClock,
                hosted_runtimes_core::ports::StaticFleetAttachment(
                    hosted_runtimes_core::models::FleetAttachment::Attached,
                ),
            )
            .with_comp_policy(
                hosted_runtimes_core::service::test::availability::RouterCompPolicy(false),
            )
            .with_rollout(enabled_rollout()),
        );
        let router: Router = team_router(ComputerRouterState {
            service: service.clone(),
            entity_access_service: Arc::new(TeamAccess(role)),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::GET)
                    .uri("/team/computers/purchase-offer")
                    .header("authorization", "Bearer test-user")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{role:?}");
        let billed =
            !hosted_runtimes_core::service::test::availability::billing_calls(&service).is_empty();
        assert_eq!(billed, expected == StatusCode::OK, "{role:?}");
    }
}

/// Finishing setup is for the team's owner and admins, like Claude sign-in:
/// an admin who did not buy the computer may, and its buyer may not once only
/// a member.
#[tokio::test]
async fn finishing_setup_follows_the_team_admin_role_not_the_buyer() {
    for (role, buyer, expected) in [
        (
            TeamRole::Admin,
            "macro|someone-else@example.com",
            StatusCode::OK,
        ),
        // The admin-only extractor refuses as every admin route does.
        (
            TeamRole::Member,
            "macro|admin@example.com",
            StatusCode::UNAUTHORIZED,
        ),
    ] {
        let repo = hosted_runtimes_core::fakes::FakeRepo {
            sold_units: 9,
            ..hosted_runtimes_core::fakes::FakeRepo::default()
        };
        let id = hosted_runtimes_core::ids::ComputerId::new_from_uuid(Uuid::now_v7());
        repo.computers.lock().unwrap().insert(
            id,
            hosted_runtimes_core::models::Computer {
                created_by: macro_user_id::user_id::MacroUserIdStr::try_from(buyer.to_owned())
                    .unwrap(),
                ..hosted_runtimes_core::service::test::computer(
                    id,
                    hosted_runtimes_core::lifecycle::Phase::Running,
                    hosted_runtimes_core::lifecycle::Billing::Active {
                        subscription_item: hosted_runtimes_core::service::test::item("si_1"),
                    },
                )
            },
        );
        let service = Arc::new(
            ComputerService::new(
                repo,
                hosted_runtimes_core::service::test::FakeBilling::default(),
                hosted_runtimes_core::fakes::FixedClock,
                hosted_runtimes_core::ports::StaticFleetAttachment(
                    hosted_runtimes_core::models::FleetAttachment::Attached,
                ),
            )
            .with_comp_policy(
                hosted_runtimes_core::service::test::availability::RouterCompPolicy(false),
            ),
        );
        let router: Router = team_router(ComputerRouterState {
            service: service.clone(),
            entity_access_service: Arc::new(TeamAccess(role)),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        });
        let response = router
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri(format!("/team/computers/{id}/setup-complete"))
                    .header("authorization", "Bearer test-user")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{role:?}");
    }
}

/// Any team member reads the team's computers' usage: the latest reading in
/// words the web shows, and the day's points.
#[tokio::test]
async fn usage_answers_a_member_with_each_computers_latest_reading_and_day() {
    let repo = hosted_runtimes_core::fakes::FakeRepo::default();
    let id = ComputerId::new_from_uuid(Uuid::from_u128(1));
    repo.computers.lock().unwrap().insert(
        id,
        hosted_runtimes_core::service::test::computer(
            id,
            hosted_runtimes_core::lifecycle::Phase::Running,
            hosted_runtimes_core::lifecycle::Billing::Active {
                subscription_item: hosted_runtimes_core::service::test::item("si_1"),
            },
        ),
    );
    // A 4-vCPU computer that used one CPU for the minute up to 20 s ago.
    let now = hosted_runtimes_core::fakes::now();
    repo.usage.lock().unwrap().insert(
        id,
        vec![
            hosted_runtimes_core::usage::StoredSample {
                sampled_at: now - chrono::Duration::seconds(80),
                cpu_usage_microseconds: 0,
                memory_bytes: 1_000_000_000,
            },
            hosted_runtimes_core::usage::StoredSample {
                sampled_at: now - chrono::Duration::seconds(20),
                cpu_usage_microseconds: 60_000_000,
                memory_bytes: 2_000_000_000,
            },
        ],
    );
    let service = Arc::new(hosted_runtimes_core::service::ComputerService::new(
        repo,
        hosted_runtimes_core::service::test::FakeBilling::default(),
        hosted_runtimes_core::fakes::FixedClock,
        hosted_runtimes_core::ports::StaticFleetAttachment(
            hosted_runtimes_core::models::FleetAttachment::Detached,
        ),
    ));
    let router: Router = team_router(ComputerRouterState {
        service,
        entity_access_service: Arc::new(TeamAccess(TeamRole::Member)),
        authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
    });

    let response = router
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/team/computers/usage")
                .header("authorization", "Bearer test-user")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), 65536)
            .await
            .unwrap(),
    )
    .unwrap();
    // The first reading has memory only; the second measures the CPU. Both
    // fall in the last 15-minute step: its average CPU and highest memory.
    let latest = serde_json::json!({ "cpuPercent": 25.0, "memoryBytes": 2_000_000_000_u64 });
    assert_eq!(body[0]["computerId"], id.to_string());
    assert_eq!(body[0]["latest"], latest);
    assert_eq!(body[0]["points"].as_array().unwrap().len(), 96);
    assert_eq!(body[0]["points"][95], latest);
    assert_eq!(body[0]["points"][94], serde_json::Value::Null);
}

fn enabled_rollout() -> ComputerRollout {
    let mut flags = feature_flags::outbound::fake::FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
        Ok(feature_flags::FlagSnapshot::new([(
            hosted_runtimes_core::rollout::ENABLE_MACRO_COMPUTERS.into(),
            feature_flags::FlagValue::Boolean(true),
        )])),
    );
    ComputerRollout::new(flags)
}

fn attached_router() -> Router {
    let service = Arc::new(
        ComputerService::new(
            hosted_runtimes_core::fakes::FakeRepo {
                sold_units: 9,
                ..hosted_runtimes_core::fakes::FakeRepo::default()
            },
            hosted_runtimes_core::service::test::FakeBilling::default(),
            hosted_runtimes_core::fakes::FixedClock,
            hosted_runtimes_core::ports::StaticFleetAttachment(
                hosted_runtimes_core::models::FleetAttachment::Attached,
            ),
        )
        .with_comp_policy(
            hosted_runtimes_core::service::test::availability::RouterCompPolicy(false),
        )
        .with_rollout(enabled_rollout()),
    );
    team_router(ComputerRouterState {
        service,
        entity_access_service: Arc::new(TeamAccess(TeamRole::Admin)),
        authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
    })
}

async fn send(
    router: &Router,
    method: Method,
    path: &str,
    body: &str,
) -> (StatusCode, serde_json::Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", "Bearer test-user")
                .header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

/// The offer is the one computer, with no size.
#[tokio::test]
async fn the_offer_is_the_one_computer() {
    let router = attached_router();
    let (status, offer) = send(&router, Method::GET, "/team/computers/offer", "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(offer.get("size").is_none());
    assert_eq!(
        (&offer["vcpus"], &offer["memoryGb"], &offer["diskGb"]),
        (
            &serde_json::json!(4),
            &serde_json::json!(8),
            &serde_json::json!(100)
        )
    );
}

/// A purchase names no size, and one that does is refused.
#[tokio::test]
async fn a_purchase_buys_the_one_computer_and_takes_no_size() {
    let router = attached_router();
    let (status, purchased) = send(
        &router,
        Method::POST,
        "/team/computers",
        r#"{"purchaseKey":"buy-dialog-1"}"#,
    )
    .await;
    assert!(status.is_success(), "{status} {purchased}");
    let (status, _) = send(
        &router,
        Method::POST,
        "/team/computers",
        r#"{"purchaseKey":"buy-dialog-2","size":"xl"}"#,
    )
    .await;
    assert!(status.is_client_error(), "{status}");

    let (_, computers) = send(&router, Method::GET, "/team/computers", "").await;
    let computers = computers.as_array().unwrap();
    assert_eq!(computers.len(), 1);
    assert_eq!(computers[0]["vcpus"], 4);
    assert_eq!(computers[0]["catalogEntry"], "standard@2026-11");
    assert!(computers[0].get("size").is_none());
}
