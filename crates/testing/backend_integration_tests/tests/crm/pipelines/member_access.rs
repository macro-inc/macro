use super::*;
use entity_access_core::ports::AccessRepository;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn member_crm_revocation_keeps_individual_pipeline_grants(pool: PgPool) {
    let (s, _, a, team, company) = fixture(&pool).await;
    let p = create(&s, team, PipelineRecordType::Company).await;
    s.share(
        access(&a, p.id, EntityType::CrmPipeline, OWNER).await,
        PipelineSharing::Team,
    )
    .await
    .unwrap();
    write(&s, &a, &p, vec![insert(&p, company)]).await.unwrap();
    let audience = PgAccessRepository::new(pool.clone());
    assert!(
        audience
            .get_entity_users(&p.id, EntityType::CrmPipeline)
            .await
            .unwrap()
            .contains(&user(MEMBER))
    );
    // Warm the same service's sharing sources before revocation.
    assert_eq!(s.list(team_receipt(team, MEMBER)).await.unwrap().len(), 1);
    let keys = vec![(EntityType::CrmPipeline, p.id.to_string())];
    assert_eq!(
        a.visible_crm_entities(&user(MEMBER), &keys)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1 AND user_id = $2",
        team,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(s.list(team_receipt(team, MEMBER)).await.unwrap().is_empty());
    assert!(
        a.visible_crm_entities(&user(MEMBER), &keys)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        !audience
            .get_entity_users(&p.id, EntityType::CrmPipeline)
            .await
            .unwrap()
            .contains(&user(MEMBER))
    );
    assert!(
        audience
            .get_entity_grant_audiences(&[p.id], EntityType::CrmPipeline)
            .await
            .unwrap()
            .iter()
            .all(|group| !group.users.contains(&user(MEMBER)))
    );
    assert!(
        a.generate_entity_access_receipt::<ViewAccessLevel>(
            &user(MEMBER),
            None,
            &p.id.to_string(),
            EntityType::CrmPipeline
        )
        .await
        .is_err()
    );
    assert!(
        s.create(
            team_receipt(team, MEMBER),
            CreatePipeline {
                name: "Denied".into(),
                record_type: None,
                sharing: PipelineSharing::Private
            }
        )
        .await
        .is_err()
    );
    sqlx::query!("INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level) VALUES ($1, 'crm_pipeline', $2, 'user', 'view')", p.id, MEMBER).execute(&pool).await.unwrap();
    assert_eq!(s.list(team_receipt(team, MEMBER)).await.unwrap().len(), 1);
    assert_eq!(
        a.visible_crm_entities(&user(MEMBER), &keys)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        audience
            .get_entity_users(&p.id, EntityType::CrmPipeline)
            .await
            .unwrap()
            .contains(&user(MEMBER))
    );
    assert!(
        audience
            .get_entity_grant_audiences(&[p.id], EntityType::CrmPipeline)
            .await
            .unwrap()
            .iter()
            .any(|group| group.users.contains(&user(MEMBER)))
    );
    let receipt = a
        .generate_entity_access_receipt::<ViewAccessLevel>(
            &user(MEMBER),
            None,
            &p.id.to_string(),
            EntityType::CrmPipeline,
        )
        .await
        .unwrap();
    assert!(s.get(receipt).await.is_ok());
    assert!(
        a.generate_entity_access_receipt::<ViewAccessLevel>(
            &user(MEMBER),
            None,
            &company.to_string(),
            EntityType::CrmCompany
        )
        .await
        .is_err()
    );
    sqlx::query!(
        "UPDATE team_user SET crm_access = true WHERE team_id = $1 AND user_id = $2",
        team,
        MEMBER
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        a.generate_entity_access_receipt::<EditAccessLevel>(
            &user(MEMBER),
            None,
            &p.id.to_string(),
            EntityType::CrmPipeline
        )
        .await
        .is_ok()
    );
}

/// A company of `team` named `name`, at `domain`.
async fn named_company(pool: &PgPool, team: Uuid, name: &str, domain: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_companies (id, team_id, custom_name, first_interaction, last_interaction)
         VALUES ($1, $2, $3, now(), now())",
        id,
        team,
        name
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)",
        id,
        team,
        domain
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn deny_crm_access(pool: &PgPool, team: Uuid, member: &str) {
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1 AND user_id = $2",
        team,
        member
    )
    .execute(pool)
    .await
    .unwrap();
}

