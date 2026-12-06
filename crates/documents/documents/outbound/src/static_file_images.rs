//! Keeps rendered document images as static files owned by the caller.

use documents_core::rendered_images::{RenderedImageStore, StoredImage};
use macro_user_id::user_id::MacroUserIdStr;
use static_file_service_client::StaticFileServiceClient;

/// The PNG media type renders are stored and read as.
const PNG: &str = "image/png";

/// Largest stored render read back, comfortably above any PNG a render makes.
const MAX_READ_BYTES: usize = 16 * 1024 * 1024;

/// Static file storage for rendered document images.
pub struct StaticFileRenderedImages(StaticFileServiceClient);

impl StaticFileRenderedImages {
    /// Store renders through `client`.
    pub fn new(client: StaticFileServiceClient) -> Self {
        Self(client)
    }
}

#[async_trait::async_trait]
impl RenderedImageStore for StaticFileRenderedImages {
    #[tracing::instrument(
        name = "rendered_images.save",
        skip_all,
        err,
        fields(size = png.len(), file_id = tracing::field::Empty)
    )]
    async fn save_png(
        &self,
        owner: &MacroUserIdStr<'static>,
        name: &str,
        png: Vec<u8>,
    ) -> anyhow::Result<StoredImage> {
        let stored = self
            .0
            .put_named_bytes_for_user(owner.as_ref(), name, png.into(), PNG)
            .await?;
        tracing::Span::current().record("file_id", stored.id.as_str());
        Ok(StoredImage {
            file_id: stored.id,
            url: stored.file_location,
        })
    }

    #[tracing::instrument(name = "rendered_images.read", skip(self, name_prefix), err)]
    async fn read_png(&self, file_id: &str, name_prefix: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let Some(metadata) = self.0.get_file_metadata(file_id).await? else {
            return Ok(None);
        };
        if metadata.content_type != PNG || !metadata.file_name.starts_with(name_prefix) {
            return Ok(None);
        }
        let bytes = self.0.read_file_bounded(file_id, MAX_READ_BYTES).await?;
        Ok(Some(bytes.to_vec()))
    }
}

#[cfg(test)]
mod test;
