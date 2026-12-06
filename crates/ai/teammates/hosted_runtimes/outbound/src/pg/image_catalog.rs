//! [`ImageCatalog`] in `image_release` and `desired_image`, counting
//! computers in `hosted_runtime` and upgrades in `image_upgrade`.

use super::sql_types::{ImageFamily, UpgradeState};
use super::*;
use hosted_runtimes_core::image_admin::{
    Actor, Convergence, DesiredImage, ImageCatalog, ImageFamily as DomainImageFamily, ImageRelease,
    NewImageRelease, OpenUpgrade, PublishRefusal, SetDesiredRefusal, SourceSha,
};
use hosted_runtimes_core::image_upgrade::{ImageFiles, ImageVersion};

struct ReleaseRow {
    version: String,
    source_sha: String,
    files: serde_json::Value,
    published_by: String,
    published_at: DateTime<Utc>,
    staged: bool,
}

fn corrupt(error: impl std::fmt::Display) -> PgComputerError {
    PgComputerError::Corrupt(error.to_string())
}

impl TryFrom<ReleaseRow> for ImageRelease {
    type Error = PgComputerError;

    fn try_from(row: ReleaseRow) -> Result<Self, PgComputerError> {
        Ok(Self {
            version: ImageVersion::try_new(&row.version).map_err(corrupt)?,
            source_sha: SourceSha::try_new(&row.source_sha).map_err(corrupt)?,
            files: serde_json::from_value::<ImageFiles>(row.files)?,
            published_by: Actor::try_new(&row.published_by).map_err(corrupt)?,
            published_at: row.published_at,
            staged: row.staged,
        })
    }
}

struct DesiredRow {
    family: ImageFamily,
    version: String,
    set_by: String,
    set_at: DateTime<Utc>,
}

impl TryFrom<DesiredRow> for DesiredImage {
    type Error = PgComputerError;

    fn try_from(row: DesiredRow) -> Result<Self, PgComputerError> {
        Ok(Self {
            family: row.family.into(),
            version: ImageVersion::try_new(&row.version).map_err(corrupt)?,
            set_by: Actor::try_new(&row.set_by).map_err(corrupt)?,
            set_at: row.set_at,
        })
    }
}

impl PgComputerRepo {
    async fn desired_version(
        &self,
        family: DomainImageFamily,
    ) -> Result<Option<ImageVersion>, PgComputerError> {
        sqlx::query_scalar!(
            r#"SELECT version FROM desired_image WHERE family = $1"#,
            ImageFamily::from(family) as ImageFamily,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(|version| ImageVersion::try_new(&version).map_err(corrupt))
        .transpose()
    }
}

impl ImageCatalog for PgComputerRepo {
    type Err = PgComputerError;

    #[tracing::instrument(name = "computer.image_release.publish", skip_all, fields(image = %release.version), err)]
    async fn publish(
        &self,
        release: &NewImageRelease,
        now: DateTime<Utc>,
    ) -> Result<Result<ImageRelease, PublishRefusal>, PgComputerError> {
        // An upgrade rolled the version out before releases were published:
        // it names the files the version is.
        let rolled_out = sqlx::query_scalar!(
            "SELECT files FROM image_upgrade WHERE image = $1",
            release.version.as_str(),
        )
        .fetch_all(&self.pool)
        .await?;
        for files in rolled_out {
            if serde_json::from_value::<ImageFiles>(files)? != release.files {
                return Ok(Err(PublishRefusal::VersionReused));
            }
        }
        sqlx::query!(
            r#"
            INSERT INTO image_release (version, source_sha, files, published_by, published_at)
            VALUES ($1, $2, $3, $4, $5)
            ON CONFLICT (version) DO NOTHING
            "#,
            release.version.as_str(),
            release.source_sha.as_str(),
            serde_json::to_value(&release.files)?,
            release.published_by.as_str(),
            now,
        )
        .execute(&self.pool)
        .await?;
        let Some(stored) = ImageCatalog::release(self, &release.version).await? else {
            return Err(corrupt("a published release is missing"));
        };
        if stored.files != release.files || stored.source_sha != release.source_sha {
            return Ok(Err(PublishRefusal::VersionReused));
        }
        Ok(Ok(stored))
    }

