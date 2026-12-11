use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_thread_revokes_crm_grant_without_revoking_mailbox_ownership(pool: PgPool) {
    let team = setup_shared_team(&pool, true).await;
    let thread = create_thread(&pool, OWNER, "person@client.example.com", &[]).await;
    assert_eq!(
        access_as_requester(&pool, &thread).await,
        Some(AccessLevel::Comment)
    );
    sqlx::query!(
        "INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) SELECT $1, $2, link_id, id FROM email_threads WHERE id = $3",
        team, OWNER, thread
    ).execute(&pool).await.unwrap();
    assert_eq!(access_as_requester(&pool, &thread).await, None);
    let owner = user(OWNER);
    assert_eq!(
        get_thread_access(
            &pool,
            &thread,
            &SourceIds(vec![OWNER.to_string()]),
            Some(&*owner)
        )
        .await
        .unwrap(),
        Some(AccessLevel::Owner)
    );
    sqlx::query!("DELETE FROM crm_email_thread_exclusions WHERE team_id = $1 AND user_id = $2 AND thread_id = $3", team, OWNER, thread).execute(&pool).await.unwrap();
    assert_eq!(
        access_as_requester(&pool, &thread).await,
        Some(AccessLevel::Comment)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn private_record_participant_denies_crm_roles_but_preserves_own_mail(pool: PgPool) {
    let mailbox = "macro|mailbox@example.com";
    let record_owner = "macro|private-owner@example.com";
    let viewers = [
        ("macro|member@example.com", "member"),
        ("macro|admin@example.com", "admin"),
        ("macro|team-owner@example.com", "owner"),
    ];
    for id in [mailbox, record_owner]
        .into_iter()
        .chain(viewers.map(|(id, _)| id))
    {
        insert_user(&pool, id, id.strip_prefix("macro|").unwrap()).await;
    }
    let team = Uuid::now_v7();
    insert_team(&pool, team, viewers[2].0, false).await;
    for id in [mailbox, record_owner] {
        add_team_member(&pool, team, id).await;
    }
    for (id, role) in viewers {
        add_team_user(&pool, team, id, role).await;
    }
    consent_to_email(&pool, team, mailbox).await;
    let company = insert_crm_company(&pool, team, true, false).await;
    insert_crm_contact(&pool, company, "private-person@client.example.com", false).await;
    let thread = create_thread(
        &pool,
        mailbox,
        "public-person@public.example.com",
        &[("private-person@client.example.com", "BCC")],
    )
    .await;
    for private in [false, true] {
        sqlx::query!(
            "UPDATE crm_companies SET visibility = CASE WHEN $2 THEN 'private' ELSE 'team' END, user_id = CASE WHEN $2 THEN $3 ELSE NULL END WHERE id = $1",
            company, private, record_owner,
        ).execute(&pool).await.unwrap();
        for (viewer, _) in viewers {
            let sources = SourceIds(vec![viewer.to_string(), team.to_string()]);
            let viewer = user(viewer);
            let expected = if private {
                None
            } else {
                Some(AccessLevel::Comment)
            };
            assert_eq!(
                get_thread_access(&pool, &thread, &sources, Some(&viewer))
                    .await
                    .unwrap(),
                expected
            );
            let batch = get_threads_access(&pool, &[thread], &sources, &viewer).await;
            assert!(batch.failed.is_empty());
            assert_eq!(batch.levels.get(&thread).copied(), expected);
        }
        let owner = user(mailbox);
        let sources = SourceIds(vec![mailbox.to_string()]);
        assert_eq!(
            get_thread_access(&pool, &thread, &sources, Some(&owner))
                .await
                .unwrap(),
            Some(AccessLevel::Owner)
        );
        let batch = get_threads_access(&pool, &[thread], &sources, &owner).await;
        assert!(batch.failed.is_empty());
        assert_eq!(batch.levels.get(&thread), Some(&AccessLevel::Owner));
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn crm_check_timeout_denies_only_crm_grant_and_keeps_parallel_share(pool: PgPool) {
    let team = setup_shared_team(&pool, true).await;
    let thread = create_thread(&pool, OWNER, "person@client.example.com", &[]).await;
    let requester = user(REQUESTER);
    let sources = SourceIds(vec![REQUESTER.to_string(), team.to_string()]);

    let timeout_crm = |pool: PgPool| -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<bool, sqlx::Error>> + Send>,
    > {
        Box::pin(async move {
            let mut tx = pool.begin().await?;
            sqlx::query!("SET LOCAL statement_timeout = '10ms'")
                .execute(&mut *tx)
                .await?;
            sqlx::query_scalar!("SELECT pg_sleep(0.25) IS NOT NULL")
                .fetch_one(&mut *tx)
                .await?;
            Ok(true)
        })
    };

    // Without a separate share grant, a CRM timeout denies only the CRM grant.
    assert_eq!(
        thread_access_with_crm(
            &pool,
            &thread,
            &sources,
            Some(&*requester),
            PublicLinks::Grant,
            timeout_crm(pool.clone()),
        )
        .await
        .unwrap(),
        None
    );

    // With a direct share grant resolved in parallel, the CRM timeout keeps it.
    insert_entity_access(&pool, thread, REQUESTER, AccessLevel::View).await;
    assert_eq!(
        thread_access_with_crm(
            &pool,
            &thread,
            &sources,
            Some(&*requester),
            PublicLinks::Grant,
            timeout_crm(pool.clone()),
        )
        .await
        .unwrap(),
        Some(AccessLevel::View)
    );

    // Non-timeout database errors still propagate instead of masking failures.
    let db_error = thread_access_with_crm(
        &pool,
        &thread,
        &sources,
        Some(&*requester),
        PublicLinks::Grant,
        Box::pin(async {
            sqlx::query_scalar!("SELECT 1 / $1::int", 0_i32)
                .fetch_one(&pool)
                .await
                .map(|_| true)
        }),
    )
    .await;
    assert!(
        db_error.is_err(),
        "expected non-timeout DB error to propagate"
    );
}

/// One conversation reaches the owner's primary and a consented secondary
/// mailbox. Their exception on the primary copy denies the secondary copy too,
/// in the single and the batch grant; another conversation there stays granted.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn exception_on_the_owners_primary_copy_denies_their_secondary_copy(pool: PgPool) {
    let team = setup_shared_team(&pool, true).await;
    let primary_thread = create_thread(&pool, OWNER, "person@client.example.com", &[]).await;
    let secondary_link = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider) VALUES ($1, $2, $2, 'side@second.example.com', 'GMAIL')",
    )
    .bind(secondary_link)
    .bind(OWNER)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO crm_email_consent (team_id, user_id, owner_kind, link_id, enabled) VALUES ($1, $2, 'member', $3, TRUE)",
    )
    .bind(team)
    .bind(OWNER)
    .bind(secondary_link)
    .execute(&pool)
    .await
    .unwrap();
    let (secondary_copy, other_conversation) = (Uuid::now_v7(), Uuid::now_v7());
    for thread in [secondary_copy, other_conversation] {
        sqlx::query("INSERT INTO email_threads (id, link_id) VALUES ($1, $2)")
            .bind(thread)
            .bind(secondary_link)
            .execute(&pool)
            .await
            .unwrap();
        add_message(
            &pool,
            secondary_link,
            thread,
            "person@client.example.com",
            &[],
        )
        .await;
    }
    for (thread, global_id) in [
        (primary_thread, "<deal@client.example.com>"),
        (secondary_copy, "<deal@client.example.com>"),
        (other_conversation, "<other@client.example.com>"),
    ] {
        sqlx::query("UPDATE email_messages SET global_id = $2 WHERE thread_id = $1")
            .bind(thread)
            .bind(global_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let requester = user(REQUESTER);
    let all = [primary_thread, secondary_copy, other_conversation];
    assert_eq!(
        threads_crm_granted(&pool, &all, &requester)
            .await
            .unwrap()
            .len(),
        3
    );

    sqlx::query(
        "INSERT INTO crm_email_thread_exclusions (team_id, user_id, link_id, thread_id) SELECT $1, $2, link_id, id FROM email_threads WHERE id = $3",
    )
    .bind(team)
    .bind(OWNER)
    .bind(primary_thread)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(access_as_requester(&pool, &secondary_copy).await, None);
    assert_eq!(
        access_as_requester(&pool, &other_conversation).await,
        Some(AccessLevel::Comment)
    );
    assert_eq!(
        threads_crm_granted(&pool, &all, &requester).await.unwrap(),
        vec![other_conversation]
    );
}
