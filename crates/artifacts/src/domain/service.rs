//! The artifact use cases: create, save, restore, read back, show and serve,
//! its own database (`database`), and public links (`public`).

mod database;
mod public;
mod remix;
#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use databases::domain::models::{AppliedOps, OpBatch};
use entity_access::domain::models::{
    AdminTeamRole, EntityAccessAuth, EntityAccessReceipt, MemberTeamRole,
};
use model_owner::CreationPrincipal;
use models_permissions::share_permission::access_level::{
    CommentAccessLevel, EditAccessLevel, OwnerAccessLevel, ViewAccessLevel,
};
use sha2::{Digest, Sha256};

use crate::domain::api::ArtifactsApi;
use crate::domain::error::ArtifactError;
use crate::domain::manifest::{self, INDEX};
use crate::domain::models::{
    Artifact, ArtifactVersion, ArtifactView, Audience, CreateArtifact, DatabaseDeclaration,
    FileContent, FileSource, OpenReport, PageInput, Publisher, RemixArtifact, ReportDecision,
    ServedFile, StoredFile, TeamArtifactSettings, VersionNumber, VersionSummary, VisitorView,
};
use crate::domain::origins::ContentOrigins;
use crate::domain::policy;
use crate::domain::ports::{
    ArtifactDatabases, ArtifactDocument, ArtifactDocuments, ArtifactObjects, ArtifactPolicies,
    ArtifactRecords, ArtifactReports, ArtifactVersions, ArtifactsRollout, VersionSaved,
};
use crate::domain::token::{ContentTokens, Viewer};

/// How many versions' manifests the content router keeps in memory. Versions
/// are immutable, so a cached manifest is never stale.
const MANIFEST_CACHE_SIZE: usize = 1024;

/// Version manifests by artifact and number.
type ManifestCache = lru::LruCache<(String, VersionNumber), Arc<ArtifactVersion>>;

/// The adapters the artifact service runs over.
pub struct ArtifactPorts<Versions, Objects, Documents, Rollout, Records, Databases> {
    /// Saved versions.
    pub versions: Versions,
    /// File bytes.
    pub objects: Objects,
    /// The documents artifacts are.
    pub documents: Documents,
    /// Who artifacts are turned on for.
    pub rollout: Rollout,
    /// The `artifacts` table, team policy and reports.
    pub records: Records,
    /// The databases artifacts keep their own data in.
    pub databases: Databases,
}

/// The artifact service over its ports.
pub struct ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved = ()> {
    versions: Versions,
    objects: Objects,
    documents: Documents,
    rollout: Rollout,
    records: Records,
    databases: Databases,
    tokens: ContentTokens,
    origins: ContentOrigins,
    manifests: Arc<Mutex<ManifestCache>>,
    saved: Saved,
}

