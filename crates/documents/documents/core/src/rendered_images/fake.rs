//! An in-memory [`RenderedImageStore`] for tests.

#![allow(missing_docs)]

use super::{RenderedImageStore, StoredImage};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Mutex;

/// One stored image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedImage {
    pub owner: String,
    pub name: String,
    pub png: Vec<u8>,
}

/// Keeps every saved image; the file id is the image's position.
#[derive(Default)]
pub struct FakeRenderedImages(pub Mutex<Vec<SavedImage>>);

impl FakeRenderedImages {
    /// The images saved so far.
    pub fn saved(&self) -> Vec<SavedImage> {
        self.0.lock().expect("fake images lock").clone()
    }
}

#[async_trait::async_trait]
impl RenderedImageStore for FakeRenderedImages {
    async fn save_png(
        &self,
        owner: &MacroUserIdStr<'static>,
        name: &str,
        png: Vec<u8>,
    ) -> anyhow::Result<StoredImage> {
        let mut saved = self.0.lock().expect("fake images lock");
        let file_id = format!("file-{}", saved.len());
        saved.push(SavedImage {
            owner: owner.to_string(),
            name: name.to_owned(),
            png,
        });
        Ok(StoredImage {
            url: format!("https://static.test/file/{file_id}"),
            file_id,
        })
    }

    async fn read_png(&self, file_id: &str, name_prefix: &str) -> anyhow::Result<Option<Vec<u8>>> {
        let saved = self.0.lock().expect("fake images lock");
        Ok(file_id
            .strip_prefix("file-")
            .and_then(|index| index.parse::<usize>().ok())
            .and_then(|index| saved.get(index))
            .filter(|image| image.name.starts_with(name_prefix))
            .map(|image| image.png.clone()))
    }
}
