//! Cross-adapter CRM coverage through the real HTTP routes, authorization and storage.

mod company_aliases;
mod company_contacts;
#[path = "../../../../../databases/crm/tests/support/company_test_fixtures.rs"]
mod company_test_fixtures;
mod contact_aliases;
mod email_policy;
mod email_privacy;
#[cfg(feature = "ai_tools")]
mod member_access;
mod multi_inbox;
mod previews;
mod record_visibility;

mod stage_requirements {
    use std::sync::Arc;

    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use crm_core::pipelines::PipelineServiceImpl;
    use crm_inbound::pipelines::{self, PipelineRouterState};
    use crm_outbound::{companies_repo::CompaniesRepositoryImpl, pipelines::PgPipelineRepo};
    use databases_outbound::{
        gateway_event_publisher::NoOpTableEventPublisher, pg_cell_store::PgCellStore,
        wiring::build_service,
    };
    use entity_access_core::service::EntityAccessServiceImpl;
    use entity_access_outbound::PgAccessRepository;
    use macro_authorization_core::{
        models::{
            CredentialOrigin, InternalAuthConfig, MacroAuthorizationError, ValidatedCredential,
            ValidatedIdentity,
        },
        ports::{JwtValidator, NoBotAuthorizer, NoUserApiKeyAuthorizer},
        service::MacroAuthorizationServiceImpl,
    };
    use macro_authorization_inbound::MacroAuthorizationState;
    use macro_db_migrator::MACRO_DB_MIGRATIONS;
    use macro_event_broker_core::NoopMacroEventBroker;
    use properties_outbound::properties_pg_repo::PropertiesPgRepo;
    use serde_json::{Value, json};
    use sqlx::PgPool;
    use tower::ServiceExt;
    use uuid::Uuid;

    use crate::company_test_fixtures::{insert_company, seed_team};

    const OWNER: &str = "macro|stage-req-owner@example.com";

    #[derive(Clone)]
    struct OwnerJwt;

    impl JwtValidator for OwnerJwt {
        fn validate_credential(
            &self,
            token: &str,
        ) -> Result<ValidatedCredential, rootcause::Report<MacroAuthorizationError>> {
            if token != "owner" {
                return Err(rootcause::Report::new(
                    MacroAuthorizationError::InvalidCredentials,
                ));
            }
            Ok(ValidatedCredential {
                origin: CredentialOrigin::Session,
                identity: ValidatedIdentity {
                    agent_id: None,
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    user_id: OWNER.into(),
                    fusion_user_id: "fixture".into(),
                    organization_id: None,
                    permissions: None,
                },
            })
        }
    }

    async fn send(
        app: &Router,
        method: &str,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(uri)
            .header("authorization", "Bearer owner")
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                panic!(
                    "{method} {uri}: {status}: {error}: {}",
                    String::from_utf8_lossy(&bytes)
                )
            })
        };
        (status, value)
    }

    #[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
    async fn put_stage_requirement_rejects_read_only_last_interaction_with_400(
        pool: PgPool,
    ) -> anyhow::Result<()> {
        let team = Uuid::now_v7();
        seed_team(&pool, team, OWNER).await?;
        sqlx::query!(
            "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner')",
            team,
            OWNER
        )
        .execute(&pool)
        .await?;
        let company = insert_company(&pool, team, true, &["acme.example.com"]).await?;

        let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
            pool.clone(),
        )));
        let databases = Arc::new(build_service(
            pool.clone(),
            access.clone(),
            NoOpTableEventPublisher,
            NoopMacroEventBroker,
        ));
        let service = Arc::new(PipelineServiceImpl::new(
            PgPipelineRepo::new(
                pool.clone(),
                PgCellStore::new(pool.clone(), PropertiesPgRepo::new(pool.clone())),
            ),
            databases,
            access.clone(),
            CompaniesRepositoryImpl::new(pool.clone()),
        ));
        let authorization =
            MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
                OwnerJwt,
                InternalAuthConfig {
                    api_key: "fixture-only".into(),
                    default_user_id: None,
                },
                NoBotAuthorizer,
                NoUserApiKeyAuthorizer,
            )));
        let app = Router::new().nest(
            "/crm/pipelines",
            pipelines::router(PipelineRouterState {
                service,
                access,
                authorization,
            }),
        );

        let (status, created) = send(
            &app,
            "POST",
            "/crm/pipelines",
            Some(json!({
                "name": "Deals",
                "recordType": "company",
                "sharing": "private"
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let pipeline_id = created["id"].as_str().unwrap();
        let table_id = created["tableId"].as_str().unwrap();
        let primary_column_id = created["primaryColumnId"].as_str().unwrap();

        let (status, table) = send(
            &app,
            "GET",
            &format!("/crm/pipelines/{pipeline_id}/table"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{table}");
        let columns = table["columns"].as_array().unwrap();
        let stage_col = columns
            .iter()
            .find(|col| col["definition"]["definition"]["display_name"] == "Stage")
            .unwrap();
        let stage_column_id = stage_col["column"]["id"].as_str().unwrap();
        let stage_id = stage_col["definition"]["property_options"][1]["id"]
            .as_str()
            .unwrap();
        let last_interaction = columns
            .iter()
            .find(|col| col["definition"]["definition"]["display_name"] == "Last Interaction")
            .unwrap();
        assert_eq!(last_interaction["writable"], json!(false));
        let last_interaction_id = last_interaction["column"]["id"].as_str().unwrap();

        let (status, refused) = send(
            &app,
            "PUT",
            &format!("/crm/pipelines/{pipeline_id}/stage-requirements"),
            Some(json!({
                "stageColumnId": stage_column_id,
                "stageId": stage_id,
                "requiredColumnIds": [last_interaction_id]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        assert_eq!(
            refused["message"],
            json!("Choose each editable required field once, excluding the stage field")
        );

        let (status, rules) = send(
            &app,
            "GET",
            &format!("/crm/pipelines/{pipeline_id}/stage-requirements"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{rules}");
        assert_eq!(rules, json!([]));

        // Deals can enter that stage without obstruction.
        let (status, applied) = send(
            &app,
            "POST",
            &format!("/crm/pipelines/{pipeline_id}/ops"),
            Some(json!({
                "ops": [{
                    "kind": "rows",
                    "table": table_id,
                    "change": {
                        "kind": "insert",
                        "rows": [[
                            {
                                "column": primary_column_id,
                                "value": {
                                    "type": "entities",
                                    "value": [{"entityType": "COMPANY", "entityId": company.to_string()}]
                                }
                            },
                            {
                                "column": stage_column_id,
                                "value": {
                                    "type": "options",
                                    "value": [{"id": stage_id}]
                                }
                            }
                        ]]
                    }
                }]
            })),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{applied}");
        Ok(())
    }
}
