//! The host as a whole: its goldens, its memory limits, and what it reports.

use std::collections::HashMap;
use std::time::Instant;

use firecracker_host_api::{
    GoldenImage, GoldenKey, GoldenUsage, HostInfo, HostLimits, ImageFileName, NetworkSlots,
    StageImage, StagedImage, StoragePoolUsage,
};

use super::{GoldenInUse, HostError, HostProbe, HostService, InvalidRequest, internal};
use crate::domain::metrics::StorageUsage;
use crate::domain::ports::{Disks, GoldenAvailability, GoldenDeletion, Goldens, Machines, Store};

#[cfg(test)]
mod test;

/// The largest image file staging accepts: a rootfs is 16 GiB today.
const MAX_IMAGE_FILE_BYTES: u64 = 64 << 30;

impl<S: Store, D: Disks, G: Goldens, M: Machines, P: HostProbe> HostService<S, D, G, M, P> {
    /// Build a golden unless it is ready or building.
    pub fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, HostError> {
        match self.goldens.availability(&key) {
            GoldenAvailability::ImageMissing => return Err(HostError::ImageMissing(key.image)),
            GoldenAvailability::Absent => self.goldens.build(key.clone()),
            GoldenAvailability::Ready | GoldenAvailability::Building => {}
        }
        self.goldens
            .list()
            .into_iter()
            .find(|golden| golden.key == key)
            .ok_or_else(|| HostError::GoldenNotReady(key.image))
    }

    /// Every golden.
    pub fn goldens(&self) -> Vec<GoldenImage> {
        self.goldens.list()
    }

    /// Every golden and what depends on it: datasets cloned from it and
    /// computers on its image and shape.
    #[tracing::instrument(name = "firecracker_host.golden_usage", skip_all, fields(goldens = tracing::field::Empty), err)]
    pub async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, HostError> {
        let computers = self.computers_by_golden().await;
        let mut usage = Vec::new();
        for golden in self.goldens.list() {
            let clones = self
                .disks
                .golden_clones(&golden.key)
                .await
                .map_err(internal)?;
            usage.push(GoldenUsage {
                computers: computers.get(&golden.key).copied().unwrap_or(0),
                clones,
                key: golden.key,
                state: golden.state,
            });
        }
        tracing::Span::current().record("goldens", usage.len());
        Ok(usage)
    }

    /// Delete a golden; absent is fine. Refused, and kept whole, while a
    /// computer on this host runs its image in its shape, a dataset is
    /// cloned from it or a golden build is under way. The control plane
    /// decides which goldens to drop; this check never trusts it.
    #[tracing::instrument(name = "firecracker_host.golden_delete", skip_all, fields(image = %key.image, vcpus = i64::from(key.vcpus), memory_mib = i64::from(key.memory_mib)))]
    pub async fn delete_golden(&self, key: GoldenKey) -> Result<(), HostError> {
        if !super::image_name_is_safe(key.image.as_str()) {
            return Err(InvalidRequest::UnsafeImage(key.image).into());
        }
        let computers = self
            .computers_by_golden()
            .await
            .get(&key)
            .copied()
            .unwrap_or(0);
        if computers > 0 {
            return Err(HostError::GoldenInUse(
                key.image,
                GoldenInUse::Computers(computers),
            ));
        }
        match self.goldens.delete(&key).await.map_err(internal)? {
            GoldenDeletion::Deleted => {
                tracing::info!(image = %key.image, vcpus = key.vcpus, memory_mib = key.memory_mib, "golden deleted");
                Ok(())
            }
            GoldenDeletion::Cloned => Err(HostError::GoldenInUse(key.image, GoldenInUse::Cloned)),
            GoldenDeletion::BuildUnderWay => Err(HostError::GoldenInUse(
                key.image,
                GoldenInUse::BuildUnderWay,
            )),
        }
    }

    /// How many computers on this host run each golden's image and shape.
    /// Waits for each computer's lock, so a create under way is counted.
    async fn computers_by_golden(&self) -> HashMap<GoldenKey, u32> {
        let mut computers = HashMap::new();
        for entry in self.entries() {
            if let Some(record) = entry.lock().await.as_ref() {
                *computers.entry(record.golden_key()).or_insert(0) += 1;
            }
        }
        computers
    }

