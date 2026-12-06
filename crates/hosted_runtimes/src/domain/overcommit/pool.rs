//! Whether a new computer may be placed on a host, by how full the storage
//! pool its disks would live on is. Only placement looks at the pool: the
//! host's computers keep running, starting and waking above the ceiling,
//! since holding them back frees no space.

use chrono::{DateTime, Duration, Utc};

use super::{InvalidOvercommitPolicy, Percent};

/// A host's storage pool as it last reported it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoragePool {
    /// The host never reported its pool: its agent predates the
    /// measurement or could not read the pool yet. Placement goes ahead
    /// without it, as it did before hosts measured pools.
    NotMeasured,
    /// What the host measured.
    Measured(PoolReading),
}

/// One reading of a host's storage pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolReading {
    /// Bytes used.
    pub used_bytes: u64,
    /// Bytes used and still available together.
    pub total_bytes: u64,
    /// When the host measured it, on the control plane's clock.
    pub measured_at: DateTime<Utc>,
}

impl PoolReading {
    /// The used share (0..=1), for gauges and spans; `None` for a pool
    /// with no size.
    pub fn used_ratio(&self) -> Option<f64> {
        (self.total_bytes > 0).then(|| self.used_bytes as f64 / self.total_bytes as f64)
    }
}

/// How full a host's pool may be before no new computer is placed on it,
/// and how old its reading may be. Built only through [`PoolLimits::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoolLimits {
    ceiling: Percent,
    report_freshness: Duration,
}

/// Why no new computer may be placed on a host now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum PlacementRefusal {
    /// Its pool is used above its ceiling.
    PoolCeiling,
    /// Its last pool reading is older than the host's report freshness:
    /// nothing is placed on a pool that stopped reporting.
    StalePoolReport,
}

impl PoolLimits {
    /// Limits with a ceiling of 1 to 100 percent. `report_freshness` is the
    /// host's memory report freshness, already checked positive.
    pub fn new(
        ceiling: Percent,
        report_freshness: Duration,
    ) -> Result<Self, InvalidOvercommitPolicy> {
        if !(1..=100).contains(&ceiling.get()) {
            return Err(InvalidOvercommitPolicy::PoolCeilingRange);
        }
        Ok(Self {
            ceiling,
            report_freshness,
        })
    }

    /// The used share above which nothing new is placed.
    pub fn ceiling(&self) -> Percent {
        self.ceiling
    }

    /// Whether a new computer may be placed on a host whose pool is `pool`
    /// at `now`. A pool never measured places; a stale reading refuses; a
    /// fresh one refuses once more than the ceiling is used. A pool of no
    /// size is full.
    pub fn admit(&self, pool: StoragePool, now: DateTime<Utc>) -> Result<(), PlacementRefusal> {
        let reading = match pool {
            StoragePool::NotMeasured => return Ok(()),
            StoragePool::Measured(reading) => reading,
        };
        if now - reading.measured_at > self.report_freshness {
            return Err(PlacementRefusal::StalePoolReport);
        }
        let used = u128::from(reading.used_bytes) * 100;
        let ceiling = u128::from(reading.total_bytes) * u128::from(self.ceiling.get());
        if reading.total_bytes == 0 || used > ceiling {
            return Err(PlacementRefusal::PoolCeiling);
        }
        Ok(())
    }
}
