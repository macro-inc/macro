use super::*;

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn assignee_sharing_adds_manageable_collaborators_without_owner_downgrade(
    pool: PgPool,
) -> anyhow::Result<()> {
    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    insert_user(&pool, TEAMMATE).await?;
    let repo = repo(pool.clone());
    let created = repo
        .create(
            create_args(OWNER, "Launch", &[TEAMMATE]),
            share_off(),
            TeamShareCreation::Unshared,
        )
        .await?;

    repo.grant_assignees(created.id, vec![user(OWNER), user(MEMBER)])
        .await?;
    repo.grant_assignees(created.id, vec![user(MEMBER)]).await?;

    let detail = repo.get_detail(created.id).await?.expect("project exists");
    assert_eq!(detail.member_ids.len(), 2);
    assert!(detail.member_ids.contains(&user(MEMBER)));
    assert!(detail.member_ids.contains(&user(TEAMMATE)));
    assert_eq!(
        initiative_access(&pool, created.id, MEMBER).await?,
        Some("edit".into())
    );
    assert_eq!(
        initiative_access(&pool, created.id, OWNER).await?,
        Some("owner".into())
    );

    // Clearing the assignee property sends an empty grant set and keeps the share.
    repo.grant_assignees(created.id, vec![]).await?;
    assert_eq!(
        repo.get_detail(created.id)
            .await?
            .expect("project exists")
            .member_ids,
        detail.member_ids
    );

    // The existing collaborator update is the owner's explicit access-revocation path.
    repo.update(UpdateInitiativeRepoArgs {
        member_ids_removed: vec![user(MEMBER)],
        ..update_args(created.id)
    })
    .await?;
    assert_eq!(
        repo.get_detail(created.id)
            .await?
            .expect("project exists")
            .member_ids,
        vec![user(TEAMMATE)]
    );
    assert_eq!(initiative_access(&pool, created.id, MEMBER).await?, None);
    Ok(())
}

/// A session that may not share assigns only people who already have the
/// access an assignee gets.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_scoped_session_assigns_only_who_already_has_access(pool: PgPool) -> anyhow::Result<()> {
    use agent_attribution::scope::SessionScope;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};

    insert_user(&pool, OWNER).await?;
    insert_user(&pool, MEMBER).await?;
    insert_user(&pool, TEAMMATE).await?;
    let repo = repo(pool.clone());
    let created = repo
        .create(
            create_args(OWNER, "Launch", &[TEAMMATE]),
            share_off(),
            TeamShareCreation::Unshared,
        )
        .await?;
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };

    let refused = scope_attribution(
        no_send,
        repo.grant_assignees(created.id, vec![user(MEMBER)]),
    )
    .await;
    assert!(refused.is_err());
    assert_eq!(initiative_access(&pool, created.id, MEMBER).await?, None);

    scope_attribution(
        no_send,
        repo.grant_assignees(created.id, vec![user(OWNER), user(TEAMMATE)]),
    )
    .await?;
    Ok(())
}
