use super::requirements::TextOnly;
use super::*;
use {
    crm_core::crm_transfer::CrmTransferRecords, crm_core::crm_transfer::CrmTransferService,
    crm_core::crm_transfer::CrmTransferServiceImpl, crm_core::crm_transfer::CsvInput,
    crm_core::crm_transfer::SkippedRecord,
};

fn reason(skipped: &[SkippedRecord], key: &str) -> String {
    skipped
        .iter()
        .find(|row| row.key == key)
        .map(|row| row.reason.clone())
        .unwrap_or_else(|| panic!("{key} was not refused: {skipped:?}"))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn csv_rows_at_a_teammates_private_company_are_refused_as_at_an_archived_one(pool: PgPool) {
    let Fixture {
        workflows,
        crm,
        access,
        acme,
        ..
    } = fixture(&pool).await;
    let team: Uuid = sqlx::query_scalar("SELECT team_id FROM crm_companies WHERE id = $1")
        .bind(acme)
        .fetch_one(&pool)
        .await
        .unwrap();
    let private = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, custom_name, visibility, user_id, first_interaction, last_interaction)
         VALUES ($1, $2, '[dev-verify] Kept to themselves', 'private', $3, now(), now())",
    )
    .bind(private)
    .bind(team)
    .bind(MEMBER)
    .execute(&pool)
    .await
    .unwrap();
    let archived = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO crm_companies (id, team_id, custom_name, hidden, first_interaction, last_interaction)
         VALUES ($1, $2, '[dev-verify] Archived', true, now(), now())",
    )
    .bind(archived)
    .bind(team)
    .execute(&pool)
    .await
    .unwrap();
    for (company, domain) in [
        (private, "private.example.com"),
        (archived, "archived.example.com"),
    ] {
        sqlx::query("INSERT INTO crm_domains (company_id, team_id, domain) VALUES ($1, $2, $3)")
            .bind(company)
            .bind(team)
            .bind(domain)
            .execute(&pool)
            .await
            .unwrap();
    }
    let owner = viewer(OWNER);
    let people = workflows
        .create(
            &owner,
            NewPipeline {
                name: "Partners".into(),
                record_type: Some(PipelineRecordType::Contact),
                sharing: PipelineSharing::Private,
                stages: Vec::new(),
                fields: Vec::new(),
            },
        )
        .await
        .unwrap()
        .pipeline
        .pipeline
        .id;
    let importer = CrmTransferServiceImpl::new(
        Arc::new(workflows),
        CrmTransferRecords::new(crm, access),
        TextOnly,
    );

    let companies = importer
        .import_companies(
            &owner,
            CsvInput::Text(
                "Company,Domain\n\
                 [dev-verify] withheld,private.example.com\n\
                 [dev-verify] archived,archived.example.com\n\
                 [dev-verify] fresh,fresh.example.com\n"
                    .into(),
            ),
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        (companies.created, companies.existing),
        (1, 0),
        "{companies:?}"
    );
    let withheld = reason(&companies.failed, "private.example.com");
    assert_eq!(withheld, reason(&companies.failed, "archived.example.com"));
    assert!(!withheld.to_lowercase().contains("private"), "{withheld}");

    let contacts = importer
        .import_to_pipeline(
            &owner,
            people,
            CsvInput::Text(
                "Contact,Email\n\
                 [dev-verify] withheld,new-person@private.example.com\n\
                 [dev-verify] archived,new-person@archived.example.com\n\
                 [dev-verify] fresh,new-person@fresh-people.example.com\n"
                    .into(),
            ),
        )
        .await
        .unwrap();
    assert_eq!(
        (contacts.added, contacts.created_records),
        (1, 1),
        "{contacts:?}"
    );
    let withheld = reason(&contacts.unresolved, "new-person@private.example.com");
    assert_eq!(
        withheld,
        reason(&contacts.unresolved, "new-person@archived.example.com")
    );
    assert!(!withheld.to_lowercase().contains("private"), "{withheld}");

    let at_private: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crm_contacts WHERE company_id = $1 OR LOWER(email) LIKE '%@private.example.com'",
    )
    .bind(private)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(at_private, 0);
    let holders: Vec<Uuid> = sqlx::query_scalar(
        "SELECT company_id FROM crm_domains WHERE team_id = $1 AND LOWER(domain) = 'private.example.com'",
    )
    .bind(team)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(holders, [private]);
}