impl<Versions, Objects, Documents, Rollout, Records, Databases>
    ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Records: ArtifactRecords + ArtifactPolicies + ArtifactReports,
    Databases: ArtifactDatabases,
{
    /// The service over its adapters, signing content tokens with `tokens`
    /// and serving from `origins`.
    pub fn new(
        ports: ArtifactPorts<Versions, Objects, Documents, Rollout, Records, Databases>,
        tokens: ContentTokens,
        origins: ContentOrigins,
    ) -> Self {
        let size = NonZeroUsize::new(MANIFEST_CACHE_SIZE).unwrap_or(NonZeroUsize::MIN);
        Self {
            versions: ports.versions,
            objects: ports.objects,
            documents: ports.documents,
            rollout: ports.rollout,
            records: ports.records,
            databases: ports.databases,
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
    ) -> ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved> {
        ArtifactService {
            versions: self.versions,
            objects: self.objects,
            documents: self.documents,
            rollout: self.rollout,
            records: self.records,
            databases: self.databases,
            tokens: self.tokens,
            origins: self.origins,
            manifests: self.manifests,
            saved,
        }
    }
}

impl<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
    ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Records: ArtifactRecords + ArtifactPolicies + ArtifactReports,
    Databases: ArtifactDatabases,
    Saved: VersionSaved,
{
    /// Share a new artifact with the channel its agent session was started
    /// in. A failure leaves it private, as if made in a private chat: the
    /// artifact exists either way, and its owner can still share it.
    async fn share_with_origin_channel(&self, document_id: &str, session_id: uuid::Uuid) {
        match self
            .records
            .share_with_origin_channel(document_id, session_id)
            .await
        {
            Ok(Some(channel_id)) => {
                tracing::Span::current()
                    .record("shared_channel", tracing::field::display(channel_id));
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(error = ?error, "failed to share a new artifact with its channel");
            }
        }
    }

    async fn require_enabled(&self, publisher: &Publisher) -> Result<(), ArtifactError> {
        if self.rollout.enabled_for(&publisher.user_id).await {
            Ok(())
        } else {
            Err(ArtifactError::NotEnabled)
        }
    }

    async fn document(&self, document_id: &str) -> Result<ArtifactDocument, ArtifactError> {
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

    /// The frame and page URLs, with a content token for `viewer`, that show
    /// `version` opened at `scene` (`index.html` when none is named).
    fn view_of(
        &self,
        version: &ArtifactVersion,
        scene: Option<String>,
        viewer: &Viewer,
        now: DateTime<Utc>,
    ) -> Result<ArtifactView, ArtifactError> {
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
            .issue(&version.document_id, version.number, viewer, now)?;
        let page_url = self
            .origins
            .page_url(&version.document_id, &issued.token, &path);
        Ok(ArtifactView {
            version: version.number,
            scene,
            frame_url: self
                .origins
                .frame_url(&version.document_id, version.number, &page_url),
            page_url,
            token: issued.token,
            expires_at: issued.expires_at,
        })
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

impl<Versions, Objects, Documents, Rollout, Records, Databases, Saved> ArtifactsApi
    for ArtifactService<Versions, Objects, Documents, Rollout, Records, Databases, Saved>
where
    Versions: ArtifactVersions,
    Objects: ArtifactObjects,
    Documents: ArtifactDocuments,
    Rollout: ArtifactsRollout,
    Records: ArtifactRecords + ArtifactPolicies + ArtifactReports,
    Databases: ArtifactDatabases,
    Saved: VersionSaved,
{
    fn origins(&self) -> &ContentOrigins {
        &self.origins
    }

    /// Create an artifact document for `principal`, link sharing off, with
    /// `request.page` as version 1, shared at "Can use" with the channel its
    /// agent session was started in.
    #[tracing::instrument(
        name = "artifact.create",
        skip_all,
        fields(
            document_id = tracing::field::Empty,
            file_count = request.page.files.len(),
            origin_session = ?request.origin_session,
            shared_channel = tracing::field::Empty,
        ),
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

        // The `artifacts` row, the database version 1 declares and version
        // 1 itself all land, or the document goes, taking its row with it,
        // and so does a database made for it.
        let mut page = request.page;
        let mut created_database = None;
        let saved = async {
            self.records.insert(&document.document_id, None).await?;
            created_database = self
                .resolve_database(&document, &mut page.declares, &publisher)
                .await?;
            self.save(&document.document_id, 1, None, page, publisher, now)
                .await
        }
        .await;
        match saved {
            Ok(current) => {
                if let Some(session_id) = request.origin_session {
                    self.share_with_origin_channel(&document.document_id, session_id)
                        .await;
                }
                Ok(Artifact {
                    database_id: declared_database_id(&current),
                    document_id: document.document_id,
                    name: document.name,
                    remixed_from: None,
                    current,
                })
            }
            Err(error) => {
                if let Some(database_id) = created_database {
                    self.databases.discard(database_id).await;
                }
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
        let document = self.document(document_id).await?;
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
        // A database made here stays attached even when the save below loses
        // a race: it is the artifact's from now on, and the next save keeps it.
        let mut page = page;
        self.resolve_database(&document, &mut page.declares, &publisher)
            .await?;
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
        let document = self.document(document_id).await?;
        let mut old = self.version_or_not_found(document_id, number).await?;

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
        // The database's structure is not versioned with the page: a
        // restored version keeps the database the artifact keeps now, and an
        // old one whose database was since removed gets a new one of its own.
        if old.declares.database.is_some() {
            old.declares.database = Some(DatabaseDeclaration::Own(true));
            self.resolve_database(&document, &mut old.declares, &publisher)
                .await?;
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
        self.refuse_visitor(receipt).await?;
        let document = self.document(&receipt.entity().entity_id).await?;
        let current = self.current(&document.document_id).await?;
        let database_id = self.records.database(&document.document_id).await?;
        let remixed_from = self.records.remix_origin(&document.document_id).await?;
        Ok(Artifact {
            document_id: document.document_id,
            name: document.name,
            database_id,
            remixed_from,
            current,
        })
    }

    /// Remix the receipt's artifact for `principal`: a new artifact they own,
    /// link sharing off, with the current version's files and declarations
    /// as its version 1.
    #[tracing::instrument(
        name = "artifact.remix",
        skip_all,
        fields(
            source_id = %receipt.entity().entity_id,
            version = tracing::field::Empty,
            document_id = tracing::field::Empty,
            origin_session = ?request.origin_session,
            shared_channel = tracing::field::Empty,
            shared_reads_copied = tracing::field::Empty,
        ),
        err
    )]
    async fn remix(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        principal: &CreationPrincipal,
        request: RemixArtifact,
        now: DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        self.remix_artifact(receipt, principal, request, now).await
    }

    /// The artifact's versions, newest first.
    #[tracing::instrument(name = "artifact.versions", skip_all, fields(document_id = %receipt.entity().entity_id), err)]
    async fn versions(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<VersionSummary>, ArtifactError> {
        self.refuse_visitor(receipt).await?;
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
        self.refuse_visitor(receipt).await?;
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
        // A visitor arrives by the public link, through `visitor_view`; this
        // route is for a signed-in person.
        let viewer = receipt
            .acting_user_id()
            .cloned()
            .map(Viewer::Person)
            .ok_or(ArtifactError::NotFound)?;
        self.refuse_visitor(receipt).await?;
        let document = self.document(&receipt.entity().entity_id).await?;
        let version = match number {
            Some(number) => {
                self.version_or_not_found(&document.document_id, number)
                    .await?
            }
            None => self.current(&document.document_id).await?,
        };
        tracing::Span::current().record("version", version.number);
        self.view_of(&version, scene, &viewer, now)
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

    #[tracing::instrument(
        name = "artifact.audience",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, audience = tracing::field::Empty),
        err
    )]
    async fn audience(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Audience, ArtifactError> {
        let audience = self.audience_of(receipt).await?;
        tracing::Span::current().record("audience", tracing::field::debug(audience));
        Ok(audience)
    }

    #[tracing::instrument(
        name = "artifact.sees_own_database",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, sees = tracing::field::Empty),
        err
    )]
    async fn sees_own_database(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<bool, ArtifactError> {
        let document_id = &receipt.entity().entity_id;
        let sees = if self.records.database(document_id).await?.is_none() {
            true
        } else {
            match receipt.acting_user_id() {
                Some(user) => self
                    .documents
                    .granted_level(document_id, user)
                    .await?
                    .is_some(),
                None => false,
            }
        };
        tracing::Span::current().record("sees", sees);
        Ok(sees)
    }

    #[tracing::instrument(
        name = "artifact.database_rows",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, database_id = tracing::field::Empty, ops = batch.ops.len()),
        err(level = tracing::Level::INFO)
    )]
    async fn apply_database_rows(
        &self,
        receipt: &EntityAccessReceipt<CommentAccessLevel>,
        batch: OpBatch,
    ) -> Result<AppliedOps, ArtifactError> {
        self.apply_rows(receipt, batch).await
    }

    #[tracing::instrument(
        name = "artifact.visitor_view",
        skip_all,
        fields(document_id = %document_id, version = tracing::field::Empty, scene = scene.as_deref()),
        err(level = tracing::Level::INFO)
    )]
    async fn visitor_view(
        &self,
        document_id: &str,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<VisitorView, ArtifactError> {
        let document = self.serving_document(document_id).await?;
        self.visitor_view_of(document, scene, now).await
    }

    #[tracing::instrument(
        name = "artifact.visitor_preview",
        skip_all,
        fields(document_id = %receipt.entity().entity_id, version = tracing::field::Empty, scene = scene.as_deref()),
        err
    )]
    async fn preview_visitor_view(
        &self,
        receipt: &EntityAccessReceipt<OwnerAccessLevel>,
        scene: Option<String>,
        now: DateTime<Utc>,
    ) -> Result<VisitorView, ArtifactError> {
        let document = self.document(&receipt.entity().entity_id).await?;
        self.visitor_view_of(document, scene, now).await
    }

    #[tracing::instrument(name = "artifact.report", skip_all, fields(document_id = %document_id, version = tracing::field::Empty), err(level = tracing::Level::INFO))]
    async fn report(&self, document_id: &str, reason: String) -> Result<(), ArtifactError> {
        self.report_page(document_id, reason).await
    }

    #[tracing::instrument(name = "artifact.team_settings", skip_all, fields(team_id = %receipt.entity().entity_id), err)]
    async fn team_settings(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        self.records
            .team_settings(public::team_of(receipt.entity())?)
            .await
    }

    #[tracing::instrument(
        name = "artifact.update_team_settings",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, public_links_enabled = settings.public_links_enabled),
        err
    )]
    async fn update_team_settings(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        settings: TeamArtifactSettings,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        self.records
            .set_team_settings(public::team_of(receipt.entity())?, settings)
            .await
    }

    #[tracing::instrument(name = "artifact.open_reports", skip_all, fields(team_id = %receipt.entity().entity_id, count = tracing::field::Empty), err)]
    async fn open_reports(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Vec<OpenReport>, ArtifactError> {
        let reports = self
            .records
            .open_reports(public::team_of(receipt.entity())?)
            .await?;
        tracing::Span::current().record("count", reports.len());
        Ok(reports)
    }

    #[tracing::instrument(
        name = "artifact.review_reports",
        skip_all,
        fields(team_id = %receipt.entity().entity_id, document_id = %document_id, decision = ?decision, closed = tracing::field::Empty),
        err
    )]
    async fn review_reports(
        &self,
        receipt: &EntityAccessReceipt<AdminTeamRole>,
        document_id: &str,
        decision: ReportDecision,
    ) -> Result<(), ArtifactError> {
        self.review(receipt, document_id, decision).await
    }
}

/// The database a saved version names, which is the one its artifact keeps:
/// a save resolves the declaration to an id before it is stored.
fn declared_database_id(version: &ArtifactVersion) -> Option<uuid::Uuid> {
    match version.declares.database {
        Some(DatabaseDeclaration::Id(id)) => Some(id),
        Some(DatabaseDeclaration::Own(_)) | None => None,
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
