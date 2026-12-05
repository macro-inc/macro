use super::*;
use crate::domain::{models::GithubPullRequestWrite, ports::GithubPullRequestRepository};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn listing_uses_shared_review_columns_instead_of_stale_source_metadata(pool: PgPool) {
    let foreign_repo = PgForeignEntityRepo::new(pool.clone());
    let repo = PgGithubPullRequestRepo::new(pool);
    let key = "owner/repo/pull/7";
    foreign_repo
        .create_foreign_entity(
            Uuid::now_v7(),
            CreateForeignEntity {
                foreign_entity_id: key.to_string(),
                foreign_entity_source: "github_pull_request".to_string(),
                metadata: json!({
                    "reviewDecision": "approved",
                    "requestedReviewerGithubUserIds": ["old"],
                    "reviews": []
                }),
                stored_for_id: "viewer".to_string(),
                stored_for_auth_entity: "user".to_string(),
            },
        )
        .await
        .unwrap();

    let write = GithubPullRequestWrite::from_metadata(&json!({
        "githubKey": key, "owner": "owner", "repo": "repo", "number": 7,
        "url": "https://github.com/owner/repo/pull/7", "displayName": "owner/repo#7",
        "status": "open", "requestedReviewerGithubUserIds": ["42"],
        "reviews": [
            { "reviewerGithubUserId": "43", "state": "approved", "submittedAt": "2026-11-01T10:00:00Z" },
            { "reviewerGithubUserId": "43", "state": "changes_requested", "submittedAt": "2026-11-01T11:00:00Z" }
        ]
    })).unwrap();
    repo.upsert_row(&write).await.unwrap();
    let rows = repo
        .list_pull_requests(
            None,
            vec![SourceId::new("viewer", "user")],
            50,
            list_query(SimpleSortMethod::UpdatedAt),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();

    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].metadata["reviewDecision"], "changes_requested");
    assert_eq!(
        rows[0].metadata["requestedReviewerGithubUserIds"],
        json!(["42"])
    );
    assert_eq!(rows[0].metadata["reviews"].as_array().unwrap().len(), 1);
    assert_eq!(rows[0].metadata["reviews"][0]["state"], "changes_requested");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn listing_resolves_stored_stack_ids_in_the_requested_source(pool: PgPool) {
    use crate::domain::models::{
        CodeReviewStack, CodeReviewStackItem, CodeReviewStackSource, CodeReviewStackStatus,
        GithubPullRequestStackUpdate,
    };

    let foreign_repo = PgForeignEntityRepo::new(pool.clone());
    let repo = PgGithubPullRequestRepo::new(pool);
    let viewer = "macro|viewer@example.com";
    let other = "macro|other@example.com";
    let anchor = "owner/repo/pull/7";
    let member = "OWNER/REPO/pull/8";
    let mut member_in_source = None;
    let mut member_in_other_source = None;
    for source in [viewer, other] {
        for key in [anchor, member] {
            let mut request = create_request_for_source(key, "github_pull_request", source, "user");
            request.metadata["repositoryId"] = json!(99);
            let record = foreign_repo
                .create_foreign_entity(Uuid::now_v7(), request)
                .await
                .unwrap();
            if key == member {
                if source == viewer {
                    member_in_source = Some(record.id);
                } else {
                    member_in_other_source = Some(record.id);
                }
            }
        }
    }
    repo.upsert_row(
        &GithubPullRequestWrite::from_metadata(&json!({
            "githubKey": anchor.to_uppercase(), "owner": "owner", "repo": "repo", "number": 7, "repositoryId": 99,
            "status": "open", "url": "https://github.com/owner/repo/pull/7",
            "displayName": "owner/repo#7",
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    repo.upsert_row(
        &GithubPullRequestWrite::from_metadata(&json!({
            "githubKey": member, "owner": "owner", "repo": "repo", "number": 8,
            "repositoryId": 99, "status": "open",
            "url": "https://github.com/owner/repo/pull/8", "displayName": "owner/repo#8"
        }))
        .unwrap(),
    )
    .await
    .unwrap();
    let stack = CodeReviewStack {
        id: "native".into(),
        source: CodeReviewStackSource::ProviderNative,
        position: 1,
        items: vec![
            CodeReviewStackItem {
                provider_id: "provider-7".into(),
                macro_pr_id: None,
                number: 7,
                title: "First".into(),
                status: CodeReviewStackStatus::Open,
                url: "https://github.com/owner/repo/pull/7".into(),
            },
            CodeReviewStackItem {
                provider_id: "provider-8".into(),
                macro_pr_id: Some(Uuid::nil()),
                number: 8,
                title: "Second".into(),
                status: CodeReviewStackStatus::Open,
                url: "https://github.com/owner/repo/pull/8".into(),
            },
        ],
    };
    let mut member_stack = stack.clone();
    member_stack.position = 2;
    repo.update_stacks(
        99,
        &[
            GithubPullRequestStackUpdate {
                github_key: anchor.to_uppercase(),
                stack: Some(stack),
            },
            GithubPullRequestStackUpdate {
                github_key: member.into(),
                stack: Some(member_stack),
            },
        ],
    )
    .await
    .unwrap();
    let rows = repo
        .list_pull_requests(
            Some(viewer.into()),
            vec![SourceId::user(viewer)],
            50,
            list_query(SimpleSortMethod::UpdatedAt),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    let anchor_record = rows
        .iter()
        .find(|row| row.foreign_entity_id == anchor)
        .unwrap();
    assert_eq!(
        anchor_record.metadata["stack"]["items"][1]["macroPrId"],
        json!(member_in_source.unwrap())
    );
    let member_record = rows
        .iter()
        .find(|row| row.foreign_entity_id == member)
        .unwrap();
    assert_eq!(member_record.metadata["stack"]["position"], 2);
    assert_eq!(
        member_record.metadata["stack"]["items"][1]["macroPrId"],
        json!(member_in_source.unwrap())
    );
    let other_rows = repo
        .list_pull_requests(
            Some(other.into()),
            vec![SourceId::user(other)],
            50,
            list_query(SimpleSortMethod::UpdatedAt),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();
    let other_anchor = other_rows
        .iter()
        .find(|row| row.foreign_entity_id == anchor)
        .unwrap();
    assert_eq!(
        other_anchor.metadata["stack"]["items"][1]["macroPrId"],
        json!(member_in_other_source.unwrap())
    );
    assert_ne!(
        anchor_record.metadata["stack"]["items"][1]["macroPrId"],
        other_anchor.metadata["stack"]["items"][1]["macroPrId"]
    );
    let rows = repo
        .list_pull_requests(
            None,
            vec![SourceId::user(viewer)],
            50,
            list_query(SimpleSortMethod::UpdatedAt),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();
    let anchor_record = rows
        .iter()
        .find(|row| row.foreign_entity_id == anchor)
        .unwrap();
    assert!(anchor_record.metadata.get("stack").is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn hydration_resolves_each_verified_identity_without_truncating_other_keys(pool: PgPool) {
    sqlx::query!("INSERT INTO github_pull_request (github_key, repository_id, number, owner, repo, review_decision) SELECT 'owner/repo/pull/' || n, 99, n, 'owner', 'repo', 'approved' FROM generate_series(1,100) n")
        .execute(&pool).await.unwrap();
    sqlx::query!("INSERT INTO github_pull_request (github_key, repository_id, number, owner, repo, review_decision) VALUES ('OWNER/REPO/pull/1',100,1,'owner','repo','approved'), ('OWNER/REPO/pull/2',100,2,'owner','repo','approved'), ('Owner/Repo/pull/1',101,1,'owner','repo','approved')")
        .execute(&pool).await.unwrap();
    let foreign_repo = PgForeignEntityRepo::new(pool.clone());
    let mut records = Vec::new();
    for number in 1..=100 {
        let key = format!("owner/repo/pull/{number}");
        let mut request = create_request_for_source(&key, "github_pull_request", "viewer", "user");
        request.metadata["repositoryId"] = json!(99);
        request.metadata["reviewDecision"] = json!("source");
        records.push(
            foreign_repo
                .create_foreign_entity(Uuid::now_v7(), request)
                .await
                .unwrap(),
        );
    }
    let repo = PgGithubPullRequestRepo::new(pool);
    repo.hydrate_review_metadata(&mut records, None)
        .await
        .unwrap();
    assert_eq!(records[0].metadata["reviewDecision"], "approved");
    assert_eq!(records[1].metadata["reviewDecision"], "approved");
    for record in &records[2..] {
        assert_eq!(record.metadata["reviewDecision"], "approved");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn review_threads_are_nullable_shared_and_preserve_newer_observations(pool: PgPool) {
    use crate::domain::models::GithubPullRequestReviewThread;
    let foreign_repo = PgForeignEntityRepo::new(pool.clone());
    let repo = PgGithubPullRequestRepo::new(pool);
    let key = "owner/repo/pull/7";
    let mut source_ids = Vec::new();
    let mut unknown = vec![
        foreign_repo
            .create_foreign_entity(
                Uuid::now_v7(),
                create_request_for_source(
                    "owner/repo/pull/9",
                    "github_pull_request",
                    "unhydrated",
                    "user",
                ),
            )
            .await
            .unwrap(),
    ];
    unknown[0]
        .metadata
        .as_object_mut()
        .unwrap()
        .remove("reviewThreads");
    repo.hydrate_review_metadata(&mut unknown, None)
        .await
        .unwrap();
    assert!(unknown[0].metadata.get("reviewThreads").is_none());
    assert!(unknown[0].metadata.get("comments").is_none());
    for (source, source_key) in [
        ("macro|viewer@example.com", key),
        ("macro|other@example.com", "OWNER/REPO/pull/7"),
    ] {
        let mut request =
            create_request_for_source(source_key, "github_pull_request", source, "user");
        request.metadata["repositoryId"] = json!(99);
        if source == "macro|viewer@example.com" {
            request.metadata["comments"] = json!(["malformed comment"]);
        }
        source_ids.push(
            foreign_repo
                .create_foreign_entity(Uuid::now_v7(), request)
                .await
                .unwrap()
                .id,
        );
    }
    for source in ["macro|viewer@example.com", "macro|other@example.com"] {
        sqlx::query!(
            "INSERT INTO github_app_installation (id, source_id, source_type) VALUES ('123', $1, 'user')",
            source,
        ).execute(&repo.pool).await.unwrap();
    }
    let sources = repo.stored_sources("OWNER/REPO/pull/7").await.unwrap();
    assert_eq!(
        sources
            .into_iter()
            .collect::<std::collections::HashSet<_>>(),
        std::collections::HashSet::from([
            SourceId::new("macro|viewer@example.com", "user"),
            SourceId::new("macro|other@example.com", "user"),
        ])
    );
    assert!(
        repo.stored_sources("missing/repo/pull/7")
            .await
            .unwrap()
            .is_empty()
    );
    let write = GithubPullRequestWrite::from_metadata(&json!({
        "githubKey": key, "owner": "owner", "repo": "repo", "number": 7,
        "repositoryId": 99, "url": "https://github.com/owner/repo/pull/7",
        "displayName": "owner/repo#7", "status": "open"
    }))
    .unwrap();
    repo.upsert_row(&write).await.unwrap();
    assert_eq!(
        repo.pull_request_row(key)
            .await
            .unwrap()
            .unwrap()
            .review_threads,
        None
    );
    let now: chrono::DateTime<chrono::Utc> = "2026-12-04T00:00:02Z".parse().unwrap();
    let older = now - chrono::Duration::seconds(1);
    let threads: Vec<GithubPullRequestReviewThread> = serde_json::from_value(json!([{
        "id": "PRRT_thread", "isResolved": true, "isOutdated": true,
        "resolvedBy": {"githubUserId": "42", "login": "reviewer"},
        "path": "src/lib.rs", "line": null, "originalLine": 12, "commentIds": [100, 101]
    }]))
    .unwrap();
    let comments: Vec<crate::domain::models::GithubPullRequestComment> =
        serde_json::from_value(json!([
            {"id":100,"body":"First inline comment","source":"review_comment"},
            {"id":101,"body":"Reply","source":"review_comment"}
        ]))
        .unwrap();
    let changed = repo
        .update_review_threads(99, 7, 123, &threads, &comments, now)
        .await
        .unwrap();
    let mut published = changed[key].clone();
    published.sort();
    source_ids.sort();
    assert_eq!(published, source_ids);
    assert!(
        sqlx::query_scalar!(
            "SELECT review_threads_publish_pending FROM github_pull_request WHERE github_key = $1",
            key
        )
        .fetch_one(&repo.pool)
        .await
        .unwrap()
    );
    // A failed publisher leaves the snapshot pending across an unchanged observation.
    let retried_at = now + chrono::Duration::milliseconds(1);
    assert_eq!(
        repo.update_review_threads(99, 7, 123, &threads, &comments, retried_at)
            .await
            .unwrap()[key]
            .len(),
        2
    );
    repo.acknowledge_review_threads(99, 7, 123, now)
        .await
        .unwrap();
    assert!(
        sqlx::query_scalar!(
            "SELECT review_threads_publish_pending FROM github_pull_request WHERE github_key = $1",
            key
        )
        .fetch_one(&repo.pool)
        .await
        .unwrap()
    );

    assert!(
        repo.update_review_threads(100, 7, 123, &[], &[], now)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.update_review_threads(99, 7, 123, &[], &[], older)
            .await
            .unwrap()
            .is_empty()
    );
    repo.upsert_row(&write).await.unwrap();
    assert_eq!(
        repo.pull_request_row(key)
            .await
            .unwrap()
            .unwrap()
            .review_threads,
        Some(threads.clone())
    );
    let rows = repo
        .list_pull_requests(
            Some("macro|viewer@example.com".to_string()),
            vec![SourceId::new("macro|viewer@example.com", "user")],
            50,
            list_query(SimpleSortMethod::UpdatedAt),
            None,
            GithubPullRequestSortDirection::Desc,
        )
        .await
        .unwrap();
    assert!(rows[0].metadata.get("reviewThreads").is_none());
    assert!(rows[0].metadata.get("comments").is_none());
    let stored = repo.pull_request_row(key).await.unwrap().unwrap();
    assert_eq!(stored.review_threads, Some(threads.clone()));
    assert_eq!(stored.review_thread_comments, Some(comments.clone()));
    repo.acknowledge_review_threads(99, 7, 123, retried_at)
        .await
        .unwrap();
    assert!(
        repo.update_review_threads(
            99,
            7,
            123,
            &threads,
            &comments,
            now + chrono::Duration::milliseconds(1)
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert!(
        !sqlx::query_scalar!(
            "SELECT review_threads_publish_pending FROM github_pull_request WHERE github_key = $1",
            key
        )
        .fetch_one(&repo.pool)
        .await
        .unwrap()
    );
    let mut excluded = rows.clone();
    repo.hydrate_review_metadata(&mut excluded, None)
        .await
        .unwrap();
    assert!(excluded[0].metadata.get("reviewThreads").is_none());
    assert!(excluded[0].metadata.get("comments").is_none());
    sqlx::query!("DELETE FROM github_app_installation WHERE id = '123' AND source_id = 'macro|viewer@example.com'")
        .execute(&repo.pool).await.unwrap();
    let mut excluded = rows;
    repo.hydrate_review_metadata(&mut excluded, Some("macro|viewer@example.com"))
        .await
        .unwrap();
    assert!(excluded[0].metadata.get("reviewThreads").is_none());
    assert!(excluded[0].metadata.get("comments").is_none());
    repo.update_review_threads(99, 7, 123, &[], &[], now + chrono::Duration::seconds(1))
        .await
        .unwrap();
    assert_eq!(
        repo.pull_request_row(key)
            .await
            .unwrap()
            .unwrap()
            .review_threads,
        Some(vec![])
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn review_thread_guards_do_not_hold_data_connections(pool: PgPool) {
    let one = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let repo = PgGithubPullRequestRepo::new(one.clone());
    let guard = repo.lock_review_thread_sync(99, 7).await.unwrap();
    assert!(
        repo.pull_request_row("owner/repo/pull/7")
            .await
            .unwrap()
            .is_none()
    );
    let mut waiter = Box::pin(repo.lock_review_thread_sync(99, 7));
    std::future::poll_fn(|cx| {
        assert!(std::future::Future::poll(waiter.as_mut(), cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    drop(waiter);
    drop(guard);
    let released = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        repo.lock_review_thread_sync(99, 7),
    )
    .await
    .unwrap()
    .unwrap();
    drop(released);
    let mut thread_guards = Vec::new();
    for number in 0..4 {
        thread_guards.push(repo.lock_review_thread_sync(99, number).await.unwrap());
    }
    let first_stack = repo.lock_stack_sync("owner/repo-a").await.unwrap();
    let second_stack = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        repo.lock_stack_sync("owner/repo-b"),
    )
    .await
    .expect("thread guards must not starve stack guards")
    .unwrap();
    drop(second_stack);
    drop(first_stack);
    drop(thread_guards);
    one.close().await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn listing_omits_discussion_for_every_source_of_duplicate_pr_keys(pool: PgPool) {
    let foreign = PgForeignEntityRepo::new(pool.clone());
    let repo = PgGithubPullRequestRepo::new(pool.clone());
    let key = "owner/repo/pull/7";
    let mut records = Vec::new();
    for source in ["macro|viewer@example.com", "macro|other@example.com"] {
        let mut request = create_request_for_source(key, "github_pull_request", source, "user");
        request.metadata["repositoryId"] = json!(99);
        records.push(
            foreign
                .create_foreign_entity(Uuid::now_v7(), request)
                .await
                .unwrap(),
        );
        sqlx::query!("INSERT INTO github_app_installation(id, source_id, source_type) VALUES('123', $1, 'user')", source).execute(&pool).await.unwrap();
    }
    let write = GithubPullRequestWrite::from_metadata(&json!({
        "githubKey":key,"owner":"owner","repo":"repo","number":7,"repositoryId":99,
        "url":"https://github.com/owner/repo/pull/7","displayName":"PR"
    }))
    .unwrap();
    repo.upsert_row(&write).await.unwrap();
    let threads = serde_json::from_value::<Vec<crate::domain::models::GithubPullRequestReviewThread>>(json!([{
        "id":"thread","isResolved":false,"isOutdated":false,"resolvedBy":null,"path":"a.rs","line":null,"originalLine":null,"commentIds":[100]
    }])).unwrap();
    let comments =
        serde_json::from_value::<Vec<crate::domain::models::GithubPullRequestComment>>(json!([{
            "id":100,"body":"current shared body","source":"review_comment"
        }]))
        .unwrap();
    repo.update_review_threads(99, 7, 123, &threads, &comments, chrono::Utc::now())
        .await
        .unwrap();
    repo.hydrate_review_metadata(&mut records, Some("macro|viewer@example.com"))
        .await
        .unwrap();
    for record in records {
        assert!(record.metadata.get("reviewThreads").is_none());
        assert!(record.metadata.get("comments").is_none());
    }
    let stored = repo.pull_request_row(key).await.unwrap().unwrap();
    assert_eq!(stored.review_threads, Some(threads));
    assert_eq!(stored.review_thread_comments, Some(comments));
}