/// The pipeline routes, with `owner` and `member` bearer tokens for those users.
fn pipeline_app(service: Arc<Service>, access: Arc<Access>) -> axum::Router {
    use {crm_inbound::pipelines::PipelineRouterState, crm_inbound::pipelines::router};
    use {
        macro_authorization_core::models::InternalAuthConfig,
        macro_authorization_core::models::MacroAuthorizationError,
        macro_authorization_core::models::ValidatedIdentity,
        macro_authorization_core::ports::JwtValidator,
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
        macro_authorization_core::service::MacroAuthorizationServiceImpl,
        macro_authorization_inbound::MacroAuthorizationState,
    };
    #[derive(Clone)]
    struct Token;
    impl JwtValidator for Token {
        fn validate_credential(
            &self,
            jwt: &str,
        ) -> Result<
            macro_authorization_core::models::ValidatedCredential,
            rootcause::Report<MacroAuthorizationError>,
        > {
            let user_id = match jwt {
                "owner" => OWNER,
                "member" => MEMBER,
                _ => {
                    return Err(rootcause::Report::new(
                        MacroAuthorizationError::InvalidCredentials,
                    ));
                }
            };
            Ok(macro_authorization_core::models::ValidatedCredential {
                origin: macro_authorization_core::models::CredentialOrigin::Session,
                identity: ValidatedIdentity {
                    agent_id: None,
                    agent_via: None,
                    routine_id: None,
                    artifact_id: None,
                    user_id: user_id.into(),
                    fusion_user_id: "test-fusion-user".into(),
                    organization_id: None,
                    permissions: None,
                },
            })
        }
    }
    axum::Router::new().nest(
        "/crm/pipelines",
        router(PipelineRouterState {
            service,
            access,
            authorization: MacroAuthorizationState::new(Arc::new(
                MacroAuthorizationServiceImpl::new(
                    Token,
                    InternalAuthConfig {
                        api_key: "test-only".into(),
                        default_user_id: None,
                    },
                    NoBotAuthorizer,
                    NoUserApiKeyAuthorizer,
                ),
            )),
        }),
    )
}

