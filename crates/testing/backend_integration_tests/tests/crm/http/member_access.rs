//! Revocation through the real HTTP, search and aggregate-list service paths.
use crate::company_test_fixtures::{insert_company, seed_team};
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    routing::{get, put},
};
use crm_core::{
    association::CrmAssociation,
    auth::CrmTeamReceipt,
    companies_repo::{CrmCompanyHiddenFilter, CrmCompanyListSort},
    contact_listing::{CrmContactListQuery, CrmContactListing},
    model::CrmError,
    search_service::{CrmSearchService, CrmSearchServiceImpl},
    service::{CrmService, CrmServiceImpl},
};
use crm_inbound::axum_router::{self, CrmRouterState};
use crm_outbound::{
    companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver,
    search_repo::CrmSearchRepositoryImpl,
};
use entity_access_outbound::PgAccessRepository;
use filter_ast::Expr;
use item_filters::ast::crm_contact::CrmContactLiteral;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::PgPool;
use std::sync::Arc;
use tower::ServiceExt;
use uuid::Uuid;
use {
    entity_access_core::models::MemberTeamRole, entity_access_core::ports::EntityAccessService,
    entity_access_core::service::EntityAccessServiceImpl,
};
use {
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::ValidatedCredential,
    macro_authorization_core::models::ValidatedIdentity,
    macro_authorization_core::ports::JwtValidator,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::MacroAuthorizationState,
};

#[derive(Debug)]
struct LogoImages;
#[async_trait::async_trait]
impl crm_core::company_logo::CompanyLogoImages for LogoImages {
    async fn file(
        &self,
        _: Uuid,
    ) -> Result<Option<crm_core::company_logo::CompanyLogoFile>, CrmError> {
        Ok(Some(crm_core::company_logo::CompanyLogoFile {
            owner_id: MEMBER.into(),
            content_type: "image/png".into(),
        }))
    }
    async fn copy_uploaded_image(&self, _: &str, id: Uuid, _: &str) -> Result<Uuid, CrmError> {
        Ok(id)
    }
    async fn copy_public_image(&self, _: &str, _: &str) -> Result<Uuid, CrmError> {
        Ok(Uuid::from_u128(77))
    }
}

