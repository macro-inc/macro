//! In-memory decks behind the production presentation service: what the
//! eval's storage stub serves Code Mode programs from.

use agent_code_mode::domain::{
    ModelImage, ModelImageMediaType, ModelImages, ModelMediaType, StaticFileId,
};
use async_trait::async_trait;
use documents::domain::presentation::{
    PresentationFiles, PresentationService, PresentationWrite, StoredPresentation,
};
use documents::domain::rendered_images::{RenderedImageStore, StoredImage};
use entity_access::domain::models::{
    Entity, EntityAccessReceipt, EntityPermission, EntityType, RequiredPermission,
};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::AccessLevel;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The user every eval run acts as: the owner of the agent session the
/// programs run in.
pub const EVAL_USER: &str = "macro|owner@example.com";

/// The document id of a case's deck.
pub const DECK_ID: &str = "019fd3b9-3c6c-7c05-89c2-a27f01218140";

/// Decks by document id, every version kept.
#[derive(Default)]
pub struct MemoryFiles {
    versions: Mutex<BTreeMap<String, Vec<Vec<u8>>>>,
}

impl MemoryFiles {
    /// Stores `bytes` as a document's newest version.
    pub fn put(&self, document_id: &str, bytes: Vec<u8>) {
        if let Ok(mut versions) = self.versions.lock() {
            versions
                .entry(document_id.to_owned())
                .or_default()
                .push(bytes);
        }
    }

    /// The newest version of a document.
    pub fn latest(&self, document_id: &str) -> Option<Vec<u8>> {
        self.versions
            .lock()
            .ok()?
            .get(document_id)
            .and_then(|v| v.last().cloned())
    }

    /// Documents other than `except`, which an edit created as copies.
    pub fn others(&self, except: &str) -> Vec<String> {
        self.versions
            .lock()
            .map(|v| v.keys().filter(|k| *k != except).cloned().collect())
            .unwrap_or_default()
    }
}

/// A document's version id: how many versions it has.
fn version_id(versions: usize) -> i64 {
    i64::try_from(versions).unwrap_or(i64::MAX)
}

#[async_trait]
impl PresentationFiles for MemoryFiles {
    async fn read(&self, document_id: &str) -> anyhow::Result<StoredPresentation> {
        let versions = self
            .versions
            .lock()
            .map_err(|_| anyhow::anyhow!("deck store poisoned"))?;
        let stored = versions
            .get(document_id)
            .ok_or_else(|| anyhow::anyhow!("no presentation {document_id}"))?;
        let bytes = stored
            .last()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no presentation {document_id}"))?;
        Ok(StoredPresentation {
            bytes,
            version: version_id(stored.len()),
        })
    }

    async fn write(
        &self,
        document_id: &str,
        bytes: Vec<u8>,
        expected: i64,
    ) -> anyhow::Result<PresentationWrite> {
        let mut versions = self
            .versions
            .lock()
            .map_err(|_| anyhow::anyhow!("deck store poisoned"))?;
        let stored = versions.entry(document_id.to_owned()).or_default();
        let latest = version_id(stored.len());
        if latest != expected {
            return Ok(PresentationWrite::Conflict { latest });
        }
        stored.push(bytes);
        Ok(PresentationWrite::Saved {
            version: version_id(stored.len()),
        })
    }
}

/// Rendered slide images, by static file id (`image-1`, `image-2`...).
#[derive(Default)]
pub struct MemoryImages {
    images: Mutex<Vec<(String, Vec<u8>)>>,
}

impl MemoryImages {
    /// How many images were rendered.
    pub fn count(&self) -> usize {
        self.images.lock().map(|i| i.len()).unwrap_or(0)
    }

    /// The PNG stored as `file_id`.
    pub fn png(&self, file_id: &str) -> Option<Vec<u8>> {
        let index = file_id
            .strip_prefix("image-")?
            .parse::<usize>()
            .ok()?
            .checked_sub(1)?;
        self.images
            .lock()
            .ok()?
            .get(index)
            .map(|(_, png)| png.clone())
    }
}

