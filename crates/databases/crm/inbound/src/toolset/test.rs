use ai_toolset::schema::generate_validated_input_schema;

use super::{
    AddCompanyDomain, CreateCompany, CreateContact, GetCompany, RemoveCompanyDomain, crm_error,
};
use crm_core::model::{CompanyDomainHolder, CrmError};

#[test]
fn get_company_schema_describes_omitted_frozen_deal_fields() {
    let validated = generate_validated_input_schema::<GetCompany>().expect("valid schema");
    assert_eq!(validated.name, "GetCompany");
    assert!(
        validated
            .description
            .contains("system Stage, Owner, Revenue and team single-select Deal Stage"),
        "expected GetCompany description to name the exact frozen deal-field set: {}",
        validated.description
    );
    assert!(
        validated.description.contains("do not try to set them"),
        "expected GetCompany description to retain write-freeze warning: {}",
        validated.description
    );
}

#[test]
fn create_tools_have_valid_schemas() {
    let company = generate_validated_input_schema::<CreateCompany>().expect("valid schema");
    assert_eq!(company.name, "CreateCompany");
    let contact = generate_validated_input_schema::<CreateContact>().expect("valid schema");
    assert_eq!(contact.name, "CreateContact");
}

#[test]
fn domain_tools_have_valid_schemas() {
    let add = generate_validated_input_schema::<AddCompanyDomain>().expect("valid schema");
    assert_eq!(add.name, "AddCompanyDomain");
    let remove = generate_validated_input_schema::<RemoveCompanyDomain>().expect("valid schema");
    assert_eq!(remove.name, "RemoveCompanyDomain");
}

#[test]
fn a_domain_conflict_names_the_company_holding_it() {
    let holder = uuid::Uuid::now_v7();
    let description = crm_error(CrmError::CompanyDomainTaken(Some(CompanyDomainHolder {
        company_id: holder,
        name: Some("Example".into()),
        hidden: false,
        private_owner: None,
    })))
    .description;
    assert!(description.contains("Example"), "{description}");
    assert!(description.contains(&holder.to_string()), "{description}");
    assert!(
        !description.to_lowercase().contains("remove"),
        "{description}"
    );
}

#[test]
fn a_domain_held_out_of_sight_promises_no_restore() {
    for error in [
        CrmError::CompanyDomainTaken(None),
        CrmError::CompanyAlreadyExistsForTeam,
    ] {
        let description = crm_error(error).description.to_lowercase();
        for promise in ["archived", "restore"] {
            assert!(!description.contains(promise), "{description}");
        }
    }
}

#[test]
fn creation_conflicts_explain_what_to_change() {
    for (error, expected) in [
        (CrmError::CompanyAlreadyExistsForTeam, "already tracks"),
        (
            CrmError::ContactAlreadyExistsForCompany,
            "already has a contact",
        ),
        (CrmError::CrmDisabledForTeam, "turned off"),
    ] {
        let description = crm_error(error).description;
        assert!(description.contains(expected), "{description}");
    }
}

fn company(id: u128, name: &str, domain: &str) -> crm_core::model::CrmCompanyForSoup {
    let id = uuid::Uuid::from_u128(id);
    let at = chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap();
    crm_core::model::CrmCompanyForSoup {
        company: crm_core::model::CrmCompany {
            id,
            team_id: uuid::Uuid::from_u128(99),
            email_sync: true,
            hidden: false,
            created_at: at,
            updated_at: at,
            domains: vec![crm_core::model::CrmDomain {
                id: uuid::Uuid::now_v7(),
                company_id: id,
                domain: domain.to_owned(),
                created_at: at,
            }],
        },
        name: Some(name.to_owned()),
        description: None,
        icon_url: None,
        custom_logo_file_id: None,
        viewed_at: None,
        private: false,
    }
}

#[test]
fn list_companies_search_matches_a_pasted_website_by_its_host() {
    let all = || {
        vec![
            company(1, "Acme", "acme.example"),
            company(2, "Bolt", "bolt.example"),
        ]
    };
    for (search, expected) in [
        (
            Some("https://www.ACME.example/pricing?ref=ad"),
            vec![uuid::Uuid::from_u128(1)],
        ),
        (Some("bolt"), vec![uuid::Uuid::from_u128(2)]),
        (
            Some("  "),
            vec![uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)],
        ),
        (
            None,
            vec![uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)],
        ),
    ] {
        let mut companies = all();
        super::list_companies::retain_search(&mut companies, search);
        assert_eq!(
            companies.iter().map(|c| c.company.id).collect::<Vec<_>>(),
            expected,
            "{search:?}"
        );
    }
}

