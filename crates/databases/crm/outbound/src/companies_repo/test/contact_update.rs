use super::helpers::*;
use crate::{companies_repo::CompaniesRepositoryImpl, no_op_resolver::NoOpCompanyMetadataResolver};
use crm_core::{
    companies_repo::CompaniesRepository,
    contact_update::ContactFieldUpdate,
    model::CrmError,
    record_visibility::PrivateRecordEligibility,
    service::{CrmService, CrmServiceImpl},
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;
use {entity_access_core::models::EditAccessLevel, entity_access_core::models::TeamRole};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn edits_preserve_contact_identity_history_archive_and_sources(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let other = insert_company(&pool, team, true, &["example.org"]).await?;
    let link = insert_email_link(&pool, "macro|owner@example.com", "owner@example.com").await?;
    let id = insert_contact_with_source(&pool, company, "person@example.com", link).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_contact_hidden_for_viewer(&team, &id, true, None)
        .await?;
    // A contact added by name alone holds no address.
    sqlx::query!("UPDATE crm_contacts SET email = NULL WHERE id = $1", id)
        .execute(&pool)
        .await?;
    sqlx::query!("DELETE FROM crm_contact_emails WHERE contact_id = $1", id)
        .execute(&pool)
        .await?;
    let before = repo
        .get_contact_for_team_for_viewer(&team, &id, true, None)
        .await?
        .unwrap();
    let service = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let access = crate::test_receipts::contact::<EditAccessLevel>(id, team).await;
    let edited = service
        .set_contact_email(&access, &format!(" Contact@{} ", "Gmail.com"))
        .await?;
    assert_eq!(edited.email, Some(format!("contact@{}", "gmail.com")));
    assert_eq!(edited.id, before.id);
    assert_eq!(edited.company_id, before.company_id);
    assert_eq!(edited.first_interaction, before.first_interaction);
    assert_eq!(edited.last_interaction, before.last_interaction);
    assert_eq!(edited.created_at, before.created_at);
    assert!(edited.hidden);
    let moved = service.set_contact_company(&access, other).await?;
    assert_eq!(moved.company_id, Some(other));
    assert_eq!(moved.id, id);
    assert!(moved.hidden);
    assert_eq!(
        service
            .set_contact_email(&access, edited.email.as_deref().unwrap())
            .await?
            .email,
        edited.email
    );
    // Choosing another primary keeps the previous address on the contact.
    let changed = service
        .set_contact_email(&access, "changed@example.net")
        .await?;
    assert_eq!(changed.email.as_deref(), Some("changed@example.net"));
    assert_eq!(
        changed.emails,
        [
            "changed@example.net".to_owned(),
            edited.email.clone().unwrap()
        ]
    );
    assert_eq!(changed.id, id);
    let row = sqlx::query!(
        "SELECT team_id, manually_created FROM crm_contacts WHERE id = $1",
        id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(row.team_id, team);
    assert!(row.manually_created);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_contact_sources WHERE contact_id = $1",
            id
        )
        .fetch_one(&pool)
        .await?,
        Some(1)
    );
    repo.depopulate_link_in_team(&team, &link).await?;
    assert!(
        repo.get_contact_for_team_for_viewer(&team, &id, true, None)
            .await?
            .is_some()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn edits_reject_duplicate_addresses_without_merging(pool: PgPool) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let id = insert_contact(&pool, company, "first@example.com").await?;
    let other = insert_company(&pool, team, true, &["example.org"]).await?;
    let duplicate = insert_contact(&pool, other, "second@example.com").await?;
    sqlx::query!("UPDATE crm_contacts SET email = NULL WHERE id = $1", id)
        .execute(&pool)
        .await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let error = repo
        .update_contact_for_viewer(
            &team,
            &id,
            &ContactFieldUpdate::Email("second@example.com".into()),
            false,
            None,
            false,
        )
        .await;
    assert!(matches!(error, Err(CrmError::ContactAlreadyExistsForTeam)));
    assert_eq!(
        repo.get_contact_for_team_for_viewer(&team, &id, false, None)
            .await?
            .unwrap()
            .email
            .as_deref(),
        None
    );
    assert!(
        repo.get_contact_for_team_for_viewer(&team, &duplicate, false, None)
            .await?
            .is_some()
    );
    repo.set_contact_hidden_for_viewer(&team, &duplicate, true, None)
        .await?;
    assert!(
        matches!(repo.update_contact_for_viewer(&team, &id, &ContactFieldUpdate::Email("second@example.com".into()), false, None, false).await, Err(CrmError::InvalidRequest(message)) if message == "contact change unavailable")
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn edits_enforce_team_visibility_without_requiring_consent(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let foreign_team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    seed_team(&pool, foreign_team, "macro|other@example.org").await?;
    enable_crm_for_team(&pool, team).await?;
    enable_crm_for_team(&pool, foreign_team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let foreign_company = insert_company(&pool, foreign_team, true, &["example.org"]).await?;
    let id = insert_contact(&pool, company, &format!("person@{}", "gmail.com")).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let error = repo
        .update_contact_for_viewer(
            &foreign_team,
            &id,
            &ContactFieldUpdate::Email("new@example.com".into()),
            true,
            None,
            false,
        )
        .await;
    assert!(matches!(error, Err(CrmError::ContactNotFoundForTeam)));
    let error = repo
        .update_contact_for_viewer(
            &team,
            &id,
            &ContactFieldUpdate::Company(foreign_company),
            true,
            None,
            false,
        )
        .await;
    assert!(matches!(error, Err(CrmError::CompanyNotFoundForTeam)));
    repo.set_contact_hidden_for_viewer(&team, &id, true, None)
        .await?;
    let service = CrmServiceImpl::new(repo.clone(), NoOpCompanyMetadataResolver);
    let member =
        crate::test_receipts::contact_with_role::<EditAccessLevel>(id, team, TeamRole::Member)
            .await;
    assert!(matches!(
        service.set_contact_email(&member, "new@example.com").await,
        Err(CrmError::ContactNotFoundForTeam)
    ));
    let owner = crate::test_receipts::contact::<EditAccessLevel>(id, team).await;
    assert!(matches!(
        service.set_contact_email(&owner, "invalid").await,
        Err(CrmError::InvalidRequest(_))
    ));
    // The retired flag stays false; ordinary manual edits still work without
    // an email link or contribution consent.
    assert!(
        !sqlx::query_scalar!(
            "SELECT crm_enabled FROM team_crm_settings WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?
    );
    let unchanged = service.set_contact_company(&owner, company).await?;
    assert_eq!(unchanged.company_id, Some(company));
    assert!(unchanged.hidden);
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT COUNT(*) FROM crm_email_consent WHERE team_id = $1",
            team
        )
        .fetch_one(&pool)
        .await?,
        Some(0)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn moving_cannot_reveal_a_contact_below_an_archived_company(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let destination = insert_company(&pool, team, true, &["example.org"]).await?;
    let id = insert_contact(&pool, company, &format!("person@{}", "gmail.com")).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    repo.set_company_hidden_for_viewer(&team, &destination, true, None)
        .await?;
    assert!(matches!(
        repo.update_contact_for_viewer(
            &team,
            &id,
            &ContactFieldUpdate::Company(destination),
            true,
            None,
            false
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));
    repo.set_company_hidden_for_viewer(&team, &company, true, None)
        .await?;
    repo.set_contact_hidden_for_viewer(&team, &id, false, None)
        .await?;
    assert!(matches!(
        repo.update_contact_for_viewer(
            &team,
            &id,
            &ContactFieldUpdate::Company(destination),
            true,
            None,
            false
        )
        .await,
        Err(CrmError::CompanyHidden)
    ));
    assert_eq!(
        repo.get_contact_for_team_for_viewer(&team, &id, true, None)
            .await?
            .unwrap()
            .company_id,
        Some(company)
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn single_and_bulk_teardown_keep_company_before_source_lock_order(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let link = insert_email_link(&pool, "macro|owner@example.com", "owner@example.com").await?;
    let id = insert_contact_with_source(&pool, company, "person@example.com", link).await?;
    let gate = std::sync::Arc::new(super::ContactWriteGate::default());
    let mut single_repo = CompaniesRepositoryImpl::new(pool.clone());
    single_repo.after_depopulate_source = Some(gate.clone());
    let single = tokio::spawn(async move {
        single_repo
            .depopulate_contact(&team, &link, "example.com", "person@example.com")
            .await
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), gate.entered.notified()).await?;
    // A source deletion must already hold the parent company lock. Otherwise
    // bulk teardown could take that lock and wait for this uncommitted source.
    let locked = sqlx::query!(
        "SELECT id FROM crm_companies WHERE id = $1 FOR UPDATE NOWAIT",
        company
    )
    .fetch_optional(&pool)
    .await;
    let parent_is_locked = locked.as_ref().is_err_and(|error| {
        error
            .as_database_error()
            .is_some_and(|db| db.code().as_deref() == Some("55P03"))
    });
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let bulk_repo = repo.clone();
    let bulk = tokio::spawn(async move { bulk_repo.depopulate_link_in_team(&team, &link).await });
    gate.resume.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        single.await??;
        bulk.await??;
        anyhow::Ok(())
    })
    .await??;
    assert!(
        parent_is_locked,
        "source deletion must hold its company lock"
    );
    assert!(
        repo.get_contact_for_team_for_viewer(&team, &id, true, None)
            .await?
            .is_none()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn any_contact_without_a_company_links_but_only_personal_ones_switch(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let company = insert_company(&pool, team, true, &["example.com"]).await?;
    let other = insert_company(&pool, team, true, &["example.net"]).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    for domain in [
        None,
        Some("example.com"),
        Some("github.com"),
        Some("mailinator.com"),
    ] {
        let email = domain.map(|domain| format!("contact@{domain}"));
        let contact = repo
            .create_contact_for_team(&team, email.as_deref(), "Contact", chrono::Utc::now())
            .await?;
        assert_eq!(
            repo.update_contact_for_viewer(
                &team,
                &contact.id,
                &ContactFieldUpdate::Company(company),
                true,
                None,
                false,
            )
            .await?
            .company_id,
            Some(company),
            "{domain:?}"
        );
        assert!(
            matches!(
                repo.update_contact_for_viewer(
                    &team,
                    &contact.id,
                    &ContactFieldUpdate::Company(other),
                    true,
                    None,
                    false,
                )
                .await,
                Err(CrmError::InvalidRequest(_))
            ),
            "{domain:?}"
        );
    }
    for domain in ["gmail.com", "outlook.com", "icloud.com"] {
        let email = format!("contact@{domain}");
        let contact = repo
            .create_contact_for_team(&team, Some(&email), "Contact", chrono::Utc::now())
            .await?;
        for destination in [company, other] {
            assert_eq!(
                repo.update_contact_for_viewer(
                    &team,
                    &contact.id,
                    &ContactFieldUpdate::Company(destination),
                    true,
                    None,
                    false,
                )
                .await?
                .company_id,
                Some(destination)
            );
        }
    }
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_additions_reject_duplicates_and_apply_each_edit_whole(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    seed_team(&pool, team, "macro|owner@example.com").await?;
    enable_crm_for_team(&pool, team).await?;
    let repo = CompaniesRepositoryImpl::new(pool.clone());
    let first = repo
        .create_contact_for_team(&team, None, "First", chrono::Utc::now())
        .await?;
    let second = repo
        .create_contact_for_team(&team, None, "Second", chrono::Utc::now())
        .await?;
    let edit = ContactFieldUpdate::Email("contact@example.com".into());
    let (a, b) = tokio::join!(
        repo.update_contact_for_viewer(&team, &first.id, &edit, true, None, false),
        repo.update_contact_for_viewer(&team, &second.id, &edit, true, None, false)
    );
    assert_ne!(a.is_ok(), b.is_ok());
    let winner = a.or(b)?;
    let (a, b) = tokio::join!(
        repo.update_contact_for_viewer(&team, &winner.id, &edit, true, None, false),
        repo.update_contact_for_viewer(&team, &winner.id, &edit, true, None, false)
    );
    assert!(a.is_ok() && b.is_ok());
    let loser = if winner.id == first.id {
        second.id
    } else {
        first.id
    };
    let edit_a = ContactFieldUpdate::Email("a@example.com".into());
    let edit_b = ContactFieldUpdate::Email("b@example.com".into());
    let (a, b) = tokio::join!(
        repo.update_contact_for_viewer(&team, &loser, &edit_a, true, None, false),
        repo.update_contact_for_viewer(&team, &loser, &edit_b, true, None, false)
    );
    // Each edit is applied whole, one after the other: the contact holds
    // both addresses and the later edit chose the primary.
    assert!(a.is_ok() && b.is_ok());
    let mut held = repo
        .get_contact_for_team_for_viewer(&team, &loser, true, None)
        .await?
        .unwrap()
        .emails;
    held.sort();
    assert_eq!(held, ["a@example.com", "b@example.com"]);
    let foreign = Uuid::now_v7();
    seed_team(&pool, foreign, "macro|other@example.org").await?;
    enable_crm_for_team(&pool, foreign).await?;
    let foreign_contact = repo
        .create_contact_for_team(&foreign, None, "Other", chrono::Utc::now())
        .await?;
    assert!(
        repo.update_contact_for_viewer(&foreign, &foreign_contact.id, &edit, true, None, false)
            .await
            .is_ok()
    );
    Ok(())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn moving_a_team_contact_under_a_private_company_advances_team_visibility_revision(
    pool: PgPool,
) -> anyhow::Result<()> {
    let team = Uuid::now_v7();
    let owner = "macro|owner@example.com";
    let member = "macro|member@example.com";
    seed_team(&pool, team, owner).await?;
    let member_uid = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ($1, $2, 'member@example.com', $3)",
    )
    .bind(member_uid)
    .bind(member)
    .bind(format!("cus_{member_uid}"))
    .execute(&pool)
    .await?;
    sqlx::query(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, 'member@example.com', $2)"#,
    )
    .bind(member)
    .bind(member_uid)
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO team_user (team_id, user_id, team_role)
         VALUES ($1, $2, 'owner'), ($1, $3, 'member')",
    )
    .bind(team)
    .bind(owner)
    .bind(member)
    .execute(&pool)
    .await?;
    enable_crm_for_team(&pool, team).await?;

    let team_company_a = insert_company(&pool, team, true, &["team-a.example.com"]).await?;
    let team_company_b = insert_company(&pool, team, true, &["team-b.example.com"]).await?;
    let private_company = insert_company(&pool, team, true, &["private-co.example.com"]).await?;
    sqlx::query("UPDATE crm_companies SET visibility = 'private', user_id = $2 WHERE id = $1")
        .bind(private_company)
        .bind(owner)
        .execute(&pool)
        .await?;

    let repo = CompaniesRepositoryImpl::new(pool.clone());
    assert_eq!(
        repo.current_member_authority(owner)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(0)
    );

    let personal_email = format!("person@{}", "gmail.com");
    let contact = repo
        .create_contact_for_team(&team, Some(&personal_email), "Person", chrono::Utc::now())
        .await?;
    // Moving a Team contact between Team companies does not retire team caches.
    repo.update_contact_for_viewer(
        &team,
        &contact.id,
        &ContactFieldUpdate::Company(team_company_a),
        false,
        Some(owner),
        false,
    )
    .await?;
    repo.update_contact_for_viewer(
        &team,
        &contact.id,
        &ContactFieldUpdate::Company(team_company_b),
        false,
        Some(owner),
        false,
    )
    .await?;
    assert_eq!(
        repo.current_member_authority(member)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(0)
    );

    // Non-owner cannot move a Team contact into someone else's private company.
    assert!(matches!(
        repo.update_contact_for_viewer(
            &team,
            &contact.id,
            &ContactFieldUpdate::Company(private_company),
            false,
            Some(member),
            false,
        )
        .await,
        Err(CrmError::CompanyNotFoundForTeam)
    ));
    assert_eq!(
        repo.current_member_authority(member)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(0)
    );

    // Moving a Team person under the owner's private company makes them
    // private, so it needs what making them private directly needs: the
    // rollout and the owner's own session...
    let under_private = ContactFieldUpdate::Company(private_company);
    let move_under_private = |may_change_visibility| {
        repo.update_contact_for_viewer(
            &team,
            &contact.id,
            &under_private,
            false,
            Some(owner),
            may_change_visibility,
        )
    };
    assert!(matches!(
        move_under_private(false).await,
        Err(CrmError::PrivateRecordsUnavailable)
    ));
    // ...and a person the owner added or found in their own mail.
    assert!(matches!(
        move_under_private(true).await,
        Err(CrmError::PrivateRecordRefused(
            PrivateRecordEligibility::NoOwnershipEvidence
        ))
    ));
    // A person a teammate's mail found stays Team.
    let member_link = insert_email_link(&pool, member, "member@example.com").await?;
    let shared = insert_contact_with_source(
        &pool,
        team_company_a,
        &format!("shared@{}", "gmail.com"),
        member_link,
    )
    .await?;
    sqlx::query!(
        "UPDATE crm_contacts SET created_by = $2 WHERE id = $1",
        shared,
        owner
    )
    .execute(&pool)
    .await?;
    let refused = repo
        .update_contact_for_viewer(
            &team,
            &shared,
            &ContactFieldUpdate::Company(private_company),
            false,
            Some(owner),
            true,
        )
        .await;
    assert!(
        matches!(
            refused,
            Err(CrmError::PrivateRecordRefused(
                PrivateRecordEligibility::SharedWithOthers
            ))
        ),
        "{refused:?}"
    );
    let unmoved = sqlx::query_scalar!(
        "SELECT company_id FROM crm_contacts WHERE id = ANY($1) ORDER BY id",
        &[contact.id, shared],
    )
    .fetch_all(&pool)
    .await?;
    assert!(!unmoved.contains(&Some(private_company)));
    assert_eq!(
        repo.current_member_authority(member)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(0)
    );

    // Owner moving a Team contact they added under their private company
    // hides it from teammates and advances the team's visibility_revision in
    // the same tx.
    sqlx::query!(
        "UPDATE crm_contacts SET created_by = $2 WHERE id = $1",
        contact.id,
        owner
    )
    .execute(&pool)
    .await?;
    let moved = move_under_private(true).await?;
    assert_eq!(moved.company_id, Some(private_company));
    assert_eq!(
        repo.current_member_authority(member)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(1)
    );
    // The mover keeps the person, so their own cache doesn't retire.
    assert_eq!(
        repo.current_member_authority(owner)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(0)
    );

    // Moving them out from under it, to a Team company or none, shares them
    // again, so it needs what sharing them directly needs.
    for out in [
        ContactFieldUpdate::Company(team_company_a),
        ContactFieldUpdate::NoCompany,
    ] {
        let refused = repo
            .update_contact_for_viewer(&team, &contact.id, &out, false, Some(owner), false)
            .await;
        assert!(
            matches!(refused, Err(CrmError::PrivateRecordsUnavailable)),
            "{out:?}: {refused:?}"
        );
    }
    let still_private = sqlx::query_scalar!(
        "SELECT company_id FROM crm_contacts WHERE id = $1",
        contact.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(still_private, Some(private_company));

    // Editing a contact that is already hidden under the private company does
    // not bump visibility_revision again.
    let updated_email = format!("updated-person@{}", "gmail.com");
    repo.update_contact_for_viewer(
        &team,
        &contact.id,
        &ContactFieldUpdate::Email(updated_email),
        false,
        Some(owner),
        false,
    )
    .await?;
    assert_eq!(
        repo.current_member_authority(member)
            .await?
            .and_then(|authority| authority.visibility_revision()),
        Some(1)
    );
    Ok(())
}