#[async_trait]
impl RenderedImageStore for MemoryImages {
    async fn save_png(
        &self,
        _owner: &MacroUserIdStr<'static>,
        name: &str,
        png: Vec<u8>,
    ) -> anyhow::Result<StoredImage> {
        let mut images = self
            .images
            .lock()
            .map_err(|_| anyhow::anyhow!("image store poisoned"))?;
        let file_id = format!("image-{}", images.len() + 1);
        images.push((name.to_owned(), png));
        Ok(StoredImage {
            url: format!("memory://{file_id}"),
            file_id,
        })
    }

    async fn read_png(&self, file_id: &str, name_prefix: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let index: Option<usize> = file_id
            .strip_prefix("image-")
            .and_then(|n| n.parse::<usize>().ok())
            .and_then(|n| n.checked_sub(1));
        let images = self
            .images
            .lock()
            .map_err(|_| anyhow::anyhow!("image store poisoned"))?;
        Ok(index
            .and_then(|i| images.get(i))
            .filter(|(name, _)| name.starts_with(name_prefix))
            .map(|(_, png)| png.clone()))
    }
}

/// A program's returned images reach the model from the same store.
#[async_trait]
impl ModelImages for MemoryImages {
    async fn load_png(
        &self,
        file: &StaticFileId,
        _owner: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<ModelImage> {
        use base64::Engine as _;
        let png = self
            .png(file.as_ref())
            .ok_or_else(|| anyhow::anyhow!("no image {}", file.as_ref()))?;
        Ok(ModelImage {
            r#type: ModelMediaType::Image,
            media_type: ModelImageMediaType::Png,
            data: base64::engine::general_purpose::STANDARD.encode(png),
        })
    }
}

/// One case's decks: every call is authorized, decks live in memory.
#[derive(Clone)]
pub struct EvalHost {
    /// The decks.
    pub files: Arc<MemoryFiles>,
    /// Rendered slides.
    pub images: Arc<MemoryImages>,
    /// The production presentation service over them.
    pub presentations: Arc<PresentationService>,
    copies: Arc<Mutex<u32>>,
}

impl EvalHost {
    /// A host holding `deck` as [`DECK_ID`].
    pub fn with_deck(deck: Vec<u8>) -> Self {
        let files = Arc::new(MemoryFiles::default());
        files.put(DECK_ID, deck);
        let images = Arc::new(MemoryImages::default());
        let presentations =
            Arc::new(PresentationService::new(files.clone()).with_images(images.clone()));
        Self {
            files,
            images,
            presentations,
            copies: Arc::new(Mutex::new(0)),
        }
    }

    /// The user the programs act for.
    pub fn user() -> MacroUserIdStr<'static> {
        MacroUserIdStr::try_from(EVAL_USER.to_owned()).expect("a valid user id")
    }

    /// An owner's receipt for `document_id`.
    pub fn receipt<T: RequiredPermission>(
        document_id: &str,
    ) -> anyhow::Result<EntityAccessReceipt<T>> {
        Ok(EntityAccessReceipt::try_new_authenticated_user(
            Self::user(),
            Entity {
                entity_id: document_id.to_owned(),
                entity_type: EntityType::Document,
            },
            EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            },
        )?)
    }

    /// Stores `bytes` as a new deck and returns its id.
    pub fn store_new(&self, bytes: Vec<u8>) -> anyhow::Result<String> {
        let id = {
            let mut n = self
                .copies
                .lock()
                .map_err(|_| anyhow::anyhow!("copy counter poisoned"))?;
            *n += 1;
            format!("019fd3b9-3c6c-7c05-89c2-{:012x}", *n)
        };
        self.files.put(&id, bytes);
        Ok(id)
    }
}
