use super::*;
use hosted_runtimes_core::image::GuestImage;
use hosted_runtimes_core::image_admin::{
    Actor, ImageCatalog, ImageFamily, NewImageRelease, PublishRefusal, SetDesiredRefusal, SourceSha,
};
use hosted_runtimes_core::image_upgrade::{
    ImageFile, ImageFileName, ImageFiles, ImageSource, ImageVersion, NewImageUpgrade, Sha256,
    SourceUrl,
};
use hosted_runtimes_core::operator::start_image_upgrade;

const OLD: &str = "macro-box/2026-12-01a";
const NEW: &str = "macro-box/2026-12-04a";

fn version(version: &str) -> ImageVersion {
    ImageVersion::try_new(version).unwrap()
}

fn files(digit: char) -> ImageFiles {
    ImageFiles::try_new(
        [
            ImageFileName::Vmlinux,
            ImageFileName::RootfsExt4,
            ImageFileName::BootArgs,
        ]
        .into_iter()
        .map(|name| ImageFile {
            name,
            sha256: Sha256::try_new(&digit.to_string().repeat(64)).unwrap(),
            bytes: 7,
        })
        .collect(),
    )
    .unwrap()
}

fn release(image: &str, digit: char) -> NewImageRelease {
    NewImageRelease {
        version: version(image),
        source_sha: SourceSha::try_new(&"c".repeat(40)).unwrap(),
        files: files(digit),
        published_by: Actor::try_new("ci").unwrap(),
    }
}

