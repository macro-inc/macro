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
    let team = Uuid::new_v4();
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
