//! The artifact use cases: create, save, restore, read back, show and serve.

#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{EntityAccessAuth, EntityAccessReceipt};
use model_owner::CreationPrincipal;
use models_permissions::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};
use sha2::{Digest, Sha256};

use crate::domain::api::ArtifactsApi;
use crate::domain::error::ArtifactError;
use crate::domain::manifest::{self, INDEX};
use crate::domain::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, FileContent, FileSource, PageInput,
    Publisher, ServedFile, StoredFile, VersionNumber, VersionSummary,
};
use crate::domain::origins::ContentOrigins;
use crate::domain::policy;
use crate::domain::ports::{
    ArtifactDocuments, ArtifactObjects, ArtifactVersions, ArtifactsRollout, VersionSaved,
};
use crate::domain::token::{ContentTokens, Viewer};

/// How many versions' manifests the content router keeps in memory. Versions
/// are immutable, so a cached manifest is never stale.
const MANIFEST_CACHE_SIZE: usize = 1024;

/// Version manifests by artifact and number.
type ManifestCache = lru::LruCache<(String, VersionNumber), Arc<ArtifactVersion>>;

/// The artifact service over its ports.
pub struct ArtifactService<Versions, Objects, Documents, Rollout, Saved = ()> {
    versions: Versions,
    objects: Objects,
    documents: Documents,
    rollout: Rollout,
    tokens: ContentTokens,
    origins: ContentOrigins,
    manifests: Arc<Mutex<ManifestCache>>,
    saved: Saved,
}

impl<Versions, Objects, Documents, Rollout> ArtifactService<Versions, Objects, Documents, Rollout>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
{
    /// The service over its adapters, signing content tokens with `tokens`
    /// and serving from `origins`.
    pub fn new(
        versions: Versions,
        objects: Objects,
        documents: Documents,
        rollout: Rollout,
        tokens: ContentTokens,
        origins: ContentOrigins,
    ) -> Self {
        let size = NonZeroUsize::new(MANIFEST_CACHE_SIZE).unwrap_or(NonZeroUsize::MIN);
        Self {
            versions,
            objects,
            documents,
            rollout,
            tokens,
            origins,
            manifests: Arc::new(Mutex::new(lru::LruCache::new(size))),
            saved: (),
        }
    }

    /// The same service, telling `saved` of every version it stores.
    pub fn with_version_listener<Saved: VersionSaved>(
        self,
        saved: Saved,
    ) -> ArtifactService<Versions, Objects, Documents, Rollout, Saved> {
        ArtifactService {
            versions: self.versions,
            objects: self.objects,
            documents: self.documents,
            rollout: self.rollout,
            tokens: self.tokens,
            origins: self.origins,
            manifests: self.manifests,
            saved,
        }
    }
}

