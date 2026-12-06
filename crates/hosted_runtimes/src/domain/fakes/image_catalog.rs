//! [`ImageCatalog`] and [`ImageFileUrls`] in memory.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use chrono::{DateTime, Utc};

use super::FakeError;
use crate::domain::image_admin::{
    Actor, Convergence, DesiredImage, ImageCatalog, ImageFamily, ImageFileUrls, ImageRelease,
    NewImageRelease, OpenUpgrade, PublishRefusal, SetDesiredRefusal, image_file_key,
};
use crate::domain::image_upgrade::{ImageFile, ImageFiles, ImageVersion, SourceUrl};

/// Releases, desired images and convergence as a test sets them.
#[derive(Default)]
pub struct FakeImageCatalog {
    /// Published releases, oldest first.
    pub releases: Mutex<Vec<ImageRelease>>,
    /// Each family's desired image.
    pub desired: Mutex<BTreeMap<ImageFamily, DesiredImage>>,
    /// Files earlier upgrades rolled out, by version.
    pub rolled_out: Mutex<HashMap<ImageVersion, ImageFiles>>,
    /// What `convergence` answers per family; nothing converged or drifted
    /// when absent. `due` is cut to the limit asked for.
    pub convergence: Mutex<HashMap<ImageFamily, Convergence>>,
    /// The `retry_after` and `limit` each `convergence` call was given.
    pub asked: Mutex<Vec<(ImageFamily, DateTime<Utc>, u16)>>,
    /// The upgrade under way.
    pub open_upgrade: Mutex<Option<OpenUpgrade>>,
    /// The `retry_after` each `unstaged` call was given.
    pub unstaged_asked: Mutex<Vec<DateTime<Utc>>>,
}

impl FakeImageCatalog {
    /// Mark `version`'s release staged, as an upgrade that staged it does.
    pub fn stage(&self, version: &ImageVersion) {
        for release in self.releases.lock().unwrap().iter_mut() {
            if release.version == *version {
                release.staged = true;
            }
        }
    }
}

impl ImageCatalog for FakeImageCatalog {
    type Err = FakeError;

    async fn publish(
        &self,
        release: &NewImageRelease,
        now: DateTime<Utc>,
    ) -> Result<Result<ImageRelease, PublishRefusal>, FakeError> {
        if self
            .rolled_out
            .lock()
            .unwrap()
            .get(&release.version)
            .is_some_and(|files| *files != release.files)
        {
            return Ok(Err(PublishRefusal::VersionReused));
        }
        let mut releases = self.releases.lock().unwrap();
        if let Some(stored) = releases
            .iter()
            .find(|stored| stored.version == release.version)
        {
            if stored.files != release.files || stored.source_sha != release.source_sha {
                return Ok(Err(PublishRefusal::VersionReused));
            }
            return Ok(Ok(stored.clone()));
        }
        let stored = ImageRelease {
            version: release.version.clone(),
            source_sha: release.source_sha.clone(),
            files: release.files.clone(),
            published_by: release.published_by.clone(),
            published_at: now,
            staged: false,
        };
        releases.push(stored.clone());
        Ok(Ok(stored))
    }

    async fn release(&self, version: &ImageVersion) -> Result<Option<ImageRelease>, FakeError> {
        Ok(self
            .releases
            .lock()
            .unwrap()
            .iter()
            .find(|release| release.version == *version)
            .cloned())
    }

    async fn releases(&self, limit: u16) -> Result<Vec<ImageRelease>, FakeError> {
        Ok(self
            .releases
            .lock()
            .unwrap()
            .iter()
            .rev()
            .take(usize::from(limit))
            .cloned()
            .collect())
    }

    async fn unstaged(
        &self,
        retry_after: DateTime<Utc>,
    ) -> Result<Option<ImageRelease>, FakeError> {
        self.unstaged_asked.lock().unwrap().push(retry_after);
        Ok(self
            .releases
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|release| !release.staged)
            .cloned())
    }

    async fn desired(&self) -> Result<Vec<DesiredImage>, FakeError> {
        Ok(self.desired.lock().unwrap().values().cloned().collect())
    }

    async fn set_desired(
        &self,
        family: ImageFamily,
        expected: Option<&ImageVersion>,
        version: &ImageVersion,
        by: &Actor,
        now: DateTime<Utc>,
    ) -> Result<Result<DesiredImage, SetDesiredRefusal>, FakeError> {
        match ImageCatalog::release(self, version).await? {
            None => return Ok(Err(SetDesiredRefusal::NotPublished)),
            Some(release) if !release.staged => return Ok(Err(SetDesiredRefusal::NotStaged)),
            Some(_) => {}
        }
        let mut desired = self.desired.lock().unwrap();
        let current = desired.get(&family).map(|desired| desired.version.clone());
        if current.as_ref() != expected {
            return Ok(Err(SetDesiredRefusal::Changed(current)));
        }
        let set = DesiredImage {
            family,
            version: version.clone(),
            set_by: by.clone(),
            set_at: now,
        };
        desired.insert(family, set.clone());
        Ok(Ok(set))
    }

    async fn convergence(
        &self,
        family: ImageFamily,
        _version: &ImageVersion,
        retry_after: DateTime<Utc>,
        limit: u16,
    ) -> Result<Convergence, FakeError> {
        self.asked
            .lock()
            .unwrap()
            .push((family, retry_after, limit));
        let mut convergence = self
            .convergence
            .lock()
            .unwrap()
            .get(&family)
            .cloned()
            .unwrap_or(Convergence {
                converged: 0,
                drifted: 0,
                due: Vec::new(),
            });
        convergence.due.truncate(usize::from(limit));
        Ok(convergence)
    }

    async fn open_upgrade(&self) -> Result<Option<OpenUpgrade>, FakeError> {
        Ok(self.open_upgrade.lock().unwrap().clone())
    }
}

/// Presigns nothing: a fixed `https` URL per file key.
pub struct FakeImageFileUrls;

impl ImageFileUrls for FakeImageFileUrls {
    type Err = FakeError;

    async fn file_url(
        &self,
        version: &ImageVersion,
        file: &ImageFile,
        _lifetime: std::time::Duration,
    ) -> Result<SourceUrl, FakeError> {
        SourceUrl::try_new(&format!(
            "https://bucket.example.com/{}?X-Amz-Signature=fixture",
            image_file_key(version, file)
        ))
        .ok_or(FakeError::Storage)
    }
}
