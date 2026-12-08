use super::*;

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn private_records_deny_members_admins_and_team_owners_in_every_receipt_path(
    pool: PgPool,
) -> anyhow::Result<()> {
    use crate::pg_access_repo::queries::{crm_batch_access, crm_contact_access, import_access};
    use entity_access_core::models::EntityType;

    let owner = "macro|private@example.com";
    let macro_user = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, 'private', 'private@example.com', 'fixture_private')", macro_user).execute(&pool).await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'private@example.com', $2)"#,
        owner,
        macro_user
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'member')",
        owner,
        TEAM_ALPHA
    )
    .execute(&pool)
    .await?;
    let company = Uuid::now_v7();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    let contact = Uuid::now_v7();
    sqlx::query!("INSERT INTO crm_contacts (id, team_id, company_id, name, first_interaction, last_interaction) VALUES ($1, $2, $3, '[dev-verify] Private person', now(), now())", contact, TEAM_ALPHA, company).execute(&pool).await?;
    let readers = sqlx::query_scalar!(
        "SELECT user_id FROM team_user WHERE team_id = $1 AND user_id <> $2",
        TEAM_ALPHA,
        owner
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(readers.len(), 3);
    let entities = [
        (EntityType::CrmCompany, company.to_string()),
        (EntityType::CrmContact, contact.to_string()),
    ];

    for private in [true, false, true] {
        sqlx::query!(
            "UPDATE crm_companies SET visibility = $2, user_id = $3 WHERE id = $1",
            company,
            if private { "private" } else { "team" },
            owner
        )
        .execute(&pool)
        .await?;
        for reader in &readers {
            let user = MacroUserId::parse_from_str(reader)?.lowercase();
            assert_eq!(
                get_crm_company_access(&pool, &company, &user)
                    .await?
                    .is_some(),
                !private
            );
            assert_eq!(
                crm_contact_access::get_crm_contact_access(&pool, &contact, &user)
                    .await?
                    .is_some(),
                !private
            );
            let visible = crm_batch_access::visible_entities(&pool, reader, &entities).await?;
            assert_eq!(visible.len(), if private { 0 } else { 2 });
            let company_import =
                import_access::import_company_access(&pool, company, reader).await?;
            let contact_import =
                import_access::import_contact_access(&pool, contact, reader).await?;
            assert!(company_import.membership.is_some());
            assert!(contact_import.membership.is_some());
            assert_eq!(company_import.access.is_some(), !private);
            assert_eq!(contact_import.access.is_some(), !private);
        }
        assert_eq!(
            get_team_crm_company_access(&pool, &company, &TEAM_ALPHA)
                .await?
                .is_some(),
            !private
        );
        assert_eq!(
            crm_contact_access::get_team_crm_contact_access(&pool, &contact, &TEAM_ALPHA)
                .await?
                .is_some(),
            !private
        );
        let owner_user = MacroUserId::parse_from_str(owner)?.lowercase();
        assert!(
            get_crm_company_access(&pool, &company, &owner_user)
                .await?
                .is_some()
        );
        assert!(
            crm_contact_access::get_crm_contact_access(&pool, &contact, &owner_user)
                .await?
                .is_some()
        );
    }

    // An explicit person restriction survives restoring the company.
    sqlx::query!(
        "UPDATE crm_contacts SET visibility = 'private', user_id = $2 WHERE id = $1",
        contact,
        owner
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE crm_companies SET visibility = 'team' WHERE id = $1",
        company
    )
    .execute(&pool)
    .await?;
    for reader in &readers {
        let user = MacroUserId::parse_from_str(reader)?.lowercase();
        assert!(
            get_crm_company_access(&pool, &company, &user)
                .await?
                .is_some()
        );
        assert!(
            crm_contact_access::get_crm_contact_access(&pool, &contact, &user)
                .await?
                .is_none()
        );
        assert!(
            import_access::import_contact_access(&pool, contact, reader)
                .await?
                .access
                .is_none()
        );
        let visible = crm_batch_access::visible_entities(&pool, reader, &entities).await?;
        assert_eq!(
            visible,
            [(EntityType::CrmCompany, company.to_string())].into()
        );
    }

    // Owning a private record does not bypass losing CRM access or membership.
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE user_id = $1",
        owner
    )
    .execute(&pool)
    .await?;
    let owner_user = MacroUserId::parse_from_str(owner)?.lowercase();
    assert!(
        crm_contact_access::get_crm_contact_access(&pool, &contact, &owner_user)
            .await?
            .is_none()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../../../fixtures", scripts("user_team"))
)]
async fn member_revocation_and_regrant_apply_to_records_and_recipients(
    pool: PgPool,
) -> anyhow::Result<()> {
    let company = Uuid::now_v7();
    insert_company(&pool, company, TEAM_ALPHA, false).await?;
    let contact = Uuid::now_v7();
    sqlx::query!("INSERT INTO crm_contacts (id, team_id, company_id, name, first_interaction, last_interaction) VALUES ($1, $2, $3, 'Contact', now(), now())", contact, TEAM_ALPHA, company).execute(&pool).await?;
    let member_id = sqlx::query_scalar!(
        "SELECT user_id FROM team_user WHERE team_id = $1 AND team_role = 'member'",
        TEAM_ALPHA
    )
    .fetch_one(&pool)
    .await?;
    let member = MacroUserId::parse_from_str(&member_id)?.lowercase();
    for enabled in [true, false, true] {
        sqlx::query!(
            "UPDATE team_user SET crm_access = $1 WHERE user_id = $2",
            enabled,
            member.as_ref()
        )
        .execute(&pool)
        .await?;
        assert_eq!(
            get_crm_company_access(&pool, &company, &member)
                .await?
                .is_some(),
            enabled
        );
        assert_eq!(
            super::super::super::crm_contact_access::get_crm_contact_access(
                &pool, &contact, &member
            )
            .await?
            .is_some(),
            enabled
        );
        let keys = vec![
            (entity_kind::EntityType::CrmCompany, company.to_string()),
            (entity_kind::EntityType::CrmContact, contact.to_string()),
        ];
        let visible =
            super::super::super::crm_batch_access::visible_entities(&pool, member.as_ref(), &keys)
                .await?;
        assert_eq!(visible.len(), if enabled { 2 } else { 0 });
        let recipients = super::super::super::crm_entity_users::get_crm_entity_users(
            &pool,
            &company,
            entity_kind::EntityType::CrmCompany,
        )
        .await?;
        assert_eq!(
            recipients
                .iter()
                .any(|user| user.as_ref() == member.as_ref()),
            enabled
        );
    }
    sqlx::query!(
        "UPDATE team_user SET crm_access = false WHERE team_id = $1",
        TEAM_ALPHA
    )
    .execute(&pool)
    .await?;
    let administrators = sqlx::query_scalar!(
        "SELECT user_id FROM team_user WHERE team_id = $1 AND team_role IN ('admin', 'owner')",
        TEAM_ALPHA
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(administrators.len(), 2);
    for id in administrators {
        let user = MacroUserId::parse_from_str(&id)?.lowercase();
        assert!(
            get_crm_company_access(&pool, &company, &user)
                .await?
                .is_some()
        );
        assert!(
            super::super::super::crm_contact_access::get_crm_contact_access(&pool, &contact, &user)
                .await?
                .is_some()
        );
    }
    Ok(())
}