    /// Stage an image unless it is in place with these contents.
    #[tracing::instrument(name = "firecracker_host.stage_image", skip_all, fields(image = %request.image), err)]
    pub fn stage_image(&self, request: StageImage) -> Result<StagedImage, HostError> {
        if !super::image_name_is_safe(request.image.as_str()) {
            return Err(InvalidRequest::UnsafeImage(request.image).into());
        }
        let mut names: Vec<ImageFileName> = request.files.iter().map(|file| file.name).collect();
        names.sort();
        if names
            != [
                ImageFileName::Vmlinux,
                ImageFileName::RootfsExt4,
                ImageFileName::BootArgs,
            ]
        {
            return Err(InvalidRequest::ImageFiles.into());
        }
        if let Some(file) = request
            .files
            .iter()
            .find(|file| !file.url.0.starts_with("https://") || file.bytes > MAX_IMAGE_FILE_BYTES)
        {
            return Err(InvalidRequest::ImageSource(file.name).into());
        }
        Ok(self.goldens.stage_image(request))
    }

    /// Every image and where its staging stands.
    pub fn images(&self) -> Vec<StagedImage> {
        self.goldens.staged_images()
    }

    /// The control plane's memory limits, if set.
    pub fn host_limits(&self) -> Option<HostLimits> {
        self.host_limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// The `/home` sizes the control plane sends: the new computer's and
    /// those of computers still holding capacity; none before its first limits.
    pub fn home_sizes_gib(&self) -> Vec<u32> {
        self.host_limits()
            .map(|limits| limits.home_disk_gib)
            .unwrap_or_default()
    }

    /// Set the host's memory limits: applied to the VMs' parent cgroup and
    /// kept across restarts.
    #[tracing::instrument(name = "firecracker_host.set_host_limits", skip(self), err)]
    pub async fn set_host_limits(&self, limits: HostLimits) -> Result<(), HostError> {
        let limits = HostLimits::new(
            limits.guest_memory_max_bytes,
            limits.squeeze_above_bytes,
            limits.squeeze_below_bytes,
            limits.home_disk_gib,
        )
        .map_err(InvalidRequest::from)?;
        self.store
            .save_host_limits(&limits)
            .await
            .map_err(internal)?;
        self.machines
            .set_guest_memory_max(limits.guest_memory_max_bytes)
            .await
            .map_err(internal)?;
        *self
            .host_limits
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(limits);
        Ok(())
    }

    /// The host.
    pub fn host(&self) -> HostInfo {
        let measurement = self.probe.measure();
        let (total, free) = {
            let slots = self.slot_pool();
            (slots.total(), slots.free())
        };
        HostInfo {
            name: self.settings.host_name.clone(),
            firecracker_version: self.settings.firecracker_version.clone(),
            agent_version: self.settings.agent_version.clone(),
            limits: self.host_limits(),
            cpus: measurement.cpus,
            memory_total_bytes: measurement.memory_total_bytes,
            memory_available_bytes: measurement.memory_available_bytes,
            guest_resident_memory_bytes: measurement.guest_resident_memory_bytes,
            ksm_shared_bytes: measurement.ksm_shared_bytes,
            network_slots: NetworkSlots {
                total: u32::from(total),
                free: u32::try_from(free).unwrap_or(u32::MAX),
            },
            images: self.goldens.images(),
            goldens: self.goldens.list(),
            move_address: self.settings.move_address.clone(),
            storage_pool: self.storage_pool(Instant::now()),
        }
    }

    /// Keep a reading of the storage computers' disks live on, taken at
    /// `measured`. A failed reading is never recorded: the last one stays
    /// and ages, so the control plane sees it go stale.
    pub fn record_storage_pool(&self, usage: StorageUsage, measured: Instant) {
        *self
            .storage_pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some((usage, measured));
    }

    /// The last storage reading, aged as of `now`.
    fn storage_pool(&self, now: Instant) -> Option<StoragePoolUsage> {
        let (usage, measured) = (*self
            .storage_pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))?;
        Some(StoragePoolUsage {
            used_bytes: usage.used_bytes,
            total_bytes: usage.used_bytes.saturating_add(usage.available_bytes),
            age_millis: u64::try_from(now.saturating_duration_since(measured).as_millis())
                .unwrap_or(u64::MAX),
        })
    }
}