/// A finished upgrade of `image` in `state`, last changed `at`.
async fn upgrade_of(pool: &PgPool, image: &str, state: &str, at: DateTime<Utc>) {
    sqlx::query!(
        r#"
        INSERT INTO image_upgrade (id, image, files, batch_size, idle_deadline_at,
            reconnect_timeout_seconds, state, created_by, updated_at, finished_at)
        VALUES ($1, $2, '[]', 1, $3, 600, $4::text::image_upgrade_state, 'test', $3, $3)
        "#,
        uuid::Uuid::now_v7(),
        image,
        at,
        state,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_newest_release_no_upgrade_staged_is_staged_next(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let retry_after = now() - chrono::Duration::minutes(30);
    assert_eq!(repo.unstaged(retry_after).await.unwrap(), None);

    repo.publish(&release(OLD, 'a'), now() - chrono::Duration::hours(1))
        .await
        .unwrap()
        .unwrap();
    repo.publish(&release(NEW, 'b'), now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        repo.unstaged(retry_after).await.unwrap().unwrap().version,
        version(NEW)
    );

    // NEW's staging failed a minute ago: OLD is next, and NEW again later.
    upgrade_of(&pool, NEW, "failed", now() - chrono::Duration::minutes(1)).await;
    assert_eq!(
        repo.unstaged(retry_after).await.unwrap().unwrap().version,
        version(OLD)
    );
    upgrade_of(&pool, OLD, "done", now()).await;
    assert_eq!(repo.unstaged(retry_after).await.unwrap(), None);
    assert_eq!(
        repo.unstaged(now()).await.unwrap().unwrap().version,
        version(NEW)
    );
    assert!(repo.release(&version(OLD)).await.unwrap().unwrap().staged);
    assert!(!repo.release(&version(NEW)).await.unwrap().unwrap().staged);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_release_is_published_once_and_never_with_other_files(pool: PgPool) {
    let repo = PgComputerRepo::new(pool);

    let published = repo
        .publish(&release(NEW, 'a'), now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(published.version, version(NEW));
    assert_eq!(published.files, files('a'));
    // Again, later, with the same files: the stored release.
    assert_eq!(
        repo.publish(&release(NEW, 'a'), now() + chrono::Duration::hours(1))
            .await
            .unwrap(),
        Ok(published.clone())
    );
    assert_eq!(
        repo.publish(&release(NEW, 'b'), now()).await.unwrap(),
        Err(PublishRefusal::VersionReused)
    );
    assert_eq!(repo.releases(50).await.unwrap(), vec![published]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_version_an_upgrade_rolled_out_publishes_only_with_those_files(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool);
    host(&repo, "image-host", 32, 0, 3).await;
    let computer = bought(&repo, 1).await;
    start_image_upgrade(
        &repo,
        &NewImageUpgrade {
            image: version(OLD),
            sources: files('a')
                .files()
                .iter()
                .map(|file| ImageSource {
                    file: file.clone(),
                    url: SourceUrl::try_new("https://bucket/file.zst").unwrap(),
                })
                .collect(),
            computers: vec![computer.id],
            batch_size: 1,
            idle_wait: chrono::Duration::minutes(30),
            reconnect_timeout: chrono::Duration::minutes(10),
            created_by: "ci".to_owned(),
        },
        now(),
    )
    .await
    .unwrap()
    .unwrap();

    assert_eq!(
        repo.publish(&release(OLD, 'b'), now()).await.unwrap(),
        Err(PublishRefusal::VersionReused)
    );
    assert!(
        repo.publish(&release(OLD, 'a'), now())
            .await
            .unwrap()
            .is_ok()
    );
    let open = repo.open_upgrade().await.unwrap().unwrap();
    assert_eq!(
        (open.image, open.computers, open.finished),
        (version(OLD), 1, 0)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_desired_image_changes_only_from_what_was_read(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let by = Actor::try_new("operator").unwrap();

    assert_eq!(
        repo.set_desired(ImageFamily::Agent, None, &version(OLD), &by, now())
            .await
            .unwrap(),
        Err(SetDesiredRefusal::NotPublished)
    );
    repo.publish(&release(OLD, 'a'), now())
        .await
        .unwrap()
        .unwrap();
    repo.publish(&release(NEW, 'b'), now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        repo.set_desired(ImageFamily::Agent, None, &version(OLD), &by, now())
            .await
            .unwrap(),
        Err(SetDesiredRefusal::NotStaged)
    );
    for image in [OLD, NEW] {
        upgrade_of(&pool, image, "done", now()).await;
    }

    let set = repo
        .set_desired(ImageFamily::Agent, None, &version(OLD), &by, now())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (set.family, set.version.clone()),
        (ImageFamily::Agent, version(OLD))
    );
    // A second first set, or one from a stale read, changes nothing.
    assert_eq!(
        repo.set_desired(ImageFamily::Agent, None, &version(NEW), &by, now())
            .await
            .unwrap(),
        Err(SetDesiredRefusal::Changed(Some(version(OLD))))
    );
    assert_eq!(
        repo.set_desired(
            ImageFamily::Agent,
            Some(&version(NEW)),
            &version(NEW),
            &by,
            now()
        )
        .await
        .unwrap(),
        Err(SetDesiredRefusal::Changed(Some(version(OLD))))
    );
    repo.set_desired(
        ImageFamily::Agent,
        Some(&version(OLD)),
        &version(NEW),
        &by,
        now(),
    )
    .await
    .unwrap()
    .unwrap();
    repo.set_desired(ImageFamily::Regular, None, &version(OLD), &by, now())
        .await
        .unwrap()
        .unwrap();

    let desired = repo.desired().await.unwrap();
    assert_eq!(
        desired
            .iter()
            .map(|desired| (desired.family, desired.version.clone()))
            .collect::<Vec<_>>(),
        vec![
            (ImageFamily::Regular, version(OLD)),
            (ImageFamily::Agent, version(NEW)),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn running_awake_computers_off_the_image_on_firecracker_hosts_are_due(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "image-host", 64, 0, 3).await;
    sqlx::query!(
        "UPDATE hosted_runtime_host SET endpoint = 'https://host.example:8443', \
         server_certificate_pem = 'pem' WHERE id = $1",
        host.id.into_inner(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut computers = Vec::new();
    for id in 1..=5 {
        let computer = bought(&repo, id).await;
        changed(&repo, computer.id, Event::InstanceStarted, now()).await;
        changed(&repo, computer.id, Event::MacrodConnected, now()).await;
        computers.push(computer.id);
    }
    let [on_new, due, asleep, failed, _unimaged] = computers[..] else {
        unreachable!()
    };
    for computer in [on_new, due, asleep, failed] {
        let image = if computer == on_new { NEW } else { OLD };
        repo.record_image(computer, &GuestImage::try_new(image).unwrap())
            .await
            .unwrap();
    }
    sqlx::query!(
        "UPDATE hosted_runtime SET hibernated_at = $2 WHERE id = $1",
        asleep.as_uuid(),
        now(),
    )
    .execute(&pool)
    .await
    .unwrap();
    // `failed` rolled back from NEW a minute ago.
    let upgrade = uuid::Uuid::now_v7();
    sqlx::query!(
        r#"
        INSERT INTO image_upgrade (id, image, files, batch_size, idle_deadline_at,
            reconnect_timeout_seconds, created_by, finished_at)
        VALUES ($1, $2, '[]', 1, $3, 600, 'test', $3);
        "#,
        upgrade,
        NEW,
        now(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO image_upgrade_computer (upgrade_id, computer_id, position, state, new_image, updated_at)
        VALUES ($1, $2, 0, 'rolled_back', $3, $4)
        "#,
        upgrade,
        failed.as_uuid(),
        NEW,
        now() - chrono::Duration::minutes(1),
    )
    .execute(&pool)
    .await
    .unwrap();

    let convergence = repo
        .convergence(
            ImageFamily::Regular,
            &version(NEW),
            now() - chrono::Duration::minutes(30),
            50,
        )
        .await
        .unwrap();
    assert_eq!((convergence.converged, convergence.drifted), (1, 3));
    assert_eq!(convergence.due, vec![due]);

    // Past the retry delay the failed one is due again.
    let later = repo
        .convergence(ImageFamily::Regular, &version(NEW), now(), 50)
        .await
        .unwrap();
    assert_eq!(later.due, vec![due, failed]);

    // Another family's computers are not these.
    let agents = repo
        .convergence(ImageFamily::Agent, &version(NEW), now(), 50)
        .await
        .unwrap();
    assert_eq!(
        (agents.converged, agents.drifted, agents.due.len()),
        (0, 0, 0)
    );
}
