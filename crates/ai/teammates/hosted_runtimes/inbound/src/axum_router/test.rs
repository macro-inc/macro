use super::*;

/// The web app shows a trial team why it cannot buy, so the error carries a
/// stable code beside its message.
#[tokio::test]
async fn a_trialing_team_gets_a_coded_forbidden() {
    let response = ComputersHttpError::from(ComputerError::PaidPlan(PaidPlanError::TeamOnTrial))
        .into_response();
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

use axum::{
    body::Body,
    http::{Method, Request},
};
use hosted_runtimes_core::fakes::TEAM;
use hosted_runtimes_core::rollout::ComputerRollout;
use hosted_runtimes_core::service::test::availability::{
    assert_no_http_work, detached_router_service,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use model_user::UserContext;
use rootcause::Report;
use tower::ServiceExt;
use {
    entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
    entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
    entity_access_core::models::CallChannelInfo, entity_access_core::models::EntityPermission,
    entity_access_core::models::EntityType, entity_access_core::models::TeamRole,
    entity_access_core::models::UserTeamInfo,
};
use {
    macro_authorization_core::models::AccountManagerCredential,
    macro_authorization_core::models::AuthorizedUserApiKey,
    macro_authorization_core::models::InternalIdentityClaims,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
};

/// The admin's own API key.
const PERSON_API_KEY: &str = "mak_person";
/// An account manager's key, acting as the admin.
const MANAGER_API_KEY: &str = "mak_manager";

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
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
        let account_manager = match api_key {
            PERSON_API_KEY => None,
            MANAGER_API_KEY => Some(AccountManagerCredential {
                grant_id: Uuid::nil(),
                manager_user_id: MacroUserIdStr::try_from("macro|manager@example.com".to_owned())
                    .expect("valid Macro user id"),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
        };
        Ok(AuthorizedUserApiKey {
            user_context: self.authorize("").await?,
            account_manager,
        })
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
    {
        let (service, id) = detached_router_service(enabled_rollout()).await;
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
    let (service, _) = detached_router_service(ComputerRollout::default()).await;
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
        let (service, _) = detached_router_service(if rolled_out {
            enabled_rollout()
        } else {
            ComputerRollout::default()
        })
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
    let (with_computer, id) = detached_router_service(ComputerRollout::default()).await;
    let without = std::sync::Arc::new(hosted_runtimes_core::service::ComputerService::new(
        hosted_runtimes_core::fakes::FakeRepo::default(),
        hosted_runtimes_core::service::test::FakePlan::default(),
        hosted_runtimes_core::fakes::FixedClock,
        hosted_runtimes_core::ports::StaticFleetAttachment(
            hosted_runtimes_core::models::FleetAttachment::Detached,
        ),
    ));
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

/// The offer names no card or price, so every member of the team reads it.
#[tokio::test]
async fn the_offer_is_for_every_member() {
    for (role, expected) in [
        (TeamRole::Admin, StatusCode::OK),
        (TeamRole::Member, StatusCode::OK),
    ] {
        let service = Arc::new(
            ComputerService::new(
                hosted_runtimes_core::fakes::FakeRepo {
                    sold_units: 9,
                    ..hosted_runtimes_core::fakes::FakeRepo::default()
                },
                hosted_runtimes_core::service::test::FakePlan::default(),
                hosted_runtimes_core::fakes::FixedClock,
                hosted_runtimes_core::ports::StaticFleetAttachment(
                    hosted_runtimes_core::models::FleetAttachment::Attached,
                ),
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
                    .uri("/team/computers/offer")
                    .header("authorization", "Bearer test-user")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{role:?}");
        let read =
            !hosted_runtimes_core::service::test::availability::plan_checks(&service).is_empty();
        assert_eq!(read, expected == StatusCode::OK, "{role:?}");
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
                )
            },
        );
        let service = Arc::new(ComputerService::new(
            repo,
            hosted_runtimes_core::service::test::FakePlan::default(),
            hosted_runtimes_core::fakes::FixedClock,
            hosted_runtimes_core::ports::StaticFleetAttachment(
                hosted_runtimes_core::models::FleetAttachment::Attached,
            ),
        ));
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
        hosted_runtimes_core::service::test::FakePlan::default(),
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
    let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::try_from("macro|admin@example.com".to_owned()).unwrap(),
        Ok(feature_flags_core::FlagSnapshot::new([(
            hosted_runtimes_core::rollout::ENABLE_MACRO_COMPUTERS.into(),
            feature_flags_core::FlagValue::Boolean(true),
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
            hosted_runtimes_core::service::test::FakePlan::default(),
            hosted_runtimes_core::fakes::FixedClock,
            hosted_runtimes_core::ports::StaticFleetAttachment(
                hosted_runtimes_core::models::FleetAttachment::Attached,
            ),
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

/// The offer is the one computer, with no size and no price.
#[tokio::test]
async fn the_offer_is_the_one_computer() {
    let router = attached_router();
    let (status, offer) = send(&router, Method::GET, "/team/computers/offer", "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        offer,
        serde_json::json!({
            "vcpus": 4,
            "memoryGb": 8,
            "diskGb": 100,
            "soldOut": false,
        })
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

async fn send_with(
    router: &Router,
    method: Method,
    path: &str,
    body: &str,
    credential: (&str, &str),
) -> (StatusCode, serde_json::Value) {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header(credential.0, credential.1)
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

/// An account manager's key acting as an admin can neither buy a computer
/// (it adds to what the team pays) nor destroy one (it can't be undone); the
/// admin's session and own API key can. Computers are outside every grant's scopes,
/// so the manager can't read them either.
#[tokio::test]
async fn an_account_manager_cannot_buy_or_destroy_a_computer() {
    let manager = (
        macro_authorization_inbound::USER_API_KEY_HEADER,
        MANAGER_API_KEY,
    );
    let refusal = serde_json::json!({ "message": macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL });
    let router = attached_router();
    let release = format!("/team/computers/{}/release", Uuid::nil());
    for (method, path, body) in [
        (
            Method::POST,
            "/team/computers",
            r#"{"purchaseKey":"buy-dialog-1"}"#,
        ),
        (
            Method::POST,
            release.as_str(),
            r#"{"confirmName":"Build box"}"#,
        ),
    ] {
        let (status, answer) = send_with(&router, method, path, body, manager).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(answer, refusal, "{path}");
    }
    let (_, computers) = send(&router, Method::GET, "/team/computers", "").await;
    assert_eq!(computers, serde_json::json!([]));

    for (index, credential) in [
        ("authorization", "Bearer test-user"),
        (
            macro_authorization_inbound::USER_API_KEY_HEADER,
            PERSON_API_KEY,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (status, purchased) = send_with(
            &router,
            Method::POST,
            "/team/computers",
            &format!(r#"{{"purchaseKey":"buy-dialog-person-{index}"}}"#),
            credential,
        )
        .await;
        assert!(status.is_success(), "{credential:?}: {status} {purchased}");
        let (status, _) = send_with(
            &router,
            Method::POST,
            &release,
            r#"{"confirmName":"Build box"}"#,
            credential,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{credential:?}");
    }

    // Computers are outside every scope a manager's grant can hold, so even
    // a read is refused to its key.
    let (status, _) = send_with(&router, Method::GET, "/team/computers", "", manager).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
