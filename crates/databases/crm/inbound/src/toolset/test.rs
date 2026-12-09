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
    })))
    .description;
    assert!(description.contains("Example"), "{description}");
    assert!(description.contains(&holder.to_string()), "{description}");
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
        viewed_at: None,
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