impl<Versions, Objects, Documents, Rollout, Saved>
    ArtifactService<Versions, Objects, Documents, Rollout, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Saved: VersionSaved,
{
    async fn require_enabled(&self, publisher: &Publisher) -> Result<(), ArtifactError> {
        if self.rollout.enabled_for(&publisher.user_id).await {
            Ok(())
        } else {
            Err(ArtifactError::NotEnabled)
        }
    }

    async fn document(
        &self,
        document_id: &str,
    ) -> Result<crate::domain::ports::ArtifactDocument, ArtifactError> {
        self.documents
            .get(document_id)
            .await?
            .ok_or(ArtifactError::NotFound)
    }

    async fn version_or_not_found(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> Result<ArtifactVersion, ArtifactError> {
        self.versions
            .version(document_id, number)
            .await?
            .ok_or(ArtifactError::VersionNotFound(number))
    }

    async fn current(&self, document_id: &str) -> Result<ArtifactVersion, ArtifactError> {
        // Every artifact is created with its first version, so a document
        // with none is one whose create failed partway.
        let number = self
            .versions
            .current_number(document_id)
            .await?
            .ok_or(ArtifactError::NotFound)?;
        self.version_or_not_found(document_id, number).await
    }

    /// Store a save's new bytes and resolve its reused ones against the
    /// version it was based on, giving the version's file table.
    async fn store_files(
        &self,
        document_id: &str,
        files: BTreeMap<String, FileSource>,
        base: Option<&ArtifactVersion>,
    ) -> Result<BTreeMap<String, StoredFile>, ArtifactError> {
        let mut stored = BTreeMap::new();
        for (path, source) in files {
            let content_type = manifest::content_type_for(&path)
                .ok_or_else(|| ArtifactError::InvalidPage(format!("{path} has no known type")))?
                .to_owned();
            let file = match source {
                FileSource::Bytes(bytes) => {
                    let sha256 = hex::encode(Sha256::digest(&bytes));
                    let size = bytes.len() as u64;
                    self.objects
                        .put(document_id, &sha256, &content_type, bytes)
                        .await?;
                    StoredFile {
                        sha256,
                        size,
                        content_type,
                    }
                }
                FileSource::Stored { sha256 } => {
                    let reused = base
                        .and_then(|base| base.files.values().find(|file| file.sha256 == sha256))
                        .ok_or_else(|| ArtifactError::UnknownContent(path.clone()))?;
                    StoredFile {
                        sha256,
                        size: reused.size,
                        content_type,
                    }
                }
            };
            stored.insert(path, file);
        }
        manifest::check_total_size(&stored)?;
        Ok(stored)
    }

    /// Save `page` as version `number`, after `base` (none for the first).
    async fn save(
        &self,
        document_id: &str,
        number: VersionNumber,
        base: Option<&ArtifactVersion>,
        page: PageInput,
        publisher: Publisher,
        now: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        let files = self.store_files(document_id, page.files, base).await?;
        let version = ArtifactVersion {
            document_id: document_id.to_owned(),
            number,
            files,
            scenes: page.scenes,
            runtime: page.runtime,
            declares: page.declares,
            message: page.message,
            publisher,
            created_at: now,
        };
        if self.versions.insert_next(&version).await? {
            self.saved.saved(base, &version).await;
            Ok(version)
        } else {
            let current = self
                .versions
                .current_number(document_id)
                .await?
                .unwrap_or_default();
            Err(ArtifactError::StaleBase {
                base: number - 1,
                current,
            })
        }
    }

    async fn cached_version(
        &self,
        document_id: &str,
        number: VersionNumber,
    ) -> Result<Arc<ArtifactVersion>, ArtifactError> {
        let key = (document_id.to_owned(), number);
        if let Some(version) = self
            .manifests
            .lock()
            .map_err(|_| ArtifactError::Internal(anyhow::anyhow!("manifest cache poisoned")))?
            .get(&key)
        {
            return Ok(Arc::clone(version));
        }

        let version = Arc::new(self.version_or_not_found(document_id, number).await?);
        self.manifests
            .lock()
            .map_err(|_| ArtifactError::Internal(anyhow::anyhow!("manifest cache poisoned")))?
            .put(key, Arc::clone(&version));
        Ok(version)
    }
}

impl<Versions, Objects, Documents, Rollout, Saved> ArtifactsApi
    for ArtifactService<Versions, Objects, Documents, Rollout, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Saved: VersionSaved,
{
    fn origins(&self) -> &ContentOrigins {
        &self.origins
    }

    /// Create an artifact document for `principal`, link sharing off, with
    /// `request.page` as version 1.
    #[tracing::instrument(
        name = "artifact.create",
        skip_all,
        fields(document_id = tracing::field::Empty, file_count = request.page.files.len()),
        err
    )]
    async fn create(
        &self,
        principal: &CreationPrincipal,
        request: CreateArtifact,
        now: DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        let publisher = Publisher {
            user_id: principal
                .user()
                .cloned()
                .ok_or(ArtifactError::NoActingUser)?,
            bot_id: principal.bot(),
        };
        self.require_enabled(&publisher).await?;
        manifest::validate_page(&request.page)?;
        if request
            .page
            .files
            .values()
            .any(|source| matches!(source, FileSource::Stored { .. }))
        {
            return Err(ArtifactError::InvalidPage(
                "a new artifact stores no content yet; send every file's bytes".to_owned(),
            ));
        }

        let document = self
            .documents
            .create(principal, &request.name, request.project_id)
            .await?;
        tracing::Span::current().record("document_id", document.document_id.as_str());

        match self
            .save(&document.document_id, 1, None, request.page, publisher, now)
            .await
        {
            Ok(current) => Ok(Artifact {
                document_id: document.document_id,
                name: document.name,
                current,
            }),
            Err(error) => {
                self.documents.discard(&document.document_id).await;
                Err(error)
            }
        }
    }

    /// Save `page` as the version after `base_version`, which must be the
    /// current one, so two writers never overwrite each other silently.
    #[tracing::instrument(
        name = "artifact.publish",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, base_version, file_count = page.files.len()),
        err
    )]
    async fn publish(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        base_version: VersionNumber,
        page: PageInput,
        now: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        let publisher = publisher_of(receipt.auth())?;
        self.require_enabled(&publisher).await?;
        let document_id = &receipt.entity().entity_id;
        self.document(document_id).await?;
        manifest::validate_page(&page)?;

        let current = self
            .versions
            .current_number(document_id)
            .await?
            .unwrap_or(0);
        if current != base_version {
            return Err(ArtifactError::StaleBase {
                base: base_version,
                current,
            });
        }
        let base = self.version_or_not_found(document_id, base_version).await?;
        self.save(
            document_id,
            base_version + 1,
            Some(&base),
            page,
            publisher,
            now,
        )
        .await
    }

    /// Save version `number` again as the version after `base_version`.
    #[tracing::instrument(
        name = "artifact.restore",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, number, base_version),
        err
    )]
    async fn restore(
        &self,
        receipt: &EntityAccessReceipt<EditAccessLevel>,
        number: VersionNumber,
        base_version: VersionNumber,
        message: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        let publisher = publisher_of(receipt.auth())?;
        self.require_enabled(&publisher).await?;
        let document_id = &receipt.entity().entity_id;
        self.document(document_id).await?;
        let old = self.version_or_not_found(document_id, number).await?;

        let current = self
            .versions
            .current_number(document_id)
            .await?
            .unwrap_or(0);
        if current != base_version {
            return Err(ArtifactError::StaleBase {
                base: base_version,
                current,
            });
        }
        let version = ArtifactVersion {
            document_id: document_id.clone(),
            number: base_version + 1,
            files: old.files,
            scenes: old.scenes,
            runtime: old.runtime,
            declares: old.declares,
            message: Some(message.unwrap_or_else(|| format!("Restored version {number}"))),
            publisher,
            created_at: now,
        };
        if self.versions.insert_next(&version).await? {
            let base = self.version_or_not_found(document_id, base_version).await?;
            self.saved.saved(Some(&base), &version).await;
            Ok(version)
        } else {
            Err(ArtifactError::StaleBase {
                base: base_version,
                current: self
                    .versions
                    .current_number(document_id)
                    .await?
                    .unwrap_or_default(),
            })
        }
    }

    /// The artifact and the version it serves.
    #[tracing::instrument(name = "artifact.get", skip_all, fields(document_id = %receipt.entity().entity_id), err)]
    async fn artifact(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Artifact, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        let current = self.current(&document.document_id).await?;
        Ok(Artifact {
            document_id: document.document_id,
            name: document.name,
            current,
        })
    }

    /// The artifact's versions, newest first.
    #[tracing::instrument(name = "artifact.versions", skip_all, fields(document_id = %receipt.entity().entity_id), err)]
    async fn versions(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<VersionSummary>, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        self.versions.summaries(&document.document_id).await
    }

    /// One version.
    #[tracing::instrument(name = "artifact.version", skip_all, fields(document_id = %receipt.entity().entity_id, number), err)]
    async fn version(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: VersionNumber,
    ) -> Result<ArtifactVersion, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        self.version_or_not_found(&document.document_id, number)
            .await
    }

    /// Every file of version `number` with its bytes, so an agent can read
    /// back the source it will change.
    #[tracing::instrument(name = "artifact.files", skip_all, fields(document_id = %receipt.entity().entity_id, number, bytes = tracing::field::Empty), err)]
    async fn files(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: VersionNumber,
    ) -> Result<Vec<FileContent>, ArtifactError> {
        let version = self.version(receipt, number).await?;
        let mut files = Vec::with_capacity(version.files.len());
        for (path, file) in version.files {
            let bytes = self.objects.get(&version.document_id, &file.sha256).await?;
            files.push(FileContent {
                path,
                file,
                bytes: bytes.to_vec(),
            });
        }
        let total: usize = files.iter().map(|file| file.bytes.len()).sum();
        tracing::Span::current().record("bytes", total);
        Ok(files)
    }

    /// What the frame needs to show version `number` (the current one when
    /// `None`), opened at `scene` when one is named, to the receipt's viewer.
    #[tracing::instrument(name = "artifact.view", skip_all, fields(document_id = %receipt.entity().entity_id, version = tracing::field::Empty, scene = scene.as_deref()), err)]
    async fn view(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        number: Option<VersionNumber>,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<ArtifactView, ArtifactError> {
        // Public links come later, with their own visitor view; until then
        // every viewer is a signed-in person.
        let viewer = receipt
            .acting_user_id()
            .cloned()
            .map(Viewer::Person)
            .ok_or(ArtifactError::NotFound)?;
        let document = self.document(&receipt.entity().entity_id).await?;
        let version = match number {
            Some(number) => {
                self.version_or_not_found(&document.document_id, number)
                    .await?
            }
            None => self.current(&document.document_id).await?,
        };
        tracing::Span::current().record("version", version.number);

        let path = match &scene {
            Some(id) => version
                .scenes
                .iter()
                .find(|candidate| &candidate.id == id)
                .map(|found| found.path.clone())
                .ok_or_else(|| ArtifactError::SceneNotFound(id.clone()))?,
            None => INDEX.to_owned(),
        };

        let issued = self
            .tokens
            .issue(&document.document_id, version.number, &viewer, now)?;
        let page_url = self
            .origins
            .page_url(&document.document_id, &issued.token, &path);
        Ok(ArtifactView {
            version: version.number,
            scene,
            frame_url: self
                .origins
                .frame_url(&document.document_id, version.number, &page_url),
            page_url,
            token: issued.token,
            expires_at: issued.expires_at,
        })
    }

    /// The file at `path` (`index.html` when empty or a directory) of the
    /// version `token` opens on `document_id`'s origin. HTML gets the runtime
    /// stub the version pins.
    #[tracing::instrument(name = "artifact.content", skip_all, fields(document_id, version = tracing::field::Empty, path, viewer = tracing::field::Empty), err(level = tracing::Level::INFO))]
    async fn content(
        &self,
        document_id: &str,
        token: &str,
        path: &str,
        now: DateTime<Utc>,
    ) -> Result<ServedFile, ArtifactError> {
        let grant = self.tokens.verify(token, document_id, now)?;
        let span = tracing::Span::current();
        span.record("version", grant.version);
        span.record("viewer", grant.viewer.as_str());

        let path = if path.is_empty() || path.ends_with('/') {
            format!("{path}{INDEX}")
        } else {
            path.to_owned()
        };
        let version = self.cached_version(document_id, grant.version).await?;
        let file = version.files.get(&path).ok_or(ArtifactError::NotFound)?;
        let bytes = self.objects.get(document_id, &file.sha256).await?;

        if manifest::is_html(&path) {
            return Ok(ServedFile {
                bytes: bytes::Bytes::from(policy::inject_runtime(&bytes, version.runtime)),
                content_type: file.content_type.clone(),
                etag: format!("{}-runtime-{}", file.sha256, version.runtime.as_str()),
            });
        }
        Ok(ServedFile {
            bytes,
            content_type: file.content_type.clone(),
            etag: file.sha256.clone(),
        })
    }
}

/// Who a save is attributed to: the person, and the bot acting for them.
fn publisher_of(auth: &EntityAccessAuth) -> Result<Publisher, ArtifactError> {
    match auth {
        EntityAccessAuth::Authenticated(user_id) => Ok(Publisher {
            user_id: user_id.clone(),
            bot_id: None,
        }),
        EntityAccessAuth::Bot(bot) => Ok(Publisher {
            user_id: bot
                .scope()
                .acting_user_id()
                .cloned()
                .ok_or(ArtifactError::NoActingUser)?,
            bot_id: Some(bot.bot_id()),
        }),
        EntityAccessAuth::Unauthenticated | EntityAccessAuth::Internal => {
            Err(ArtifactError::NoActingUser)
        }
    }
}
