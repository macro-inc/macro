use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::PgGithubPullRequestRepo;
use github_pull_requests_core::{
    models::{
        GitRef, GithubPullRequestLabel, GithubPullRequestReview, GithubPullRequestReviewDecision,
        GithubPullRequestReviewState, GithubPullRequestRow, GithubPullRequestStatus,
        GithubPullRequestUser,
    },
    ports::GithubPullRequestRepository,
};

async fn stored_row(
    pool: &PgPool,
    github_key: &str,
) -> Option<(Option<i64>, String, Option<String>)> {
    sqlx::query_as(
        r#"
        SELECT repository_id, repo, status
        FROM github_pull_request
        WHERE github_key = $1
        "#,
    )
    .bind(github_key)
    .fetch_optional(pool)
    .await
    .expect("row lookup should succeed")
}

fn row(github_key: &str, repository_id: Option<i64>) -> GithubPullRequestRow {
    GithubPullRequestRow {
        review_thread_comments: None,
        review_threads: None,
        review_threads_fetched_at: None,
        review_threads_installation_id: None,
        github_key: github_key.to_string(),
        repository_id,
        number: 7,
        owner: "macro".to_string(),
        repo: "app".to_string(),
        title: Some("Add pull request storage".to_string()),
        status: Some(GithubPullRequestStatus::Open),
        draft: false,
        author_github_user_id: Some("42".to_string()),
        author_login: Some("octocat".to_string()),
        requested_reviewer_github_user_ids: vec!["8".to_string()],
        participant_github_user_ids: vec!["42".to_string(), "8".to_string()],
        github_updated_at: None,
        github_created_at: None,
        requested_reviewers: Vec::new(),
        default_branch: None,
        assignees: Vec::new(),
        labels: Vec::new(),
        reviews: Vec::new(),
        review_decision: Some(GithubPullRequestReviewDecision::ReviewRequired),
        base: None,
        head: None,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn upsert_stores_a_row_found_by_repository_and_number(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());

    repo.upsert_row(&(&row("macro/app/pull/7", Some(99)).into()))
        .await
        .expect("upsert should succeed");

    assert_eq!(
        repo.github_key_for(99, 7).await.unwrap(),
        Some("macro/app/pull/7".to_string())
    );
    assert_eq!(repo.github_key_for(99, 8).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn upsert_without_a_repository_id_keeps_the_one_the_row_has(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());

    repo.upsert_row(&(&row("macro/app/pull/7", None)).into())
        .await
        .expect("upsert should succeed");
    assert_eq!(
        stored_row(&pool, "macro/app/pull/7").await,
        Some((None, "app".to_string(), Some("open".to_string())))
    );

    repo.upsert_row(&(&row("macro/app/pull/7", Some(99)).into()))
        .await
        .expect("upsert should succeed");
    repo.upsert_row(
        &(&GithubPullRequestRow {
            status: Some(GithubPullRequestStatus::Merged),
            ..row("macro/app/pull/7", None)
        })
            .into(),
    )
    .await
    .expect("upsert should succeed");

    assert_eq!(
        stored_row(&pool, "macro/app/pull/7").await,
        Some((Some(99), "app".to_string(), Some("merged".to_string())))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rename_moves_the_row_or_drops_it_when_the_new_key_has_one(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    repo.upsert_row(&(&row("macro/app/pull/7", Some(99)).into()))
        .await
        .unwrap();

    repo.rename_row("macro/app/pull/7", "macro/renamed/pull/7")
        .await
        .expect("rename should succeed");
    assert_eq!(stored_row(&pool, "macro/app/pull/7").await, None);
    assert_eq!(
        repo.github_key_for(99, 7).await.unwrap(),
        Some("macro/renamed/pull/7".to_string())
    );

    repo.upsert_row(
        &(&GithubPullRequestRow {
            number: 8,
            ..row("macro/app/pull/8", Some(99))
        })
            .into(),
    )
    .await
    .unwrap();
    repo.upsert_row(
        &(&GithubPullRequestRow {
            number: 9,
            ..row("macro/renamed/pull/8", None)
        })
            .into(),
    )
    .await
    .unwrap();
    repo.rename_row("macro/app/pull/8", "macro/renamed/pull/8")
        .await
        .expect("rename onto an existing row should succeed");

    assert_eq!(stored_row(&pool, "macro/app/pull/8").await, None);
    assert!(stored_row(&pool, "macro/renamed/pull/8").await.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn upsert_stores_assignees_labels_and_reviews(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());

    repo.upsert_row(
        &(&GithubPullRequestRow {
            assignees: vec![GithubPullRequestUser {
                github_user_id: "7".to_string(),
                login: Some("hubot".to_string()),
            }],
            labels: vec![GithubPullRequestLabel {
                name: "bug".to_string(),
                color: Some("d73a4a".to_string()),
            }],
            reviews: vec![GithubPullRequestReview {
                reviewer_github_user_id: "8".to_string(),
                reviewer_login: Some("monalisa".to_string()),
                state: GithubPullRequestReviewState::Approved,
                submitted_at: None,
            }],
            review_decision: Some(GithubPullRequestReviewDecision::Approved),
            ..row("macro/app/pull/7", Some(99))
        })
            .into(),
    )
    .await
    .expect("upsert should succeed");

    let stored: (serde_json::Value, serde_json::Value, serde_json::Value, Option<String>) =
        sqlx::query_as(
            "SELECT assignees, labels, reviews, review_decision FROM github_pull_request WHERE github_key = $1",
        )
        .bind("macro/app/pull/7")
        .fetch_one(&pool)
        .await
        .expect("row lookup should succeed");

    assert_eq!(
        stored.0,
        serde_json::json!([{ "githubUserId": "7", "login": "hubot" }])
    );
    assert_eq!(
        stored.1,
        serde_json::json!([{ "name": "bug", "color": "d73a4a" }])
    );
    assert_eq!(
        stored.2,
        serde_json::json!([{
            "reviewerGithubUserId": "8",
            "reviewerLogin": "monalisa",
            "state": "approved"
        }])
    );
    assert_eq!(stored.3.as_deref(), Some("approved"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_sparse_writes_merge_on_missing_row(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let base = row("macro/app/pull/7", Some(99));
    let title = github_pull_requests_core::models::GithubPullRequestWrite {
        title: Some("independent title".into()),
        ..(&base).into()
    };
    let mut title = title;
    title.draft = None;
    title.assignees = None;
    title.labels = None;
    title.requested_reviewer_github_user_ids = None;
    title.participant_github_user_ids = None;
    title.reviews = None;
    let mut other = github_pull_requests_core::models::GithubPullRequestWrite::from(&base);
    other.title = None;
    other.status = None;
    other.draft = Some(true);
    other.assignees = Some(vec![GithubPullRequestUser {
        github_user_id: "7".into(),
        login: None,
    }]);
    let (first, second) = tokio::join!(repo.upsert_row(&title), repo.upsert_row(&other));
    first.unwrap();
    second.unwrap();
    let stored = sqlx::query!(
        "SELECT title, draft, assignees, requested_reviewer_github_user_ids FROM github_pull_request WHERE github_key = $1",
        base.github_key,
    ).fetch_one(&pool).await.unwrap();
    assert_eq!(stored.title.as_deref(), Some("independent title"));
    assert!(stored.draft);
    assert_eq!(stored.assignees.as_array().unwrap().len(), 1);
    assert_eq!(stored.requested_reviewer_github_user_ids, vec!["8"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn sparse_update_preserves_rich_row_and_supplied_empty_collections_replace_it(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let mut original = row("macro/app/pull/7", Some(99));
    original.draft = true;
    original.assignees = vec![GithubPullRequestUser {
        github_user_id: "7".into(),
        login: None,
    }];
    original.labels = vec![GithubPullRequestLabel {
        name: "bug".into(),
        color: None,
    }];
    original.reviews = vec![GithubPullRequestReview {
        reviewer_github_user_id: "8".into(),
        reviewer_login: None,
        state: GithubPullRequestReviewState::Approved,
        submitted_at: None,
    }];
    repo.upsert_row(&(&original).into()).await.unwrap();
    let sparse = github_pull_requests_core::models::GithubPullRequestWrite::from_metadata(
        &serde_json::json!({
            "githubKey":"macro/app/pull/7", "owner":"macro", "repo":"app", "number":7,
            "url":"https://github.com/macro/app/pull/7", "displayName":"PR", "status":"closed",
            "participantGithubUserIds":["9"],
            "reviews":[{"reviewerGithubUserId":"8", "state":"commented"}]
        }),
    )
    .unwrap();
    repo.upsert_row(&sparse).await.unwrap();
    let stored = sqlx::query!(
        "SELECT draft, assignees, labels, requested_reviewer_github_user_ids, participant_github_user_ids, reviews, review_decision FROM github_pull_request WHERE github_key = $1",
        original.github_key,
    ).fetch_one(&pool).await.unwrap();
    assert!(stored.draft);
    assert_eq!(stored.assignees.as_array().unwrap().len(), 1);
    assert_eq!(stored.labels.as_array().unwrap().len(), 1);
    assert_eq!(stored.requested_reviewer_github_user_ids, vec!["8"]);
    assert!(
        stored
            .participant_github_user_ids
            .contains(&"9".to_string())
    );
    assert_eq!(stored.reviews[0]["state"], "approved");
    assert_eq!(stored.review_decision.as_deref(), Some("approved"));
    repo.upsert_row(&github_pull_requests_core::models::GithubPullRequestWrite {
        draft: Some(false),
        assignees: Some(vec![]),
        labels: Some(vec![]),
        requested_reviewer_github_user_ids: Some(vec![]),
        ..sparse
    })
    .await
    .unwrap();
    let stored = sqlx::query!(
        "SELECT draft, assignees, labels, requested_reviewer_github_user_ids, review_decision FROM github_pull_request WHERE github_key = $1",
        original.github_key,
    ).fetch_one(&pool).await.unwrap();
    assert!(!stored.draft);
    assert_eq!(stored.assignees, serde_json::json!([]));
    assert_eq!(stored.labels, serde_json::json!([]));
    assert!(stored.requested_reviewer_github_user_ids.is_empty());
    assert_eq!(stored.review_decision.as_deref(), Some("approved"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn lookup_reads_back_the_stored_row(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool);
    let stored = GithubPullRequestRow {
        draft: true,
        github_created_at: Some("2026-11-01T10:00:00Z".parse().unwrap()),
        requested_reviewers: vec![GithubPullRequestUser {
            github_user_id: "8".to_string(),
            login: Some("reviewer".to_string()),
        }],
        default_branch: Some("main".to_string()),
        assignees: vec![GithubPullRequestUser {
            github_user_id: "7".to_string(),
            login: Some("hubot".to_string()),
        }],
        labels: vec![GithubPullRequestLabel {
            name: "bug".to_string(),
            color: Some("d73a4a".to_string()),
        }],
        reviews: vec![GithubPullRequestReview {
            reviewer_github_user_id: "8".to_string(),
            reviewer_login: None,
            state: GithubPullRequestReviewState::ChangesRequested,
            submitted_at: None,
        }],
        review_decision: Some(GithubPullRequestReviewDecision::ChangesRequested),
        base: Some(GitRef {
            name: Some("main".to_string()),
            sha: Some("base-sha".to_string()),
        }),
        head: Some(GitRef {
            name: Some("feature".to_string()),
            sha: Some("head-sha".to_string()),
        }),
        ..row("macro/app/pull/7", Some(99))
    };
    repo.upsert_row(&(&stored).into())
        .await
        .expect("upsert should succeed");

    assert_eq!(
        repo.pull_request_row("macro/app/pull/7").await.unwrap(),
        Some(stored.clone())
    );
    let sparse = github_pull_requests_core::models::GithubPullRequestWrite::from_metadata(
        &serde_json::json!({
            "githubKey":"macro/app/pull/7", "owner":"macro", "repo":"app", "number":7,
            "url":"https://github.com/macro/app/pull/7", "displayName":"PR"
        }),
    )
    .unwrap();
    repo.upsert_row(&sparse).await.unwrap();
    assert_eq!(
        repo.pull_request_row("macro/app/pull/7").await.unwrap(),
        Some(stored)
    );
    assert_eq!(
        repo.pull_request_row("macro/app/pull/8").await.unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn partial_git_refs_replace_name_and_sha_together(pool: PgPool) {
    let repo = PgGithubPullRequestRepo::new(pool);
    let original = GithubPullRequestRow {
        base: Some(GitRef {
            name: Some("main".to_string()),
            sha: Some("old-base-sha".to_string()),
        }),
        head: Some(GitRef {
            name: Some("feature".to_string()),
            sha: Some("old-head-sha".to_string()),
        }),
        ..row("macro/app/pull/7", Some(99))
    };
    for partial in [
        Some(GitRef {
            name: Some("new-branch".to_string()),
            sha: None,
        }),
        Some(GitRef {
            name: None,
            sha: Some("new-sha".to_string()),
        }),
        Some(GitRef {
            name: None,
            sha: None,
        }),
        None,
    ] {
        for update_base in [true, false] {
            repo.upsert_row(&(&original).into()).await.unwrap();
            let mut incoming = row("macro/app/pull/7", Some(99));
            let mut expected = original.clone();
            let expected_ref = match &partial {
                Some(git_ref) if git_ref.name.is_some() || git_ref.sha.is_some() => {
                    Some(git_ref.clone())
                }
                Some(_) => None,
                None if update_base => original.base.clone(),
                None => original.head.clone(),
            };
            if update_base {
                incoming.base = partial.clone();
                expected.base = expected_ref;
            } else {
                incoming.head = partial.clone();
                expected.head = expected_ref;
            }
            repo.upsert_row(&(&incoming).into()).await.unwrap();

            assert_eq!(
                repo.pull_request_row("macro/app/pull/7").await.unwrap(),
                Some(expected),
                "update_base={update_base}, partial={partial:?}",
            );
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn linked_people_stay_source_scoped_and_resolve_current_links(pool: PgPool) {
    use foreign_entity_core::models::SourceId;
    use macro_user_id::user_id::MacroUserIdStr;
    use std::collections::BTreeMap;

    let team_id = uuid::Uuid::now_v7();
    let other_team = uuid::Uuid::now_v7();
    for email in [
        "a@example.com",
        "b@example.com",
        "viewer@example.com",
        "outside@example.com",
    ] {
        let id = uuid::Uuid::now_v7();
        sqlx::query!("INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $2)", id, email)
            .execute(&pool).await.unwrap();
        let user_id = format!("macro|{email}");
        sqlx::query!(
            r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
            user_id,
            email,
            id
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query!("INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id) VALUES ($1, $2, $3, 'reviewer', '42')", uuid::Uuid::now_v7(), user_id, id)
            .execute(&pool).await.unwrap();
    }
    for (id, slug, owner) in [
        (team_id, "REVIEW", "macro|viewer@example.com"),
        (other_team, "OTHER", "macro|outside@example.com"),
    ] {
        sqlx::query!(
            "INSERT INTO team (id, name, owner_id, slug) VALUES ($1, 'Review team', $2, $3)",
            id,
            owner,
            slug
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    for user_id in [
        "macro|a@example.com",
        "macro|b@example.com",
        "macro|viewer@example.com",
    ] {
        sqlx::query!(
            "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
            team_id,
            user_id
        )
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query!("INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, 'macro|outside@example.com', 'member')", other_team)
        .execute(&pool).await.unwrap();
    sqlx::query!("INSERT INTO github_links (id, macro_id, fusionauth_user_id, github_username, github_user_id) VALUES ($1, 'macro|outside@example.com', $2, 'outside-only', '43')", uuid::Uuid::now_v7(), uuid::Uuid::now_v7())
        .execute(&pool).await.unwrap();

    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let viewer = MacroUserIdStr::try_from("macro|viewer@example.com".to_string()).unwrap();
    let outside = MacroUserIdStr::try_from("macro|outside@example.com".to_string()).unwrap();
    let source = SourceId::team(team_id);
    let ids = vec!["42".to_string(), "43".to_string(), "999".to_string()];
    assert_eq!(
        repo.linked_macro_users(&ids, &source, &viewer)
            .await
            .unwrap(),
        BTreeMap::from([("42".to_string(), viewer.to_string())])
    );
    assert!(
        repo.linked_macro_users(&ids, &source, &outside)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        repo.linked_macro_users(&ids, &SourceId::user(outside.to_string()), &outside)
            .await
            .unwrap(),
        BTreeMap::from([
            ("42".to_string(), outside.to_string()),
            ("43".to_string(), outside.to_string()),
        ])
    );
    assert!(
        repo.linked_macro_users(&ids, &SourceId::user(outside.to_string()), &viewer)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.linked_macro_users(&[], &source, &viewer)
            .await
            .unwrap()
            .is_empty()
    );

    // Related stack records resolve only inside the anchor source, even when keys repeat.
    let team_record = uuid::Uuid::now_v7();
    let other_record = uuid::Uuid::now_v7();
    let personal_record = uuid::Uuid::now_v7();
    for (id, source_id, source_type) in [
        (team_record, team_id.to_string(), "team"),
        (other_record, other_team.to_string(), "team"),
        (personal_record, outside.to_string(), "user"),
    ] {
        sqlx::query!("INSERT INTO foreign_entity (id, foreign_entity_id, foreign_entity_source, stored_for_id, stored_for_auth_entity) VALUES ($1, 'Owner/Repo/pull/7', 'github_pull_request', $2, $3)", id, source_id, source_type)
            .execute(&pool).await.unwrap();
    }
    let stack_keys = vec![
        "owner/repo/pull/7".to_string(),
        "owner/repo/pull/999".to_string(),
    ];
    assert_eq!(
        repo.stack_pr_ids(&stack_keys, &source, &viewer)
            .await
            .unwrap(),
        BTreeMap::from([(stack_keys[0].clone(), team_record)])
    );
    assert!(
        repo.stack_pr_ids(&stack_keys, &source, &outside)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        repo.stack_pr_ids(&stack_keys, &SourceId::user(outside.to_string()), &outside)
            .await
            .unwrap(),
        BTreeMap::from([(stack_keys[0].clone(), personal_record)])
    );
    assert!(
        repo.stack_pr_ids(&stack_keys, &SourceId::user(outside.to_string()), &viewer)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.stack_pr_ids(&[], &source, &viewer)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.stack_pr_ids(&vec![stack_keys[0].clone(); 1001], &source, &viewer)
            .await
            .is_err()
    );
    sqlx::query!("DELETE FROM github_links WHERE macro_id = 'macro|viewer@example.com'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.linked_macro_users(&ids, &source, &viewer)
            .await
            .unwrap(),
        BTreeMap::from([("42".to_string(), "macro|a@example.com".to_string())])
    );
    sqlx::query!(
        "DELETE FROM team_user WHERE team_id = $1 AND user_id = 'macro|viewer@example.com'",
        team_id
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.linked_macro_users(&ids, &source, &viewer)
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_snapshots_change_only_supplied_existing_rows_and_clear_canonical_ids(pool: PgPool) {
    use github_pull_requests_core::models::{
        CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource, CodeReviewStackStatus,
        GithubPullRequestStackUpdate,
    };

    let repo = PgGithubPullRequestRepo::new(pool.clone());
    for (number, key) in [(7, "macro/app/pull/7"), (8, "macro/app/pull/8")] {
        let mut stored = row(key, Some(99));
        stored.number = number;
        repo.upsert_row(&stored.into()).await.unwrap();
    }
    let member = uuid::Uuid::now_v7();
    sqlx::query!("INSERT INTO foreign_entity (id, foreign_entity_id, foreign_entity_source, stored_for_id, stored_for_auth_entity) VALUES ($1, 'macro/app/pull/7', 'github_pull_request', 'source', 'user')", member)
        .execute(&pool).await.unwrap();
    let stack = CodeReviewStack {
        id: "native-stack".into(),
        source: CodeReviewStackSource::ProviderNative,
        position: 1,
        items: vec![CodeReviewStackItem {
            provider_id: "provider-7".into(),
            macro_pr_id: Some(uuid::Uuid::nil()),
            number: 7,
            title: "Stored title".into(),
            status: CodeReviewStackStatus::Open,
            url: "https://github.com/macro/app/pull/7".into(),
        }],
    };
    let update = GithubPullRequestStackUpdate {
        github_key: "macro/app/pull/7".into(),
        stack: Some(stack.clone()),
    };
    let changed = repo
        .update_stacks(
            99,
            &[
                update.clone(),
                GithubPullRequestStackUpdate {
                    github_key: "macro/app/pull/missing".into(),
                    stack: Some(stack.clone()),
                },
            ],
        )
        .await
        .unwrap();
    assert_eq!(changed.get("macro/app/pull/7"), Some(&vec![member]));
    assert_eq!(changed.len(), 1);
    let stored = repo
        .stored_stack("macro/app/pull/7")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.items[0].macro_pr_id, None);
    assert_eq!(stored.items[0].title, "Stored title");
    assert_eq!(repo.stored_stack("macro/app/pull/8").await.unwrap(), None);
    let snapshots = repo
        .stored_stacks(
            99,
            &[
                "macro/app/pull/7".into(),
                "macro/app/pull/8".into(),
                "macro/app/pull/9".into(),
            ],
        )
        .await
        .unwrap();
    assert_eq!(snapshots.len(), 2);
    assert_eq!(
        snapshots.get("macro/app/pull/7"),
        Some(&Some(stored.clone()))
    );
    assert_eq!(snapshots.get("macro/app/pull/8"), Some(&None));
    assert!(repo.stored_stacks(99, &[]).await.unwrap().is_empty());
    assert!(
        repo.stored_stacks(99, &vec!["macro/app/pull/7".into(); 1001])
            .await
            .is_err()
    );
    assert_eq!(
        repo.update_stacks(99, &[update])
            .await
            .unwrap()
            .get("macro/app/pull/7"),
        Some(&vec![member])
    );

    repo.upsert_row(&row("macro/app/pull/7", Some(99)).into())
        .await
        .unwrap();
    assert_eq!(
        repo.stored_stack("macro/app/pull/7").await.unwrap(),
        Some(stored)
    );
    assert_eq!(
        repo.update_stacks(
            99,
            &[GithubPullRequestStackUpdate {
                github_key: "macro/app/pull/7".into(),
                stack: None,
            }]
        )
        .await
        .unwrap()
        .get("macro/app/pull/7"),
        Some(&vec![member])
    );
    assert_eq!(repo.stored_stack("macro/app/pull/7").await.unwrap(), None);
    assert_eq!(
        repo.update_stacks(
            99,
            &[GithubPullRequestStackUpdate {
                github_key: "macro/app/pull/7".into(),
                stack: None,
            }]
        )
        .await
        .unwrap()
        .get("macro/app/pull/7"),
        Some(&vec![member])
    );
    assert!(
        repo.update_stacks(
            99,
            &vec![
                GithubPullRequestStackUpdate {
                    github_key: "macro/app/pull/7".into(),
                    stack: None,
                };
                2001
            ]
        )
        .await
        .is_err()
    );
    assert_eq!(repo.stored_stack("macro/app/pull/8").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_payload_chunks_commit_atomically(pool: PgPool) {
    use github_pull_requests_core::models::{
        CodeReviewStack, CodeReviewStackSource, GithubPullRequestStackUpdate,
    };
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let mut updates = Vec::new();
    for number in 1..=201 {
        let key = format!("chunk/repo/pull/{number}");
        let mut stored = row(&key, Some(99));
        stored.number = number;
        repo.upsert_row(&stored.into()).await.unwrap();
        updates.push(GithubPullRequestStackUpdate {
            github_key: key,
            stack: Some(CodeReviewStack {
                id: "accepted".into(),
                source: CodeReviewStackSource::ProviderNative,
                position: 1,
                items: Vec::new(),
            }),
        });
    }
    sqlx::query!("ALTER TABLE github_pull_request ADD CONSTRAINT test_stack_rejected CHECK (code_review_stack->>'id' <> 'rejected')")
        .execute(&pool).await.unwrap();
    updates[200].stack.as_mut().unwrap().id = "rejected".into();
    assert!(repo.update_stacks(99, &updates).await.is_err());
    assert!(
        repo.stored_stack(&updates[0].github_key)
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        repo.stored_stack(&updates[100].github_key)
            .await
            .unwrap()
            .is_none()
    );
    updates[200].stack.as_mut().unwrap().id = "accepted".into();
    assert_eq!(repo.update_stacks(99, &updates).await.unwrap().len(), 201);
    assert_eq!(
        repo.stored_stack(&updates[200].github_key)
            .await
            .unwrap()
            .unwrap()
            .id,
        "accepted"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_guards_leave_single_connection_data_pool_available(pool: PgPool) {
    use github_pull_requests_core::models::GithubPullRequestStackUpdate;
    use std::time::Duration;

    let data = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let repo = PgGithubPullRequestRepo::new(data.clone());
    repo.upsert_row(&row("macro/app/pull/7", Some(99)).into())
        .await
        .unwrap();

    let guards = tokio::time::timeout(Duration::from_secs(2), async {
        let mut guards = Vec::new();
        for number in 0..5 {
            guards.push(
                repo.lock_stack_sync(&format!("owner/repo-{number}"))
                    .await
                    .unwrap(),
            );
        }
        assert_eq!(repo.stored_stack("macro/app/pull/7").await.unwrap(), None);
        assert_eq!(
            repo.stored_stacks(99, &["macro/app/pull/7".into()])
                .await
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            repo.update_stacks(
                99,
                &[GithubPullRequestStackUpdate {
                    github_key: "macro/app/pull/7".into(),
                    stack: None,
                }]
            )
            .await
            .unwrap()
            .len(),
            1
        );
        guards
    })
    .await
    .expect("all guard slots must leave data reads and writes available");

    assert_eq!(data.size(), 1);
    drop(guards);
    tokio::time::timeout(Duration::from_secs(2), repo.lock_stack_sync("OWNER/REPO-0"))
        .await
        .expect("dropping a guard must release the repository lock")
        .unwrap();
    data.close().await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_batch_resolves_case_variants_to_stored_keys(pool: PgPool) {
    use github_pull_requests_core::models::{
        CodeReviewStack, CodeReviewStackSource, GithubPullRequestStackUpdate,
    };
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    repo.upsert_row(&row("Macro/App/pull/7", Some(99)).into())
        .await
        .unwrap();
    let source_a = uuid::Uuid::now_v7();
    let source_b = uuid::Uuid::now_v7();
    sqlx::query!("INSERT INTO foreign_entity (id, foreign_entity_id, foreign_entity_source, stored_for_id, stored_for_auth_entity) VALUES ($1, 'macro/app/pull/7', 'github_pull_request', 'source-a', 'user'), ($2, 'MACRO/APP/pull/7', 'github_pull_request', 'source-b', 'user')", source_a, source_b)
        .execute(&pool).await.unwrap();
    let resolved = repo
        .stored_stacks(99, &["macro/app/pull/7".into()])
        .await
        .unwrap();
    assert_eq!(
        resolved.keys().cloned().collect::<Vec<_>>(),
        vec!["Macro/App/pull/7"]
    );
    let stack = CodeReviewStack {
        id: "native-stack".into(),
        source: CodeReviewStackSource::ProviderNative,
        position: 1,
        items: Vec::new(),
    };
    let updates = resolved
        .into_keys()
        .map(|github_key| GithubPullRequestStackUpdate {
            github_key,
            stack: Some(stack.clone()),
        })
        .collect::<Vec<_>>();
    let refreshed = repo.update_stacks(99, &updates).await.unwrap();
    assert_eq!(
        refreshed["Macro/App/pull/7"]
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from([source_a, source_b])
    );
    let unchanged = repo.update_stacks(99, &updates).await.unwrap();
    assert_eq!(
        unchanged["Macro/App/pull/7"]
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        std::collections::BTreeSet::from([source_a, source_b])
    );
    assert_eq!(
        repo.stored_stack("Macro/App/pull/7").await.unwrap(),
        Some(stack.clone())
    );
    assert_eq!(
        repo.stored_stacks(99, &["MACRO/APP/pull/7".into()])
            .await
            .unwrap()["Macro/App/pull/7"],
        Some(stack)
    );
    repo.update_stacks(
        99,
        &[GithubPullRequestStackUpdate {
            github_key: "Macro/App/pull/7".into(),
            stack: None,
        }],
    )
    .await
    .unwrap();
    assert_eq!(repo.stored_stack("Macro/App/pull/7").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_batch_resolves_by_verified_repository_and_number(pool: PgPool) {
    sqlx::query!("INSERT INTO github_pull_request (github_key, repository_id, number, owner, repo) VALUES ('Macro/App/pull/7', 99, 7, 'Macro', 'App'), ('macro/app/pull/7', 99, 8, 'macro', 'app')")
        .execute(&pool).await.unwrap();
    let repo = PgGithubPullRequestRepo::new(pool);
    let resolved = repo
        .stored_stacks(99, &["macro/app/pull/7".into()])
        .await
        .unwrap();
    assert_eq!(
        resolved.keys().collect::<Vec<_>>(),
        vec!["Macro/App/pull/7"]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_updates_reject_reused_repository_names_and_unknown_identity(pool: PgPool) {
    use github_pull_requests_core::models::{
        CodeReviewStack, CodeReviewStackSource, GithubPullRequestStackUpdate,
    };
    let repo = PgGithubPullRequestRepo::new(pool);
    repo.upsert_row(&row("Macro/App/pull/7", Some(99)).into())
        .await
        .unwrap();
    repo.upsert_row(&row("Macro/App/pull/8", None).into())
        .await
        .unwrap();
    let updates = vec![
        GithubPullRequestStackUpdate {
            github_key: "Macro/App/pull/7".into(),
            stack: Some(CodeReviewStack {
                id: "different-repository".into(),
                source: CodeReviewStackSource::ProviderNative,
                position: 1,
                items: Vec::new(),
            }),
        },
        GithubPullRequestStackUpdate {
            github_key: "Macro/App/pull/8".into(),
            stack: None,
        },
    ];
    assert!(
        repo.stored_stacks(100, &["macro/app/pull/7".into(), "macro/app/pull/8".into()])
            .await
            .unwrap()
            .is_empty()
    );
    assert!(repo.update_stacks(100, &updates).await.unwrap().is_empty());
    assert!(
        repo.update_stacks(99, &updates[1..])
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(repo.stored_stack("Macro/App/pull/7").await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn stack_batch_scopes_case_ambiguity_to_verified_repository(pool: PgPool) {
    sqlx::query!("INSERT INTO github_pull_request (github_key, repository_id, number, owner, repo) VALUES ('Macro/App/pull/7',99,7,'Macro','App'), ('macro/app/pull/7',100,7,'macro','app')")
        .execute(&pool).await.unwrap();
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let first = repo
        .stored_stacks(99, &["macro/app/pull/7".into()])
        .await
        .unwrap();
    let second = repo
        .stored_stacks(100, &["Macro/App/pull/7".into()])
        .await
        .unwrap();
    assert_eq!(first.keys().collect::<Vec<_>>(), vec!["Macro/App/pull/7"]);
    assert_eq!(second.keys().collect::<Vec<_>>(), vec!["macro/app/pull/7"]);
    sqlx::query!("INSERT INTO github_pull_request (github_key, repository_id, number, owner, repo) SELECT 'macro/app/pull/' || n, 99, n, 'macro', 'app' FROM generate_series(8,1006) n")
        .execute(&pool).await.unwrap();
    let keys = (7..=1006)
        .map(|n| format!("macro/app/pull/{n}"))
        .collect::<Vec<_>>();
    assert_eq!(repo.stored_stacks(99, &keys).await.unwrap().len(), 1000);
}