/// `POST /crm/pipelines/{pipeline}/previews` as `token`.
async fn previews(
    app: &axum::Router,
    token: &str,
    pipeline: Uuid,
    records: &[Uuid],
) -> (axum::http::StatusCode, serde_json::Value) {
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/crm/pipelines/{pipeline}/previews"))
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "recordIds": records }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 65536).await.unwrap();
    (
        status,
        serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null),
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_without_crm_access_sees_which_records_a_shared_pipeline_tracks(pool: PgPool) {
    use axum::http::StatusCode;
    let (s, _, a, team, _) = fixture(&pool).await;
    let tracked = named_company(&pool, team, "Tracked Co", "tracked.example.com").await;
    let logo = Uuid::from_u128(77);
    sqlx::query!(
        "UPDATE crm_companies SET custom_logo_file_id = $2 WHERE id = $1",
        tracked,
        logo
    )
    .execute(&pool)
    .await
    .unwrap();
    let untracked = named_company(&pool, team, "Untracked Co", "untracked.example.com").await;
    let archived = named_company(&pool, team, "Archived Co", "archived.example.com").await;
    let contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, company_id, email, name, first_interaction, last_interaction)
         VALUES ($1, $2, $3, 'pat@tracked.example.com', 'Pat Example', now(), now())",
        contact,
        team,
        tracked
    )
    .execute(&pool)
    .await
    .unwrap();

    let deals = create(&s, team, PipelineRecordType::Company).await;
    write(
        &s,
        &a,
        &deals,
        vec![insert(&deals, tracked), insert(&deals, archived)],
    )
    .await
    .unwrap();
    let people = create(&s, team, PipelineRecordType::Contact).await;
    write(&s, &a, &people, vec![insert(&people, contact)])
        .await
        .unwrap();
    let dm = direct_message(&pool, &[OWNER, MEMBER]).await;
    for pipeline in [&deals, &people] {
        s.update_share_permissions(
            access(&a, pipeline.id, EntityType::CrmPipeline, OWNER).await,
            channel_grants(&[(dm, Some(AccessLevel::View))]),
        )
        .await
        .unwrap();
    }
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        archived
    )
    .execute(&pool)
    .await
    .unwrap();
    deny_crm_access(&pool, team, MEMBER).await;

    // The grant comes from the pipeline: only the records its rows reference,
    // and an archived company stays out as it does for a member with access.
    let named = s
        .record_previews(
            access(&a, deals.id, EntityType::CrmPipeline, MEMBER).await,
            &[tracked, untracked, archived],
        )
        .await
        .unwrap();
    assert_eq!(
        named,
        vec![records::PipelineRecord {
            id: tracked,
            name: Some("Tracked Co".into()),
            detail: Some("tracked.example.com".into()),
        }]
    );
    let named = s
        .record_previews(
            access(&a, people.id, EntityType::CrmPipeline, MEMBER).await,
            &[contact, tracked],
        )
        .await
        .unwrap();
    assert_eq!(
        named,
        vec![records::PipelineRecord {
            id: contact,
            name: Some("Pat Example".into()),
            detail: Some("pat@tracked.example.com".into()),
        }]
    );
    // The records themselves still don't open.
    for (record, kind) in [
        (tracked, EntityType::CrmCompany),
        (contact, EntityType::CrmContact),
    ] {
        assert!(
            a.generate_entity_access_receipt::<ViewAccessLevel>(
                &user(MEMBER),
                None,
                &record.to_string(),
                kind
            )
            .await
            .is_err()
        );
    }

    let s = Arc::new(s);
    let app = pipeline_app(s.clone(), a.clone());
    let (status, body) = previews(&app, "member", deals.id, &[tracked, untracked]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!body.to_string().contains(&logo.to_string()));
    assert!(body["records"][0].get("iconUrl").is_none());
    assert!(body["records"][0].get("customLogoFileId").is_none());
    assert_eq!(
        body,
        json!({"records": [{"id": tracked, "name": "Tracked Co", "detail": "tracked.example.com"}]})
    );
    let too_many: Vec<Uuid> = (0..101).map(|_| Uuid::now_v7()).collect();
    assert_eq!(
        previews(&app, "member", deals.id, &too_many).await.0,
        StatusCode::BAD_REQUEST
    );

    // Unshared, the pipeline names nothing for them.
    s.update_share_permissions(
        access(&a, deals.id, EntityType::CrmPipeline, OWNER).await,
        channel_grants(&[(dm, None)]),
    )
    .await
    .unwrap();
    let (status, body) = previews(&app, "member", deals.id, &[tracked]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.get("records").is_none());
    let (status, body) = previews(&app, "owner", deals.id, &[tracked]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["records"][0]["name"], "Tracked Co");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_member_without_crm_access_cannot_add_records_to_a_pipeline_they_edit(pool: PgPool) {
    let (s, _, a, team, company) = fixture(&pool).await;
    let contact = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, company_id, email, first_interaction, last_interaction)
         VALUES ($1, $2, $3, 'lee@company.example.com', now(), now())",
        contact,
        team,
        company
    )
    .execute(&pool)
    .await
    .unwrap();
    let deals = create(&s, team, PipelineRecordType::Company).await;
    let people = create(&s, team, PipelineRecordType::Contact).await;
    let dm = direct_message(&pool, &[OWNER, MEMBER]).await;
    for pipeline in [&deals, &people] {
        s.update_share_permissions(
            access(&a, pipeline.id, EntityType::CrmPipeline, OWNER).await,
            channel_grants(&[(dm, Some(AccessLevel::Edit))]),
        )
        .await
        .unwrap();
    }
    write_by(&s, &a, &deals, MEMBER, vec![insert(&deals, company)])
        .await
        .unwrap();

    deny_crm_access(&pool, team, MEMBER).await;
    // Add deal and Add contact write a row naming a record the member can no
    // longer open, so the pipeline's edit grant doesn't carry them.
    for (pipeline, record) in [(&deals, company), (&people, contact)] {
        assert!(matches!(
            write_by(&s, &a, pipeline, MEMBER, vec![insert(pipeline, record)]).await,
            Err(PipelineError::Access(_))
        ));
    }
    let rows = s
        .rows(
            access(&a, deals.id, EntityType::CrmPipeline, MEMBER).await,
            None,
        )
        .await
        .unwrap();
    assert_eq!(rows.rows.len(), 1);
    assert!(
        s.rows(
            access(&a, people.id, EntityType::CrmPipeline, MEMBER).await,
            None
        )
        .await
        .unwrap()
        .rows
        .is_empty()
    );
}
