//! [`RuntimeReleaseCatalog`] over bucket objects in memory, read the way the
//! S3 adapter reads them.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use semver::Version;

use crate::domain::ports::RuntimeReleaseCatalog;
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