const OWNER: &str = "macro|owner@example.com";
const MEMBER: &str = "macro|member@example.com";
#[derive(Clone)]
struct Credentials;
impl JwtValidator for Credentials {
    fn validate_credential(
        &self,
        token: &str,
    ) -> Result<ValidatedCredential, rootcause::Report<MacroAuthorizationError>> {
        let user = match token {
            "owner" => OWNER,
            "member" => MEMBER,
            _ => {
                return Err(rootcause::Report::new(
                    MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user.into(),
                fusion_user_id: "fixture".into(),
                organization_id: None,
                permissions: None,
            },
        })
    }
}
async fn status(app: &Router, actor: &str, path: &str) -> StatusCode {
    app.clone()
        .oneshot(
            Request::builder()
                .uri(path)
                .header("authorization", format!("Bearer {actor}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn member_access_revocation_reaches_http_search_and_soup(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await?;
    let member_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        member_id,
        MEMBER
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        MEMBER,
        member_id
    )
    .execute(&pool)
    .await?;
    sqlx::query!("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'owner'), ($1, $3, 'member')", team, OWNER, MEMBER).execute(&pool).await?;
    let company = insert_company(&pool, team, true, &["company.example.com"]).await?;
    sqlx::query!(
        "INSERT INTO crm_domain_directory (domain, icon_url) VALUES ('company.example.com', 'https://example.com/logo.png')"
    ).execute(&pool).await?;
    let custom_logo = Uuid::from_u128(77);
    sqlx::query!(
        "UPDATE crm_companies SET custom_logo_file_id = $2 WHERE id = $1",
        company,
        custom_logo
    )
    .execute(&pool)
    .await?;
    let contact = Uuid::now_v7();
    sqlx::query!("INSERT INTO crm_contacts (id, company_id, email, first_interaction, last_interaction) VALUES ($1, $2, 'contact@company.example.com', now(), now())", contact, company).execute(&pool).await?;
    let phone_rollout = crm_core::contact_phones::ContactPhonesRollout::default();
    phone_rollout.set(true);
    let service = Arc::new(
        CrmServiceImpl::new(
            CompaniesRepositoryImpl::new(pool.clone()),
            NoOpCompanyMetadataResolver,
        )
        .with_phone_rollout(std::sync::Arc::new(phone_rollout))
        .with_company_logo_images(Arc::new(LogoImages)),
    );
    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let viewer = MacroUserIdStr::parse_from_str(MEMBER)?;
    let receipt = CrmTeamReceipt::from_team_receipt(
        access
            .generate_entity_access_receipt::<MemberTeamRole>(
                &viewer,
                None,
                &team.to_string(),
                entity_access_core::models::EntityType::Team,
            )
            .await?,
    )?;
    let search = CrmSearchServiceImpl::new(CrmSearchRepositoryImpl::new(pool.clone()));
    let state = CrmRouterState {
        service: service.clone(),
        stage_service: Arc::new(()),
        entity_access_service: access.clone(),
        authorization_state: MacroAuthorizationState::new(Arc::new(
            MacroAuthorizationServiceImpl::new(
                Credentials,
                InternalAuthConfig {
                    api_key: "fixture-only".into(),
                    default_user_id: None,
                },
                NoBotAuthorizer,
                NoUserApiKeyAuthorizer,
            ),
        )),
    };
    let app = Router::new()
        .route(
            "/crm/companies/{company_id}/logo",
            put(axum_router::set_company_logo::handler::<_, (), _, _>),
        )
        .route(
            "/crm/member-access",
            get(axum_router::member_access::handler::<_, (), _, _>),
        )
        .route(
            "/crm/companies/{company_id}",
            get(axum_router::get_company::handler::<_, (), _, _>),
        )
        .route(
            "/crm/contacts/{contact_id}/phones",
            get(axum_router::contact_phones::get_handler::<_, (), _, _>)
                .put(axum_router::contact_phones::set_handler::<_, (), _, _>),
        )
        .route(
            "/crm/contacts/{contact_id}",
            get(axum_router::get_contact::handler::<_, (), _, _>),
        )
        .route(
            "/crm/contacts",
            get(axum_router::search_contacts::handler::<_, (), _, _>),
        )
        .route(
            "/crm/settings",
            get(axum_router::team_settings::get_handler::<_, (), _, _>),
        )
        .route(
            "/crm/email-privacy",
            get(axum_router::email_privacy::get_handler::<_, (), _, _>),
        )
        .with_state(state);
    let tools = crm_inbound::toolset::CrmToolContext {
        service: service.clone(),
        entity_access_service: access,
        properties: Arc::new(properties_core::PropertiesServiceImpl::new(
            properties_outbound::properties_pg_repo::PropertiesPgRepo::new(pool.clone()),
            None::<NoPermissions>,
            None::<NoNotifications>,
        )),
    };
    sqlx::query(
        "INSERT INTO team_crm_settings (team_id, visibility_revision)
         VALUES ($1, 4)
         ON CONFLICT (team_id) DO UPDATE
         SET visibility_revision = EXCLUDED.visibility_revision",
    )
    .bind(team)
    .execute(&pool)
    .await?;
    for enabled in [true, false, true] {
        sqlx::query!(
            "UPDATE team_user SET crm_access = $3 WHERE team_id = $1 AND user_id = $2",
            team,
            MEMBER,
            enabled
        )
        .execute(&pool)
        .await?;
        let authority = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/crm/member-access")
                    .header("authorization", "Bearer member")
                    .body(Body::empty())?,
            )
            .await?;
        assert_eq!(authority.status(), StatusCode::OK);
        let authority: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(authority.into_body(), 4096).await?)?;
        assert_eq!(authority["team_id"], team.to_string());
        assert_eq!(authority["allowed"], enabled);
        if enabled {
            assert_eq!(authority["visibility_revision"], serde_json::json!(4));
        } else {
            assert!(authority["visibility_revision"].is_null());
        }
        for body in [
            serde_json::json!({"phones": ["+12025550143"]}),
            serde_json::json!({"phones": ["+12025550144"], "append": true}),
            serde_json::json!({"phones": ["+12025550145"]}),
            serde_json::json!({"phones": []}),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri(format!("/crm/contacts/{contact}/phones"))
                        .header("authorization", "Bearer member")
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))?,
                )
                .await?;
            if enabled {
                assert_eq!(response.status(), StatusCode::OK);
            } else {
                assert!(matches!(
                    response.status(),
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
                ));
            }
        }
        for path in [
            format!("/crm/companies/{company}"),
            format!("/crm/contacts/{contact}"),
            format!("/crm/contacts/{contact}/phones"),
            "/crm/contacts".into(),
            "/crm/settings".into(),
        ] {
            let response = status(&app, "member", &path).await;
            if enabled {
                assert_eq!(response, StatusCode::OK, "{path}");
            } else {
                assert!(
                    matches!(
                        response,
                        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND
                    ),
                    "{path}: {response}"
                );
            }
            assert_eq!(
                status(&app, "owner", &path).await,
                StatusCode::OK,
                "owner {path}"
            );
        }
        // This is also the SDK detail response: denied callers receive no logo metadata.
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/crm/companies/{company}"))
                    .header("authorization", "Bearer member")
                    .body(Body::empty())?,
            )
            .await?;
        let body: serde_json::Value =
            serde_json::from_slice(&axum::body::to_bytes(response.into_body(), 65536).await?)?;
        if enabled {
            assert_eq!(body["customLogoFileId"], custom_logo.to_string());
            assert!(
                body["iconUrl"]
                    .as_str()
                    .unwrap()
                    .ends_with(&format!("/file/{custom_logo}"))
            );
        } else {
            assert!(body.get("customLogoFileId").is_none());
            assert!(body.get("iconUrl").is_none());
            assert!(!body.to_string().contains(&custom_logo.to_string()));
        }
        assert_eq!(
            status(&app, "member", "/crm/email-privacy").await,
            StatusCode::OK
        );
        assert_eq!(
            search
                .search_company_names(&receipt, "company", &[], &[], None, 50, None)
                .await?
                .is_empty(),
            !enabled
        );
        let enriched = search.enrich_companies(&receipt, &[company]).await?;
        let listed = service
            .list_companies_for_soup(
                &receipt,
                MEMBER,
                &[company],
                CrmCompanyHiddenFilter::VisibleOnly,
                None,
                CrmCompanyListSort::UpdatedAt,
                None,
                50,
            )
            .await?;
        for records in [enriched, listed] {
            assert_eq!(records.is_empty(), !enabled);
            if enabled {
                assert_eq!(records[0].custom_logo_file_id, Some(custom_logo));
                assert!(
                    records[0]
                        .icon_url
                        .as_ref()
                        .unwrap()
                        .ends_with(&format!("/file/{custom_logo}"))
                );
            }
        }
        let contacts = service
            .list_contacts_for_soup(
                MEMBER,
                Some(&receipt),
                CrmContactListQuery {
                    filter: Expr::val(CrmContactLiteral::Include),
                    sort: CrmCompanyListSort::UpdatedAt,
                    cursor: None,
                    ascending: false,
                    limit: 50,
                    listing: CrmContactListing::Page,
                },
            )
            .await?;
        assert_eq!(contacts.is_empty(), !enabled);
        let activity = service
            .resolve_association(MEMBER, Some(&receipt), CrmAssociation::Activity)
            .await?;
        assert_eq!(activity.contact_ids.is_empty(), !enabled);
        assert_eq!(
            service
                .resolve_association(MEMBER, Some(&receipt), CrmAssociation::Contact(contact))
                .await
                .is_ok(),
            enabled
        );
        assert_eq!(
            service
                .crm_scope_precheck(&receipt, &["company.example.com".into()], &[])
                .await
                .is_ok(),
            enabled
        );
        use ai_toolset::AsyncTool;
        let created = crm_inbound::toolset::CreateCompany {
            name: "Tool-created company".into(),
            domain: None,
        }
        .call(
            ai_toolset::ServiceContext(tools.clone()),
            ai_toolset::RequestContext::new(viewer.clone().into_owned()),
        )
        .await;
        assert_eq!(created.is_ok(), enabled);
        let reset = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/crm/companies/{company}/logo"))
                    .header("authorization", "Bearer member")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"source":"automatic"}"#))?,
            )
            .await?;
        assert_eq!(reset.status().is_success(), enabled);
        let stored = sqlx::query_scalar!(
            "SELECT custom_logo_file_id FROM crm_companies WHERE id = $1",
            company
        )
        .fetch_one(&pool)
        .await?;
        assert_eq!(stored, if enabled { None } else { Some(custom_logo) });
        let set_logo = crm_inbound::toolset::SetCompanyLogo {
            company_id: company,
            logo: crm_inbound::company_logo::SetCompanyLogoRequest::File {
                file_id: custom_logo,
            },
        }
        .call(
            ai_toolset::ServiceContext(tools.clone()),
            ai_toolset::RequestContext::new(viewer.clone().into_owned()),
        )
        .await;
        assert_eq!(set_logo.is_ok(), enabled);
        assert_eq!(
            sqlx::query_scalar!(
                "SELECT custom_logo_file_id FROM crm_companies WHERE id = $1",
                company
            )
            .fetch_one(&pool)
            .await?,
            Some(custom_logo)
        );
        if !enabled {
            assert!(matches!(
                service.create_company(&receipt, "Denied", None).await,
                Err(CrmError::AccessDenied)
            ));
        }
    }
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
    for (actor, allowed) in [("member", false), ("owner", true)] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/crm/companies/{company}/logo"))
                    .header("authorization", format!("Bearer {actor}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"source":"automatic"}"#))?,
            )
            .await?;
        assert_eq!(response.status().is_success(), allowed);
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn archived_company_soup_lookup_matches_single_company_role_rules(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, OWNER).await?;
    let admin = "macro|admin@example.com";
    for (user, role) in [(OWNER, "owner"), (admin, "admin"), (MEMBER, "member")] {
        if user != OWNER {
            let id = Uuid::now_v7();
            sqlx::query!(
                "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
                id,
                user
            )
            .execute(&pool)
            .await?;
            sqlx::query!(
                r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
                user,
                id
            )
            .execute(&pool)
            .await?;
        }
        sqlx::query!(
            "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, $3::team_role)",
            team,
            user,
            role as _
        )
        .execute(&pool)
        .await?;
    }

    let active = insert_company(&pool, team, true, &["active.example.com"]).await?;
    let archived = insert_company(&pool, team, true, &["archived.example.com"]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = TRUE WHERE id = $1",
        archived
    )
    .execute(&pool)
    .await?;

    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    );
    let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let receipt_for = |user: &'static str| {
        let access = &access;
        async move {
            let viewer = MacroUserIdStr::parse_from_str(user)?;
            CrmTeamReceipt::from_team_receipt(
                access
                    .generate_entity_access_receipt::<MemberTeamRole>(
                        &viewer,
                        None,
                        &team.to_string(),
                        entity_access_core::models::EntityType::Team,
                    )
                    .await?,
            )
            .map_err(anyhow::Error::from)
        }
    };
    let owner_receipt = receipt_for(OWNER).await?;
    let admin_receipt = receipt_for(admin).await?;
    let member_receipt = receipt_for(MEMBER).await?;

    for (user, receipt) in [(OWNER, &owner_receipt), (admin, &admin_receipt)] {
        for sort in [
            CrmCompanyListSort::UpdatedAt,
            CrmCompanyListSort::Name { ascending: true },
        ] {
            let exact = service
                .list_companies_for_soup(
                    receipt,
                    user,
                    &[archived],
                    CrmCompanyHiddenFilter::IncludeHidden,
                    None,
                    sort,
                    None,
                    50,
                )
                .await?;
            assert_eq!(
                exact.iter().map(|c| c.company.id).collect::<Vec<_>>(),
                vec![archived],
                "{user} exact-id IncludeHidden resolves archived company under {sort:?}"
            );

            let visible_only = service
                .list_companies_for_soup(
                    receipt,
                    user,
                    &[archived],
                    CrmCompanyHiddenFilter::VisibleOnly,
                    None,
                    sort,
                    None,
                    50,
                )
                .await?;
            assert!(
                visible_only.is_empty(),
                "{user} VisibleOnly excludes archived company under {sort:?}"
            );

            let browse = service
                .list_companies_for_soup(
                    receipt,
                    user,
                    &[],
                    CrmCompanyHiddenFilter::IncludeHidden,
                    None,
                    sort,
                    None,
                    50,
                )
                .await?;
            assert_eq!(
                browse.iter().map(|c| c.company.id).collect::<Vec<_>>(),
                vec![active],
                "{user} empty-id IncludeHidden stays active-only under {sort:?}"
            );

            let archived_tab = service
                .list_companies_for_soup(
                    receipt,
                    user,
                    &[],
                    CrmCompanyHiddenFilter::HiddenOnly,
                    None,
                    sort,
                    None,
                    50,
                )
                .await?;
            assert_eq!(
                archived_tab
                    .iter()
                    .map(|c| c.company.id)
                    .collect::<Vec<_>>(),
                vec![archived],
                "{user} HiddenOnly lists archived company under {sort:?}"
            );
        }
    }

    for sort in [
        CrmCompanyListSort::UpdatedAt,
        CrmCompanyListSort::Name { ascending: true },
    ] {
        let member_exact_archived = service
            .list_companies_for_soup(
                &member_receipt,
                MEMBER,
                &[archived],
                CrmCompanyHiddenFilter::IncludeHidden,
                None,
                sort,
                None,
                50,
            )
            .await?;
        assert!(
            member_exact_archived.is_empty(),
            "plain member exact-id IncludeHidden does not expose archived company under {sort:?}"
        );

        let member_exact_active = service
            .list_companies_for_soup(
                &member_receipt,
                MEMBER,
                &[active],
                CrmCompanyHiddenFilter::IncludeHidden,
                None,
                sort,
                None,
                50,
            )
            .await?;
        assert_eq!(
            member_exact_active
                .iter()
                .map(|c| c.company.id)
                .collect::<Vec<_>>(),
            vec![active],
            "plain member exact-id IncludeHidden still sees active company under {sort:?}"
        );
    }

    assert!(matches!(
        service
            .list_companies_for_soup(
                &member_receipt,
                MEMBER,
                &[],
                CrmCompanyHiddenFilter::HiddenOnly,
                None,
                CrmCompanyListSort::UpdatedAt,
                None,
                50,
            )
            .await,
        Err(CrmError::AdminRoleRequired)
    ));

    Ok(())
}

