//! Contact properties through the real HTTP routes, CRM access checks and storage.
use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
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
use notification_core::service::SqsNotificationIngress;
use notification_outbound::queue::SqsQueue;
use properties_core::PropertiesServiceImpl;
use properties_inbound::axum_router::{PropertiesRouterState, router};
use properties_outbound::{
    notification_service::NotificationServiceImpl, permission_service::PermissionServiceImpl,
    properties_pg_repo::PropertiesPgRepo,
};
use rootcause::Report;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use super::{bearer_request, response_body};

const INTERNAL_API_KEY: &str = "test-internal-key";
const OWNER: &str = "macro|owner@example.com";
const EDITOR: &str = "macro|editor@example.com";
const DENIED: &str = "macro|denied@example.com";
const OUTSIDER: &str = "macro|outsider@example.com";
const PHONE: &str = "+1 555 0100";

#[derive(Clone, Copy)]
struct TokenIsUser;

impl JwtValidator for TokenIsUser {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
        Ok(ValidatedCredential {
            origin: CredentialOrigin::Session,
            identity: ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: jwt.to_string(),
                fusion_user_id: format!("fusion-{jwt}"),
                organization_id: None,
                permissions: None,
            },
        })
    }
}

pub(super) async fn insert_user(pool: &PgPool, user_id: &str) -> sqlx::Result<()> {
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)",
        macro_user_id,
        user_id,
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $1, $2)"#,
        user_id,
        macro_user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

async fn insert_contact(pool: &PgPool, team_id: Uuid, hidden: bool) -> sqlx::Result<Uuid> {
    let contact_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO crm_contacts (id, team_id, name, hidden, first_interaction, last_interaction)
         VALUES ($1, $2, 'Ada', $3, now(), now())",
        contact_id,
        team_id,
        hidden,
    )
    .execute(pool)
    .await?;
    Ok(contact_id)
}

pub(super) fn contact_router(pool: &PgPool) -> Router {
    let access = Arc::new(EntityAccessServiceImpl::new(PgAccessRepository::new(
        pool.clone(),
    )));
    let service = PropertiesServiceImpl::new(
        PropertiesPgRepo::new(pool.clone()),
        Some(PermissionServiceImpl::new(pool.clone(), access.clone())),
        None::<NotificationServiceImpl<SqsNotificationIngress<SqsQueue>>>,
    );
    let authorization = MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
        TokenIsUser,
        InternalAuthConfig {
            api_key: INTERNAL_API_KEY.to_string(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )));
    router().with_state(PropertiesRouterState::new(
        Arc::new(service),
        access,
        authorization,
    ))
}

async fn set_phone(
    app: &Router,
    user: &str,
    contact_id: Uuid,
    phone_id: Uuid,
    value: serde_json::Value,
) -> StatusCode {
    app.clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/entities/CONTACT/{contact_id}/{phone_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {user}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "value": value }).to_string(),
                ))
                .expect("request should be valid"),
        )
        .await
        .expect("router should respond")
        .status()
}