#[test]
fn company_logo_request_schema_and_parser_reject_extra_fields() {
    use crate::company_logo::SetCompanyLogoRequest;
    use utoipa::PartialSchema;
    let schema = serde_json::to_value(SetCompanyLogoRequest::schema()).unwrap();
    let variants = schema["oneOf"].as_array().unwrap();
    assert_eq!(variants.len(), 3);
    for variant in variants {
        assert_eq!(variant["additionalProperties"], false);
    }
    for request in [
        serde_json::json!({"source": "file", "fileId": "00000000-0000-0000-0000-000000000077"}),
        serde_json::json!({"source": "public_url", "url": "https://example.com/logo.png"}),
        serde_json::json!({"source": "automatic"}),
    ] {
        assert!(serde_json::from_value::<SetCompanyLogoRequest>(request.clone()).is_ok());
        let mut invalid = request;
        invalid["unexpected"] = serde_json::json!(true);
        assert!(serde_json::from_value::<SetCompanyLogoRequest>(invalid).is_err());
    }
}

#[tokio::test]
async fn an_archived_company_refusal_says_who_can_restore() {
    use axum::{body::to_bytes, http::StatusCode, response::IntoResponse};

    // A member can't restore their own archived private company and no other
    // admin sees it, so the refusal states the rule instead of asking for a restore.
    let response = crate::axum_router::CrmHttpError::from(CrmError::CompanyHidden).into_response();
    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let message = body["message"].as_str().unwrap_or_default();
    assert!(message.contains("only by its owner"), "{message}");
    assert_eq!(message, crm_error(CrmError::CompanyHidden).description);
}

#[test]
fn upstream_errors_map_to_gateway_status_and_preserve_retry_after() {
    use axum::{http::StatusCode, response::IntoResponse};
    use upstream_error::{UpstreamError, UpstreamFailure};

    let unavailable = crate::axum_router::CrmHttpError::from(CrmError::Upstream(UpstreamError {
        service: "The logo image host",
        failure: UpstreamFailure::Unavailable,
    }))
    .into_response();
    assert_eq!(unavailable.status(), StatusCode::SERVICE_UNAVAILABLE);

    let throttled = crate::axum_router::CrmHttpError::from(CrmError::Upstream(UpstreamError {
        service: "The logo image host",
        failure: UpstreamFailure::RateLimited {
            retry_after: Some(std::time::Duration::from_secs(12)),
        },
    }))
    .into_response();
    assert_eq!(throttled.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        throttled.headers().get(axum::http::header::RETRY_AFTER),
        Some(&axum::http::HeaderValue::from_static("12"))
    );

    let invalid = crate::axum_router::CrmHttpError::from(CrmError::Upstream(UpstreamError {
        service: "The logo image host",
        failure: UpstreamFailure::InvalidResponse,
    }))
    .into_response();
    assert_eq!(invalid.status(), StatusCode::BAD_GATEWAY);

    let tool_err = crm_error(CrmError::Upstream(UpstreamError {
        service: "The logo image host",
        failure: UpstreamFailure::Unavailable,
    }));
    assert!(tool_err.description.contains("unavailable"));
}

#[tokio::test]
async fn phone_rollout_refusals_carry_a_code_the_app_can_tell_from_lost_access() {
    use crate::axum_router::contact_phones::ContactPhonesHttpError;
    use axum::{http::StatusCode, response::IntoResponse};

    async fn answer(error: CrmError) -> (StatusCode, serde_json::Value) {
        let response = ContactPhonesHttpError::from(error).into_response();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, serde_json::from_slice(&body).expect("json body"))
    }

    let (status, body) = answer(CrmError::ContactPhonesAvailabilityUnknown).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["code"], "contact_phones_availability_unknown");

    let (status, body) = answer(CrmError::ContactPhonesUnavailable).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["code"], "contact_phones_unavailable");

    let (status, body) = answer(CrmError::AccessDenied).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body.get("code").is_none());

    let tool_err = crm_error(CrmError::ContactPhonesAvailabilityUnknown);
    assert!(tool_err.description.contains("try again"));
}