struct NoPermissions;
impl properties_core::PermissionService for NoPermissions {
    type Err = anyhow::Error;
    async fn mint_view_receipt<'a>(
        &self,
        _: Option<&'a MacroUserIdStr<'a>>,
        _: &str,
        _: entity_access_core::models::EntityType,
    ) -> Result<properties_core::model::ViewReceipt, Self::Err> {
        unreachable!("creation does not read properties")
    }
    async fn mint_edit_receipt<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &str,
        _: entity_access_core::models::EntityType,
    ) -> Result<properties_core::model::EditReceipt, Self::Err> {
        unreachable!("creation does not edit properties")
    }
    async fn mint_document_view_receipts<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &[uuid::Uuid],
    ) -> Result<Vec<properties_core::model::ViewReceipt>, Self::Err> {
        unreachable!("creation does not read task relationships")
    }
    async fn mint_document_edit_receipts<'a>(
        &self,
        _: &MacroUserIdStr<'a>,
        _: &[uuid::Uuid],
    ) -> Result<Vec<properties_core::model::EditReceipt>, Self::Err> {
        unreachable!("creation does not edit task relationships")
    }
    async fn check_crm_reference_visibility<'a>(
        &self,
        _: Option<&MacroUserIdStr<'a>>,
        _: &[uuid::Uuid],
        _: &[uuid::Uuid],
    ) -> Result<(), Self::Err> {
        unreachable!("creation does not edit CRM reference properties")
    }
    async fn grant_permissions_to_task<'a>(
        &self,
        _: &[MacroUserIdStr<'a>],
        _: &str,
    ) -> Result<(), Self::Err> {
        unreachable!("creation does not grant task access")
    }
}
struct NoNotifications;
impl properties_core::NotificationService for NoNotifications {
    type Err = anyhow::Error;
    async fn send_task_assigned<'a>(
        &self,
        _: properties_core::model::TaskAssignedNotification<'a>,
    ) -> Result<(), Self::Err> {
        unreachable!("creation does not assign tasks")
    }
}