    async fn release(
        &self,
        version: &ImageVersion,
    ) -> Result<Option<ImageRelease>, PgComputerError> {
        sqlx::query_as!(
            ReleaseRow,
            r#"
            SELECT version, source_sha, files, published_by, published_at,
                   EXISTS (
                       SELECT 1 FROM image_upgrade upgrade
                       WHERE upgrade.image = release.version
                         AND upgrade.state IN ('rolling', 'paused', 'done')
                   ) AS "staged!"
            FROM image_release release WHERE version = $1
            "#,
            version.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?
        .map(ImageRelease::try_from)
        .transpose()
    }

    async fn releases(&self, limit: u16) -> Result<Vec<ImageRelease>, PgComputerError> {
        sqlx::query_as!(
            ReleaseRow,
            r#"
            SELECT version, source_sha, files, published_by, published_at,
                   EXISTS (
                       SELECT 1 FROM image_upgrade upgrade
                       WHERE upgrade.image = release.version
                         AND upgrade.state IN ('rolling', 'paused', 'done')
                   ) AS "staged!"
            FROM image_release release
            ORDER BY published_at DESC, version DESC
            LIMIT $1
            "#,
            i64::from(limit),
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(ImageRelease::try_from)
        .collect()
    }

    async fn unstaged(
        &self,
        retry_after: DateTime<Utc>,
    ) -> Result<Option<ImageRelease>, PgComputerError> {
        sqlx::query_as!(
            ReleaseRow,
            r#"
            SELECT version, source_sha, files, published_by, published_at,
                   false AS "staged!"
            FROM image_release release
            WHERE NOT EXISTS (
                SELECT 1 FROM image_upgrade upgrade
                WHERE upgrade.image = release.version
                  AND (upgrade.state IN ('rolling', 'paused', 'done')
                       OR upgrade.updated_at > $1)
            )
            ORDER BY published_at DESC, version DESC
            LIMIT 1
            "#,
            retry_after,
        )
        .fetch_optional(&self.pool)
        .await?
        .map(ImageRelease::try_from)
        .transpose()
    }

    async fn desired(&self) -> Result<Vec<DesiredImage>, PgComputerError> {
        sqlx::query_as!(
            DesiredRow,
            r#"
            SELECT family AS "family: ImageFamily", version, set_by, set_at
            FROM desired_image
            ORDER BY family
            "#,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(DesiredImage::try_from)
        .collect()
    }

    #[tracing::instrument(name = "computer.desired_image.set", skip_all, fields(%family, image = %version), err)]
    async fn set_desired(
        &self,
        family: DomainImageFamily,
        expected: Option<&ImageVersion>,
        version: &ImageVersion,
        by: &Actor,
        now: DateTime<Utc>,
    ) -> Result<Result<DesiredImage, SetDesiredRefusal>, PgComputerError> {
        match ImageCatalog::release(self, version).await? {
            None => return Ok(Err(SetDesiredRefusal::NotPublished)),
            Some(release) if !release.staged => return Ok(Err(SetDesiredRefusal::NotStaged)),
            Some(_) => {}
        }
        // One statement either way, guarded on what the operator read.
        let row = match expected {
            None => {
                sqlx::query_as!(
                    DesiredRow,
                    r#"
                    INSERT INTO desired_image (family, version, set_by, set_at)
                    VALUES ($1, $2, $3, $4)
                    ON CONFLICT (family) DO NOTHING
                    RETURNING family AS "family: ImageFamily", version, set_by, set_at
                    "#,
                    ImageFamily::from(family) as ImageFamily,
                    version.as_str(),
                    by.as_str(),
                    now,
                )
                .fetch_optional(&self.pool)
                .await?
            }
            Some(expected) => {
                sqlx::query_as!(
                    DesiredRow,
                    r#"
                    UPDATE desired_image
                    SET version = $3, set_by = $4, set_at = $5
                    WHERE family = $1 AND version = $2
                    RETURNING family AS "family: ImageFamily", version, set_by, set_at
                    "#,
                    ImageFamily::from(family) as ImageFamily,
                    expected.as_str(),
                    version.as_str(),
                    by.as_str(),
                    now,
                )
                .fetch_optional(&self.pool)
                .await?
            }
        };
        match row {
            Some(row) => Ok(Ok(DesiredImage::try_from(row)?)),
            None => Ok(Err(SetDesiredRefusal::Changed(
                self.desired_version(family).await?,
            ))),
        }
    }

    #[tracing::instrument(name = "computer.image_convergence.read", skip_all, fields(%family, image = %version, converged = tracing::field::Empty, drifted = tracing::field::Empty, due = tracing::field::Empty), err)]
    async fn convergence(
        &self,
        family: DomainImageFamily,
        version: &ImageVersion,
        retry_after: DateTime<Utc>,
        limit: u16,
    ) -> Result<Convergence, PgComputerError> {
        let agent = family == DomainImageFamily::Agent;
        // Live computers of the family on Firecracker hosts (a host with an
        // endpoint) whose guest exists.
        let counts = sqlx::query!(
            r#"
            SELECT count(*) FILTER (WHERE computer.image = $2) AS "converged!",
                   count(*) FILTER (WHERE computer.image <> $2) AS "drifted!"
            FROM hosted_runtime computer
            JOIN hosted_runtime_host host ON host.id = computer.host_id
            WHERE host.endpoint IS NOT NULL
              AND computer.image IS NOT NULL
              AND (computer.state->'phase'->>'phase') <> 'destroying'
              AND (computer.agent_user_id IS NOT NULL) = $1
            "#,
            agent,
            version.as_str(),
        )
        .fetch_one(&self.pool)
        .await?;
        let due = if limit == 0 {
            Vec::new()
        } else {
            sqlx::query_scalar!(
                r#"
                SELECT computer.id
                FROM hosted_runtime computer
                JOIN hosted_runtime_host host ON host.id = computer.host_id
                WHERE host.endpoint IS NOT NULL
                  AND computer.image IS NOT NULL
                  AND computer.image <> $2
                  AND (computer.state->'phase'->>'phase') = 'running'
                  AND computer.hibernated_at IS NULL
                  AND (computer.agent_user_id IS NOT NULL) = $1
                  AND NOT EXISTS (
                      SELECT 1 FROM image_upgrade_computer attempt
                      WHERE attempt.computer_id = computer.id
                        AND attempt.new_image = $2
                        AND attempt.state IN ('failed', 'rolled_back', 'rollback_failed')
                        AND attempt.updated_at > $3
                  )
                ORDER BY computer.created_at, computer.id
                LIMIT $4
                "#,
                agent,
                version.as_str(),
                retry_after,
                i64::from(limit),
            )
            .fetch_all(&self.pool)
            .await?
            .into_iter()
            .map(ComputerId::new_from_uuid)
            .collect()
        };
        let convergence = Convergence {
            converged: u32::try_from(counts.converged)?,
            drifted: u32::try_from(counts.drifted)?,
            due,
        };
        let span = tracing::Span::current();
        span.record("converged", convergence.converged);
        span.record("drifted", convergence.drifted);
        span.record("due", convergence.due.len());
        Ok(convergence)
    }

    async fn open_upgrade(&self) -> Result<Option<OpenUpgrade>, PgComputerError> {
        let Some(row) = sqlx::query!(
            r#"
            SELECT upgrade.id, upgrade.image, upgrade.state AS "state: UpgradeState",
                   count(computer.computer_id) AS "computers!",
                   count(computer.computer_id) FILTER (
                       WHERE computer.state IN
                           ('upgraded', 'skipped', 'rolled_back', 'rollback_failed', 'failed')
                   ) AS "finished!"
            FROM image_upgrade upgrade
            LEFT JOIN image_upgrade_computer computer ON computer.upgrade_id = upgrade.id
            WHERE upgrade.finished_at IS NULL
            GROUP BY upgrade.id
            "#,
        )
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        Ok(Some(OpenUpgrade {
            id: row.id,
            image: ImageVersion::try_new(&row.image).map_err(corrupt)?,
            state: row.state.into(),
            computers: u32::try_from(row.computers)?,
            finished: u32::try_from(row.finished)?,
        }))
    }
}
