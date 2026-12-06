//! The production presentation tools over in-memory decks: the host the eval
//! runs `ReadPresentation`, `EditPresentation` and `RenderPresentation` in.

use ai_toolset::{RequestContext, ToolCallError, ToolResult};
use async_trait::async_trait;
use documents::domain::presentation::{
    PresentationFiles, PresentationService, PresentationWrite, StoredPresentation,
};
use documents::domain::rendered_images::{RenderedImageStore, StoredImage};
use documents::inbound::toolset::{EditPresentation, PresentationToolHost, SaveAsPresentation};
use entity_access::domain::models::{
    EditAccessLevel, Entity, EntityAccessReceipt, EntityPermission, EntityType, RequiredPermission,
    ViewAccessLevel,
};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::access_level::AccessLevel;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// The user every eval run acts as.
pub const EVAL_USER: &str = "macro|presentation-eval@macro.com";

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

/// A document's version id: how many versions it has.
fn version_id(versions: usize) -> i64 {
    i64::try_from(versions).unwrap_or(i64::MAX)
}

/// Rendered slide images, kept for the report.
#[derive(Default)]
pub struct MemoryImages {
    images: Mutex<Vec<(String, Vec<u8>)>>,
}

impl MemoryImages {
    /// How many images the tools rendered.
    pub fn count(&self) -> usize {
        self.images.lock().map(|i| i.len()).unwrap_or(0)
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

/// The eval's host: every call is authorized, decks live in memory.
#[derive(Clone)]
pub struct EvalHost {
    /// The decks.
    pub files: Arc<MemoryFiles>,
    /// Rendered slides.
    pub images: Arc<MemoryImages>,
    presentations: Arc<PresentationService>,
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

    /// The user the tools act for.
    pub fn user() -> MacroUserIdStr<'static> {
        MacroUserIdStr::try_from(EVAL_USER.to_owned()).expect("a valid user id")
    }
}

fn receipt<T: RequiredPermission>(
    user: &MacroUserIdStr<'static>,
    document_id: &str,
) -> anyhow::Result<EntityAccessReceipt<T>> {
    Ok(EntityAccessReceipt::try_new_authenticated_user(
        user.clone(),
        Entity {
            entity_id: document_id.to_owned(),
            entity_type: EntityType::Document,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Owner,
        },
    )?)
}

#[async_trait]
impl PresentationToolHost for EvalHost {
    fn presentations(&self) -> &PresentationService {
        &self.presentations
    }

    async fn view_receipt(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> anyhow::Result<EntityAccessReceipt<ViewAccessLevel>> {
        receipt(user, document_id)
    }

    async fn edit_receipt(
        &self,
        user: &MacroUserIdStr<'static>,
        document_id: &str,
    ) -> anyhow::Result<EntityAccessReceipt<EditAccessLevel>> {
        receipt(user, document_id)
    }

    async fn save_edited_copy(
        &self,
        tool: &EditPresentation,
        _save_as: &SaveAsPresentation,
        req: RequestContext,
    ) -> ToolResult<documents::inbound::toolset::EditPresentationResponse> {
        let failure = |e: anyhow::Error| ToolCallError {
            description: format!("{e:#}"),
            internal_error: e,
        };
        let view = receipt::<ViewAccessLevel>(&req.user_id, &tool.document_id).map_err(failure)?;
        let (bytes, mut outcome) = self
            .presentations
            .edited_copy(view, &tool.operations)
            .await
            .map_err(failure)?;
        let id = {
            let mut n = self
                .copies
                .lock()
                .map_err(|_| failure(anyhow::anyhow!("copy counter poisoned")))?;
            *n += 1;
            format!("019fd3b9-3c6c-7c05-89c2-{:012x}", *n)
        };
        self.files.put(&id, bytes);
        outcome.document_id = id;
        Ok(documents::inbound::toolset::EditPresentationResponse {
            outcome,
            preview: None,
            transient_model_media: Vec::new(),
        })
    }
}