#[derive(Debug)]
struct DemotingLogoImages(PgPool);
#[async_trait::async_trait]
impl crm_core::company_logo::CompanyLogoImages for DemotingLogoImages {
    async fn file(
        &self,
        _: Uuid,
    ) -> Result<Option<crm_core::company_logo::CompanyLogoFile>, CrmError> {
        unreachable!("this test imports a public image")
    }
    async fn copy_uploaded_image(&self, _: &str, _: Uuid, _: &str) -> Result<Uuid, CrmError> {
        unreachable!("this test imports a public image")
    }
    async fn copy_public_image(&self, owner: &str, _: &str) -> Result<Uuid, CrmError> {
        sqlx::query!(
            "UPDATE team_user SET team_role = 'member', crm_access = true WHERE user_id = $1",
            owner
        )
        .execute(&self.0)
        .await
        .map_err(|error| CrmError::StorageLayerError(error.into()))?;
        Ok(Uuid::from_u128(77))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn company_logo_import_refuses_hidden_write_after_admin_demotion(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crm_core::auth::CrmCompanyReceipt;
    use entity_access_core::models::ViewAccessLevel;
    let team = Uuid::now_v7();
    seed_team(&pool, team, MEMBER).await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'admin')",
        team,
        MEMBER
    )
    .execute(&pool)
    .await?;
    let company = insert_company(&pool, team, false, &[]).await?;
    sqlx::query!(
        "UPDATE crm_companies SET hidden = true WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
    let access = EntityAccessServiceImpl::new(PgAccessRepository::new(pool.clone()));
    let receipt = CrmCompanyReceipt::<ViewAccessLevel>::for_user(
        &access,
        MacroUserIdStr::parse_from_str(MEMBER)?.into_owned(),
        company.to_string(),
    )
    .await?;
    let service = CrmServiceImpl::new(
        CompaniesRepositoryImpl::new(pool.clone()),
        NoOpCompanyMetadataResolver,
    )
    .with_company_logo_images(Arc::new(DemotingLogoImages(pool.clone())));
    assert!(matches!(
        service
            .set_company_logo(
                &receipt,
                crm_core::company_logo::CompanyLogoUpdate::PublicUrl(
                    "https://example.com/logo.png".into()
                )
            )
            .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT custom_logo_file_id FROM crm_companies WHERE id = $1",
            company
        )
        .fetch_one(&pool)
        .await?,
        None
    );
    Ok(())
}
