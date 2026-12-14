use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::collections::HashSet;

use sqlx::PgPool;
use uuid::Uuid;

use super::{find_existing_signup_account, rekey_unconfirmed_signup};
use crate::macro_user::confirm_macro_user_signup;
use crate::user::create_user::create_user;
use crate::user::get::get_jwt_user_info_by_email;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn create_user_starts_unconfirmed_and_confirm_transitions_once(pool: PgPool) {
    let account_id = Uuid::now_v7();
    let email = "aborted@example.com";

    create_user(
        &pool,
        &account_id.to_string(),
        email,
        email,
        true,
        "cus_aborted",
        Some("cus_aborted"),
        None,
        HashSet::new(),
        false,
    )
    .await
    .unwrap();

    let found = find_existing_signup_account(&pool, "Aborted@Example.com")
        .await
        .unwrap()
        .expect("existing signup account found case-insensitively");
    assert_eq!(found.macro_user_id, account_id);
    assert!(!found.signup_confirmed);
    assert_eq!(found.profile_count, 1);
    assert!(!found.has_merge_request);
    assert!(!found.has_non_cascading_fusionauth_refs);
    let profile = found.profile.expect("profile present");
    assert_eq!(profile.user_id, "macro|aborted@example.com");
    assert!(!profile.is_agent);
    assert!(!profile.is_deactivated);
    assert!(!profile.is_promoted_shared_mailbox);
    assert!(!profile.is_team_agent);
    assert!(profile.is_email_verified);

    let jwt_before = get_jwt_user_info_by_email(&pool, email).await.unwrap();
    assert_eq!(jwt_before.macro_user_id, account_id);
    assert!(!jwt_before.signup_confirmed);

    assert!(
        confirm_macro_user_signup(&pool, &account_id.to_string())
            .await
            .unwrap()
    );
    assert!(
        !confirm_macro_user_signup(&pool, &account_id.to_string())
            .await
            .unwrap()
    );

    let jwt_after = get_jwt_user_info_by_email(&pool, email).await.unwrap();
    assert!(jwt_after.signup_confirmed);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rekey_unconfirmed_signup_cascades_all_fk_tables_and_reconciles_flags(pool: PgPool) {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let email = "retry@example.com";

    let user_id = create_user(
        &pool,
        &old_id.to_string(),
        email,
        email,
        false,
        "cus_retry",
        Some("cus_retry"),
        None,
        HashSet::new(),
        true,
    )
    .await
    .unwrap();

    // Populate every ON UPDATE CASCADE child table of macro_user(id) (other
    // than account_merge_request, which is guarded against adoption).
    sqlx::query!(
        r#"INSERT INTO macro_user_info (macro_user_id, first_name, last_name) VALUES ($1, 'Ada', 'Lovelace')"#,
        old_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let email_link_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO in_progress_email_link (id, email, macro_user_id) VALUES ($1, 'secondary@example.com', $2)"#,
        email_link_id,
        old_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    let user_link_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO in_progress_user_link (id, macro_user_id) VALUES ($1, $2)"#,
        user_link_id,
        old_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let adopted =
        rekey_unconfirmed_signup(&pool, &old_id, &new_id, email, email, &user_id, true, false)
            .await
            .unwrap();
    assert!(adopted);

    let found = find_existing_signup_account(&pool, email)
        .await
        .unwrap()
        .expect("rekeyed account present");
    assert_eq!(found.macro_user_id, new_id);
    assert!(!found.signup_confirmed);
    let profile = found.profile.expect("profile cascaded");
    assert!(!profile.is_agent);
    assert!(profile.is_email_verified);

    let name = sqlx::query!(
        r#"SELECT first_name, last_name FROM macro_user_info WHERE macro_user_id = $1"#,
        new_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(name.first_name.as_deref(), Some("Ada"));
    assert_eq!(name.last_name.as_deref(), Some("Lovelace"));

    let cascaded_email_link = sqlx::query_scalar!(
        r#"SELECT macro_user_id FROM in_progress_email_link WHERE id = $1"#,
        email_link_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cascaded_email_link, new_id);

    let cascaded_user_link = sqlx::query_scalar!(
        r#"SELECT macro_user_id FROM in_progress_user_link WHERE id = $1"#,
        user_link_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cascaded_user_link, new_id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rekey_refuses_when_any_non_cascading_fusionauth_reference_exists(pool: PgPool) {
    // Each case inserts a row into one of the tables holding macro_user.id or
    // fusionauth_user_id without ON UPDATE CASCADE, verifying both detection
    // and refusal inside rekey_unconfirmed_signup.
    enum NonCascadingTable {
        MacroUserVoice,
        EmailLinks,
        EmailLinksHistory,
        EmailMailboxCustodians,
        GithubLinks,
        MicrosoftOauthGrants,
        MicrosoftOauthGrantVersions,
    }

    let cases = [
        ("voice@example.com", NonCascadingTable::MacroUserVoice),
        ("elink@example.com", NonCascadingTable::EmailLinks),
        ("ehist@example.com", NonCascadingTable::EmailLinksHistory),
        (
            "ecust@example.com",
            NonCascadingTable::EmailMailboxCustodians,
        ),
        ("gh@example.com", NonCascadingTable::GithubLinks),
        (
            "msgrant@example.com",
            NonCascadingTable::MicrosoftOauthGrants,
        ),
        (
            "msver@example.com",
            NonCascadingTable::MicrosoftOauthGrantVersions,
        ),
    ];

    for (idx, (email, table)) in cases.into_iter().enumerate() {
        let old_id = Uuid::now_v7();
        let new_id = Uuid::now_v7();
        let user_id = create_user(
            &pool,
            &old_id.to_string(),
            email,
            email,
            true,
            &format!("cus_nc_{idx}"),
            None,
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();

        let old_text = old_id.to_string();
        match table {
            NonCascadingTable::MacroUserVoice => {
                let voice_id = Uuid::now_v7();
                let zeros = format!("[{}]", vec!["0"; 256].join(","));
                sqlx::query("INSERT INTO voice (id, embedding) VALUES ($1, $2::vector)")
                    .bind(voice_id)
                    .bind(&zeros)
                    .execute(&pool)
                    .await
                    .unwrap();
                sqlx::query!(
                    "INSERT INTO macro_user_voice (macro_user_id, voice_id) VALUES ($1, $2)",
                    old_id,
                    voice_id,
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::EmailLinks => {
                sqlx::query!(
                    r#"
                    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
                    VALUES ($1, $2, $3, $4, 'GMAIL', TRUE)
                    "#,
                    Uuid::now_v7(),
                    &user_id,
                    &old_text,
                    email,
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::EmailLinksHistory => {
                sqlx::query!(
                    r#"
                    INSERT INTO email_links_history (id, link_id, fusionauth_user_id, email_address, provider)
                    VALUES ($1, $2, $3, $4, 'GMAIL')
                    "#,
                    Uuid::now_v7(),
                    Uuid::now_v7(),
                    &old_text,
                    email,
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::EmailMailboxCustodians => {
                let link_id = Uuid::now_v7();
                // Insert parent link under a different fusionauth_user_id so only
                // email_mailbox_custodians holds old_id.
                sqlx::query!(
                    r#"
                    INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active)
                    VALUES ($1, $2, 'other-owner', $3, 'GMAIL', TRUE)
                    "#,
                    link_id,
                    &user_id,
                    email,
                )
                .execute(&pool)
                .await
                .unwrap();
                sqlx::query!(
                    r#"
                    INSERT INTO email_mailbox_custodians (link_id, actor_id, fusionauth_user_id, grant_id, grant_generation, granted_scopes)
                    VALUES ($1, $2, $3, $4, 1, ARRAY['email'])
                    "#,
                    link_id,
                    &user_id,
                    &old_text,
                    Uuid::now_v7(),
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::GithubLinks => {
                sqlx::query!(
                    r#"
                    INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id)
                    VALUES ($1, $2, $3, 'gh_user', 12345)
                    "#,
                    Uuid::now_v7(),
                    &user_id,
                    old_id,
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::MicrosoftOauthGrants => {
                sqlx::query!(
                    r#"
                    INSERT INTO microsoft_oauth_grants (
                        fusionauth_user_id, email_address, refresh_token_ciphertext,
                        encrypted_data_key, nonce, encryption_version, kms_key_id,
                        grant_id, generation, revision, scopes
                    )
                    VALUES ($1, $2, $3, $4, $5, 1, 'kms', $6, 1, 1, ARRAY['Mail.Read'])
                    "#,
                    &old_text,
                    email,
                    &[1u8][..],
                    &[1u8][..],
                    &[0u8; 12][..],
                    Uuid::now_v7(),
                )
                .execute(&pool)
                .await
                .unwrap();
            }
            NonCascadingTable::MicrosoftOauthGrantVersions => {
                sqlx::query!(
                    r#"
                    INSERT INTO microsoft_oauth_grant_versions (
                        grant_id, fusionauth_user_id, email_address, refresh_token_ciphertext,
                        encrypted_data_key, nonce, encryption_version, kms_key_id,
                        generation, revision, scopes
                    )
                    VALUES ($1, $2, $3, $4, $5, $6, 1, 'kms', 1, 1, ARRAY['Mail.Read'])
                    "#,
                    Uuid::now_v7(),
                    &old_text,
                    email,
                    &[1u8][..],
                    &[1u8][..],
                    &[0u8; 12][..],
                )
                .execute(&pool)
                .await
                .unwrap();
            }
        }

        let found = find_existing_signup_account(&pool, email)
            .await
            .unwrap()
            .expect("account found");
        assert!(
            found.has_non_cascading_fusionauth_refs,
            "expected non-cascading ref detection for {email}"
        );

        let adopted =
            rekey_unconfirmed_signup(&pool, &old_id, &new_id, email, email, &user_id, true, false)
                .await
                .unwrap();
        assert!(
            !adopted,
            "re-key must refuse when non-cascading ref exists for {email}"
        );

        let still_old = find_existing_signup_account(&pool, email)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(still_old.macro_user_id, old_id);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rekey_unconfirmed_signup_refuses_confirmed_account(pool: PgPool) {
    let old_id = Uuid::now_v7();
    let new_id = Uuid::now_v7();
    let email = "confirmed@example.com";

    let user_id = create_user(
        &pool,
        &old_id.to_string(),
        email,
        email,
        true,
        "cus_confirmed",
        Some("cus_confirmed"),
        None,
        HashSet::new(),
        false,
    )
    .await
    .unwrap();
    confirm_macro_user_signup(&pool, &old_id.to_string())
        .await
        .unwrap();

    let adopted =
        rekey_unconfirmed_signup(&pool, &old_id, &new_id, email, email, &user_id, true, false)
            .await
            .unwrap();
    assert!(!adopted);

    let found = find_existing_signup_account(&pool, email)
        .await
        .unwrap()
        .expect("confirmed account untouched");
    assert_eq!(found.macro_user_id, old_id);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn find_existing_signup_account_detects_profileless_orphan_macro_user(pool: PgPool) {
    let orphan_id = Uuid::now_v7();
    let email = "orphan@example.com";

    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $2, 'cus_orphan')
        "#,
        orphan_id,
        email,
    )
    .execute(&pool)
    .await
    .unwrap();

    let found = find_existing_signup_account(&pool, email)
        .await
        .unwrap()
        .expect("orphan macro_user found");
    assert_eq!(found.macro_user_id, orphan_id);
    assert!(found.signup_confirmed);
    assert_eq!(found.profile_count, 0);
    assert!(found.profile.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn find_existing_signup_account_flags_protected_accounts(pool: PgPool) {
    let shared_id = Uuid::now_v7();
    let shared_email = "shared@example.com";
    let shared_user_id = format!("macro|{shared_email}");
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)"#,
        shared_id,
        &shared_user_id,
        shared_email,
        format!("cus_shared_{shared_id}"),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        &shared_user_id,
        shared_email,
        shared_id,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO promoted_shared_mailboxes (macro_id) VALUES ($1)"#,
        &shared_user_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let shared = find_existing_signup_account(&pool, shared_email)
        .await
        .unwrap()
        .expect("shared mailbox found");
    assert!(shared.profile.unwrap().is_promoted_shared_mailbox);

    let deactivated_id = Uuid::now_v7();
    let deactivated_email = "deactivated@example.com";
    let deactivated_user_id = format!("macro|{deactivated_email}");
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $3, $4)"#,
        deactivated_id,
        &deactivated_user_id,
        deactivated_email,
        format!("cus_agent_{deactivated_id}"),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent", "deactivatedAt") VALUES ($1, $2, $3, TRUE, now())"#,
        &deactivated_user_id,
        deactivated_email,
        deactivated_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let deactivated = find_existing_signup_account(&pool, deactivated_email)
        .await
        .unwrap()
        .expect("deactivated account found");
    assert!(deactivated.profile.unwrap().is_deactivated);

    let merging_primary = Uuid::now_v7();
    let merging_secondary = Uuid::now_v7();
    for (id, email) in [
        (merging_primary, "primary-merge@example.com"),
        (merging_secondary, "secondary-merge@example.com"),
    ] {
        create_user(
            &pool,
            &id.to_string(),
            email,
            email,
            true,
            &format!("cus_{id}"),
            None,
            None,
            HashSet::new(),
            false,
        )
        .await
        .unwrap();
    }
    sqlx::query!(
        r#"
        INSERT INTO account_merge_request (id, code, macro_user_id, to_merge_macro_user_id)
        VALUES ($1, 'merge-code', $2, $3)
        "#,
        Uuid::now_v7(),
        merging_primary,
        merging_secondary,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        find_existing_signup_account(&pool, "primary-merge@example.com")
            .await
            .unwrap()
            .unwrap()
            .has_merge_request
    );
    assert!(
        find_existing_signup_account(&pool, "secondary-merge@example.com")
            .await
            .unwrap()
            .unwrap()
            .has_merge_request
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn orphan_cleanup_lock_serializes_concurrent_callers_and_releases_on_drop(pool: PgPool) {
    let account_id = Uuid::now_v7();

    let first = super::OrphanCleanupLock::try_acquire(&pool, account_id)
        .await
        .unwrap()
        .expect("first caller acquires lock");

    let second = super::OrphanCleanupLock::try_acquire(&pool, account_id)
        .await
        .unwrap();
    assert!(
        second.is_none(),
        "concurrent caller for the same account must be rejected immediately"
    );

    first.release().await;

    let third = super::OrphanCleanupLock::try_acquire(&pool, account_id)
        .await
        .unwrap()
        .expect("lock available after explicit release");
    // Drop without calling release(): connection detaches and closes so Postgres
    // releases the session advisory lock instead of returning it locked to the pool.
    drop(third);

    // Wait deterministically for PostgreSQL to process the closed socket via a
    // bounded blocking advisory lock on a separate connection before re-acquiring.
    let mut observer_tx = pool.begin().await.unwrap();
    sqlx::query!("SET LOCAL lock_timeout = '5s'")
        .execute(&mut *observer_tx)
        .await
        .unwrap();
    sqlx::query!(
        r#"SELECT pg_advisory_xact_lock(hashtextextended('orphan-signup-cleanup:' || $1::uuid::text, 0))"#,
        account_id,
    )
    .execute(&mut *observer_tx)
    .await
    .expect("PostgreSQL should release session advisory lock after connection drop");
    observer_tx.commit().await.unwrap();

    let fourth = super::OrphanCleanupLock::try_acquire(&pool, account_id)
        .await
        .unwrap()
        .expect("lock available after drop detaches the session");
    fourth.release().await;
}
