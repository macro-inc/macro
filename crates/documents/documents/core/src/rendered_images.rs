//! Rendered images of documents (Canvas and presentation renders), kept as
//! files the caller owns so a model, a program or a viewer can find them again.

use macro_user_id::user_id::MacroUserIdStr;

/// A rendered PNG in image storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredImage {
    /// Storage id of the image.
    pub file_id: String,
    /// Permanent link to the image bytes; anyone with it can open them.
    pub url: String,
}

/// Keeps rendered PNGs and reads them back by name. Callers name a render
/// after its document, so a read checked for one document asks only for
/// names of that document's renders.
// async_trait: routes and tools hold the store as `Arc<dyn RenderedImageStore>`.
#[async_trait::async_trait]
pub trait RenderedImageStore: Send + Sync + 'static {
    /// Store a PNG owned by `owner` under the file name `name`.
    async fn save_png(
        &self,
        owner: &MacroUserIdStr<'static>,
        name: &str,
        png: Vec<u8>,
    ) -> anyhow::Result<StoredImage>;

    /// The bytes of `file_id` when it is a PNG whose name starts with
    /// `name_prefix`, and `None` when it is not (or does not exist).
    async fn read_png(&self, file_id: &str, name_prefix: &str) -> anyhow::Result<Option<Vec<u8>>>;
}

/// Used where no image storage is wired: every call fails with a clear message.
pub struct NoRenderedImages;

#[async_trait::async_trait]
impl RenderedImageStore for NoRenderedImages {
    async fn save_png(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _name: &str,
        _png: Vec<u8>,
    ) -> anyhow::Result<StoredImage> {
        anyhow::bail!("rendered images cannot be stored from this host")
    }

    async fn read_png(
        &self,
        _file_id: &str,
        _name_prefix: &str,
    ) -> anyhow::Result<Option<Vec<u8>>> {
        anyhow::bail!("rendered images cannot be read from this host")
    }
}

/// In-memory store for tests (feature `test-utils`).
#[cfg(any(test, feature = "test-utils"))]
pub mod fake;