/// The status and the Phone value a caller reads back, if any.
async fn read_phone(
    app: &Router,
    user: &str,
    contact_id: Uuid,
    phone_id: Uuid,
) -> (StatusCode, Option<serde_json::Value>) {
    let response = app
        .clone()
        .oneshot(bearer_request(
            &format!("/entities/CONTACT/{contact_id}"),
            user,
        ))
        .await
        .expect("router should respond");
    let status = response.status();
    let body = response_body(response).await;
    if status != StatusCode::OK {
        assert!(!body.contains(PHONE), "a refused read leaked the value");
        return (status, None);
    }
    let body: serde_json::Value = serde_json::from_str(&body).expect("JSON body");
    let phone = body["properties"]
        .as_array()
        .expect("properties list")
        .iter()
        .find(|property| property["definition"]["id"] == phone_id.to_string())
        .map(|property| property["value"].clone());
    (status, phone)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn contact_properties_follow_crm_record_access(pool: PgPool) -> anyhow::Result<()> {
    let team_id = Uuid::now_v7();
    for user in [OWNER, EDITOR, DENIED, OUTSIDER] {
        insert_user(&pool, user).await?;
    }
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Sales', $2)",
        team_id,
        OWNER,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access)
         VALUES ($1, $2, 'owner', true), ($1, $3, 'member', true), ($1, $4, 'member', false)",
        team_id,
        OWNER,
        EDITOR,
        DENIED,
    )
    .execute(&pool)
    .await?;
    let phone_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_definitions (id, team_id, display_name, data_type, is_multi_select)
         VALUES ($1, $2, 'Phone', 'STRING', false)",
        phone_id,
        team_id,
    )
    .execute(&pool)
    .await?;
    let contact = insert_contact(&pool, team_id, false).await?;
    let archived = insert_contact(&pool, team_id, true).await?;
    let app = contact_router(&pool);
    let phone = serde_json::json!({ "type": "string", "value": PHONE });

    // A member with CRM access edits a visible contact and reads it back.
    assert_eq!(
        set_phone(&app, EDITOR, contact, phone_id, phone.clone()).await,
        StatusCode::NO_CONTENT
    );
    let (status, value) = read_phone(&app, EDITOR, contact, phone_id).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value.expect("Phone is attached")["value"], PHONE);

    // A member without CRM access, and someone outside the team, neither
    // read nor write it.
    for user in [DENIED, OUTSIDER] {
        assert_eq!(
            read_phone(&app, user, contact, phone_id).await,
            (StatusCode::FORBIDDEN, None),
            "{user}"
        );
        assert_eq!(
            set_phone(
                &app,
                user,
                contact,
                phone_id,
                serde_json::json!({ "type": "string", "value": "overwritten" }),
            )
            .await,
            StatusCode::FORBIDDEN,
            "{user}"
        );
    }
    let (_, value) = read_phone(&app, EDITOR, contact, phone_id).await;
    assert_eq!(value.expect("Phone is attached")["value"], PHONE);

    // An archived contact is out of a member's reach; the owner still edits it.
    assert_eq!(
        set_phone(&app, EDITOR, archived, phone_id, phone.clone()).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        read_phone(&app, EDITOR, archived, phone_id).await,
        (StatusCode::FORBIDDEN, None)
    );
    assert_eq!(
        set_phone(&app, OWNER, archived, phone_id, phone).await,
        StatusCode::NO_CONTENT
    );

    // Clearing keeps the property attached without a value.
    assert_eq!(
        set_phone(&app, EDITOR, contact, phone_id, serde_json::Value::Null).await,
        StatusCode::NO_CONTENT
    );
    let (_, value) = read_phone(&app, EDITOR, contact, phone_id).await;
    assert_eq!(value, Some(serde_json::Value::Null));
    Ok(())
}

