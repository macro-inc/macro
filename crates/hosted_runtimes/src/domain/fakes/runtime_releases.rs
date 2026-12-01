//! [`RuntimeReleaseCatalog`] and [`ImageReleaseCatalog`] over bucket objects
//! in memory, read the way the S3 adapter reads them.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use semver::Version;

use crate::domain::image_release::{
    ImageCatalogError, ImageRelease, image_release_key, read_image_release, released_image_versions,
};
use crate::domain::image_upgrade::{ImageSource, SourceUrl};
use crate::domain::ports::{ImageReleaseCatalog, RuntimeReleaseCatalog};
use crate::domain::runtime_release::{
    RuntimeCatalogError, RuntimeRelease, read_release, release_key, released_versions,
};

/// The catalog's objects by key; `unavailable` fails every call.
#[derive(Default)]
pub struct FakeReleaseCatalog {
    objects: Mutex<BTreeMap<String, Vec<u8>>>,
    pub unavailable: AtomicBool,
}

impl FakeReleaseCatalog {
    /// Store `bytes` at `key`.
    pub fn put(&self, key: &str, bytes: impl Into<Vec<u8>>) {
        self.objects
            .lock()
            .unwrap()
            .insert(key.to_owned(), bytes.into());
    }

    fn check(&self) -> Result<(), RuntimeCatalogError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(RuntimeCatalogError::Unavailable(
                "fake catalog is down".into(),
            ));
        }
        Ok(())
    }
}

impl RuntimeReleaseCatalog for FakeReleaseCatalog {
    async fn list_versions(&self) -> Result<Vec<Version>, RuntimeCatalogError> {
        self.check()?;
        let objects = self.objects.lock().unwrap();
        Ok(released_versions(objects.keys().map(String::as_str)))
    }

    async fn get(&self, version: &Version) -> Result<Option<RuntimeRelease>, RuntimeCatalogError> {
        self.check()?;
        let bytes = self
            .objects
            .lock()
            .unwrap()
            .get(&release_key(version))
            .cloned();
        bytes.map(|bytes| read_release(version, &bytes)).transpose()
    }
}

impl ImageReleaseCatalog for FakeReleaseCatalog {
    async fn list_image_versions(&self) -> Result<Vec<Version>, ImageCatalogError> {
        self.check_image()?;
        let objects = self.objects.lock().unwrap();
        Ok(released_image_versions(objects.keys().map(String::as_str)))
    }

    async fn get_image(
        &self,
        version: &Version,
    ) -> Result<Option<ImageRelease>, ImageCatalogError> {
        self.check_image()?;
        let bytes = self
            .objects
            .lock()
            .unwrap()
            .get(&image_release_key(version))
            .cloned();
        bytes
            .map(|bytes| read_image_release(version, &bytes))
            .transpose()
    }

    /// `https://bucket.example/<key>` for each file.
    async fn image_sources(
        &self,
        release: &ImageRelease,
        _lifetime: std::time::Duration,
    ) -> Result<Vec<ImageSource>, ImageCatalogError> {
        self.check_image()?;
        Ok(release
            .files()
            .files()
            .iter()
            .map(|file| ImageSource {
                file: file.clone(),
                url: SourceUrl::try_new(&format!(
                    "https://bucket.example/{}",
                    release.file_key(file)
                ))
                .expect("an https URL"),
            })
            .collect())
    }
}

impl FakeReleaseCatalog {
    fn check_image(&self) -> Result<(), ImageCatalogError> {
        if self.unavailable.load(Ordering::SeqCst) {
            return Err(ImageCatalogError::Unavailable(
                "fake catalog is down".into(),
            ));
        }
        Ok(())
    }
}