/// A shared entity grants no access to another user's property definition or values.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn personal_property_values_require_definition_access(pool: PgPool) -> anyhow::Result<()> {
    use activity_core::property_visibility::ActivityPropertyVisibility;
    use entity_access_core::models::EntityType;
    use macro_user_id::cowlike::CowLike;
    use macro_user_id::user_id::MacroUserIdStr;
    use properties_core::model::{EditReceipt, EntityPropertyOptionUpdate, ViewReceipt};
    use properties_core::ports::{MockNotificationService, MockPermissionService};
    use properties_core::{PropertiesErr, PropertiesService};
    use properties_types::api::SetPropertyValue;
    use properties_types::service::property_value::PropertyValue;

    let team = Uuid::now_v7();
    for user in [OWNER, EDITOR] {
        insert_user(&pool, user).await?;
    }
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Shared workspace', $2)",
        team,
        OWNER,
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role, crm_access)
         VALUES ($1, $2, 'owner', true), ($1, $3, 'member', true)",
        team,
        OWNER,
        EDITOR,
    )
    .execute(&pool)
    .await?;
    let text = Uuid::now_v7();
    let select = Uuid::now_v7();
    let shared = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_definitions (id, user_id, team_id, display_name, data_type, is_multi_select)
         VALUES ($1, $4, NULL, 'Personal note', 'STRING', false),
                ($2, $4, NULL, 'Personal choices', 'SELECT_STRING', true),
                ($3, NULL, $5, 'Shared note', 'STRING', false)",
        text,
        select,
        shared,
        OWNER,
        team,
    )
    .execute(&pool)
    .await?;
    let option = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO property_options (id, property_definition_id, display_order, string_value)
         VALUES ($1, $2, 0, 'Private choice')",
        option,
        select,
    )
    .execute(&pool)
    .await?;
    let contact = insert_contact(&pool, team, false).await?.to_string();
    let document = Uuid::now_v7().to_string();
    let task = Uuid::now_v7().to_string();
    for id in [&document, &task] {
        sqlx::query!(
            r#"INSERT INTO "Document" (id, name, "fileType", owner)
               VALUES ($1, 'Shared record', 'md', $2)"#,
            id,
            OWNER,
        )
        .execute(&pool)
        .await?;
    }
    sqlx::query!(
        "INSERT INTO document_sub_type (document_id, sub_type) VALUES ($1, 'task')",
        task,
    )
    .execute(&pool)
    .await?;
    let service = PropertiesServiceImpl::new(
        PropertiesPgRepo::new(pool.clone()),
        None::<MockPermissionService>,
        None::<MockNotificationService>,
    );
    let owner = MacroUserIdStr::parse_from_str(OWNER)?.into_owned();
    let teammate = MacroUserIdStr::parse_from_str(EDITOR)?.into_owned();
    // Historical values use the same current definition policy, independently
    // of access to the record that holds the event.
    for (viewer, expected) in [
        (&owner, vec![text, select, shared]),
        (&teammate, vec![shared]),
    ] {
        let visible = service
            .visible_properties(
                Some(&model_owner::Owner::User(viewer.clone())),
                &[text, select, shared, Uuid::nil()],
            )
            .await
            .map_err(anyhow::Error::msg)?;
        assert_eq!(visible, expected.into_iter().collect());
    }
    let team_visible = service
        .visible_properties(
            Some(&model_owner::Owner::Team(team)),
            &[text, select, shared],
        )
        .await
        .map_err(anyhow::Error::msg)?;
    assert_eq!(team_visible, [shared].into_iter().collect());
    assert!(
        service
            .visible_properties(None, &[text, select, shared])
            .await
            .map_err(anyhow::Error::msg)?
            .is_empty()
    );
    for (id, kind) in [
        (&contact, EntityType::CrmContact),
        (&document, EntityType::Document),
        (&task, EntityType::Document),
    ] {
        let owner_edit =
            EditReceipt::dangerously_assert_authenticated_user(owner.clone(), id, kind);
        let owner_view =
            ViewReceipt::dangerously_assert_authenticated_user(owner.clone(), id, kind);
        let teammate_edit =
            EditReceipt::dangerously_assert_authenticated_user(teammate.clone(), id, kind);
        let teammate_view =
            ViewReceipt::dangerously_assert_authenticated_user(teammate.clone(), id, kind);
        for (definition, value) in [
            (
                text,
                SetPropertyValue::String {
                    value: "private value".into(),
                },
            ),
            (
                select,
                SetPropertyValue::MultiSelectOption {
                    option_ids: vec![option],
                },
            ),
            (
                shared,
                SetPropertyValue::String {
                    value: "shared value".into(),
                },
            ),
        ] {
            service
                .set_entity_property(&owner_edit, definition, Some(value))
                .await?;
        }
        let owner_properties = service
            .get_entity_properties_with_definitions(&owner_view)
            .await?;
        assert_eq!(owner_properties.len(), 3);
        let private_assignment = owner_properties
            .iter()
            .find(|p| p.definition.id == text)
            .unwrap()
            .property
            .id;
        let teammate_properties = service
            .get_entity_properties_with_definitions(&teammate_view)
            .await?;
        assert_eq!(
            teammate_properties.len(),
            1,
            "personal values leaked on {kind:?}"
        );
        assert_eq!(teammate_properties[0].definition.id, shared);
        for receipts in [
            vec![owner_view.clone(), teammate_view.clone()],
            vec![teammate_view.clone(), owner_view.clone()],
        ] {
            let bulk = service
                .get_bulk_entity_properties(&receipts, vec![])
                .await?;
            let row = bulk.values().next().unwrap();
            assert_eq!(
                row.len(),
                1,
                "duplicate targets must intersect viewer scopes"
            );
            assert_eq!(row[0].definition.id, shared);
        }
        let same_viewer = service
            .get_bulk_entity_properties(&[owner_view.clone(), owner_view.clone()], vec![])
            .await?;
        assert_eq!(same_viewer.values().next().unwrap().len(), 3);

        let tool_properties = service.get_entity_properties(&teammate_view).await?;
        assert_eq!(tool_properties.len(), 1);
        assert_eq!(tool_properties[0].property_definition_id, shared);
        for requested in [vec![], vec![text, select, shared]] {
            let bulk = service
                .get_bulk_entity_properties(&[teammate_view.clone()], requested)
                .await?;
            assert_eq!(bulk.values().next().unwrap().len(), 1);
            assert_eq!(bulk.values().next().unwrap()[0].definition.id, shared);
        }
        assert_eq!(
            service.get_property_value(&teammate_view, text).await?,
            None
        );
        assert_eq!(
            service.get_property_value(&teammate_view, select).await?,
            None
        );
        let values = service
            .get_property_values(&teammate_view, &[text, select, shared])
            .await?;
        assert_eq!(values.len(), 1);
        assert_eq!(
            values.get(&shared),
            Some(&PropertyValue::Str("shared value".into()))
        );

        // Every public mutation must reject the private definition before writing.
        let denied = [
            service
                .set_entity_property(
                    &teammate_edit,
                    text,
                    Some(SetPropertyValue::String {
                        value: "overwritten".into(),
                    }),
                )
                .await
                .map(|_| ()),
            service
                .set_entity_property(&teammate_edit, select, None)
                .await
                .map(|_| ()),
            service
                .add_entity_property_option(&teammate_edit, select, option)
                .await,
            service
                .remove_entity_property_option(&teammate_edit, select, option)
                .await,
            service
                .bulk_update_entity_property_options(
                    &teammate_edit,
                    vec![EntityPropertyOptionUpdate {
                        property_definition_id: select,
                        add_option_ids: vec![],
                        remove_option_ids: vec![option],
                    }],
                )
                .await
                .map(|_| ()),
            service
                .delete_entity_property(&teammate_edit, private_assignment)
                .await,
            service.delete_entity_properties(&teammate_edit).await,
        ];
        for result in denied {
            assert!(matches!(result, Err(PropertiesErr::NotFound)));
        }
        let cross_entity = service
            .bulk_update_entities_property_options(
                &[teammate_edit.clone()],
                select,
                vec![],
                vec![option],
            )
            .await?;
        assert!(matches!(
            cross_entity[0],
            properties_core::model::EntityOptionUpdateOutcome::Failed { .. }
        ));
        let invalid_private_delta = service
            .bulk_update_entities_property_options(
                &[teammate_edit.clone()],
                select,
                vec![Uuid::now_v7()],
                vec![],
            )
            .await?;
        assert!(
            matches!(&invalid_private_delta[0], properties_core::model::EntityOptionUpdateOutcome::Failed { message } if message == &PropertiesErr::NotFound.to_string())
        );

        assert_eq!(
            service.get_property_value(&owner_view, text).await?,
            Some(PropertyValue::Str("private value".into()))
        );
        assert_eq!(
            service.get_property_value(&owner_view, select).await?,
            Some(PropertyValue::SelectOption(vec![option]))
        );

        service
            .set_entity_property(
                &owner_edit,
                text,
                Some(SetPropertyValue::String {
                    value: "owner edit".into(),
                }),
            )
            .await?;
        service
            .remove_entity_property_option(&owner_edit, select, option)
            .await?;
        service
            .add_entity_property_option(&owner_edit, select, option)
            .await?;
        service
            .set_entity_property(
                &teammate_edit,
                shared,
                Some(SetPropertyValue::String {
                    value: "team edit".into(),
                }),
            )
            .await?;
        assert_eq!(
            service.get_property_value(&owner_view, text).await?,
            Some(PropertyValue::Str("owner edit".into()))
        );
        assert_eq!(
            service.get_property_value(&owner_view, shared).await?,
            Some(PropertyValue::Str("team edit".into()))
        );
    }

    // The real HTTP boundary mints CRM receipts and applies the same rule.
    let app = contact_router(&pool);
    let contact_id = Uuid::parse_str(&contact)?;
    assert_eq!(
        read_phone(&app, EDITOR, contact_id, text).await,
        (StatusCode::OK, None)
    );
    assert_eq!(
        set_phone(
            &app,
            EDITOR,
            contact_id,
            text,
            serde_json::json!({"type":"string","value":"denied"})
        )
        .await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        read_phone(&app, OWNER, contact_id, text).await.1.unwrap()["value"],
        "owner edit"
    );
    Ok(())
}
