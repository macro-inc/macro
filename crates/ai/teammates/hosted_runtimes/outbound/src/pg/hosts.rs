//! Host rows: registration (hardware in, units out of the row's own
//! overcommit settings), how the control plane reaches each Firecracker
//! host, and how many of its effects run at once.

use uuid::Uuid;

use super::admission::PolicyColumns;
use super::{PgComputerError, PgComputerRepo, host_name};
use hosted_runtimes_core::host_admin::{HostSettings, HostState, NewHost};
use hosted_runtimes_core::ids::HostId;
use hosted_runtimes_core::models::{Host, HostConnection, HostName, HostRecord, HostRegistration};
use hosted_runtimes_core::overcommit::{HostCapacity, HostHardware};
use hosted_runtimes_core::ports::{HostAdminRepo, HostSettingsWrite};

const MIB_PER_GIB: u64 = 1024;

impl PgComputerRepo {
    /// Insert or refresh a host's hardware; a new row takes the measured
    /// overcommit defaults. Units come from the row's own settings, so an
    /// edited row keeps its edit and the next registration applies it.
    pub(super) async fn upsert_host(
        &self,
        registration: HostRegistration,
    ) -> Result<Host, PgComputerError> {
        let mut tx = self.pool.begin().await?;
        let memory_mib = u64::from(registration.memory_gb) * MIB_PER_GIB;
        let row = sqlx::query!(
            r#"
            INSERT INTO hosted_runtime_host
                (id, name, awake_capacity_units, sold_capacity_units, total_vcpus, total_memory_mib)
            VALUES ($1, $2, 0, 0, $3, $4)
            ON CONFLICT (name) DO UPDATE
            SET total_vcpus = EXCLUDED.total_vcpus,
                total_memory_mib = EXCLUDED.total_memory_mib,
                updated_at = now()
            RETURNING id, name, cpu_allocation_percent, ram_allocation_percent, reserved_vcpus,
                      reserved_memory_gib, oversell_factor, memory_low_watermark_percent,
                      memory_high_watermark_percent, memory_hard_ceiling_percent,
                      start_resident_memory_mib, minimum_idle_seconds, memory_report_freshness_seconds
            "#,
            Uuid::now_v7(),
            registration.name.as_str(),
            i32::try_from(registration.vcpus)?,
            i64::try_from(memory_mib)?,
        )
        .fetch_one(&mut *tx)
        .await?;
        let name = host_name(&row.name)?;
        let policy = PolicyColumns {
            cpu_allocation_percent: row.cpu_allocation_percent,
            ram_allocation_percent: row.ram_allocation_percent,
            reserved_vcpus: row.reserved_vcpus,
            reserved_memory_gib: row.reserved_memory_gib,
            oversell_factor: row.oversell_factor,
            memory_low_watermark_percent: row.memory_low_watermark_percent,
            memory_high_watermark_percent: row.memory_high_watermark_percent,
            memory_hard_ceiling_percent: row.memory_hard_ceiling_percent,
            start_resident_memory_mib: row.start_resident_memory_mib,
            minimum_idle_seconds: row.minimum_idle_seconds,
            memory_report_freshness_seconds: row.memory_report_freshness_seconds,
        }
        .policy(&name)?;
        let capacity = HostCapacity {
            hardware: HostHardware {
                vcpus: registration.vcpus,
                memory_mib,
            },
            policy,
        };
        let awake = capacity.awake_units();
        let sold = capacity.sold_units();
        sqlx::query!(
            "UPDATE hosted_runtime_host SET awake_capacity_units = $2, sold_capacity_units = $3 WHERE id = $1",
            row.id,
            i32::try_from(awake)?,
            i32::try_from(sold)?,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(Host {
            id: HostId::new(row.id),
            name,
            awake_capacity_units: awake,
            sold_capacity_units: sold,
        })
    }

    /// Every host row, oldest first.
    pub(super) async fn host_rows(&self) -> Result<Vec<HostRecord>, PgComputerError> {
        let rows = sqlx::query!(
            r#"
            SELECT id, name, endpoint, server_certificate_pem, max_concurrent_starts
            FROM hosted_runtime_host
            ORDER BY id
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let name = host_name(&row.name)?;
                // The table keeps both set or both null.
                let connection = match (row.endpoint, row.server_certificate_pem) {
                    (Some(endpoint), Some(server_certificate_pem)) => Some(HostConnection {
                        endpoint: endpoint.parse().map_err(|error| {
                            PgComputerError::InvalidHostEndpoint {
                                name: name.clone(),
                                error,
                            }
                        })?,
                        server_certificate_pem,
                    }),
                    _ => None,
                };
                Ok(HostRecord {
                    id: HostId::new(row.id),
                    name,
                    connection,
                    max_concurrent_starts: u32::try_from(row.max_concurrent_starts)?,
                })
            })
            .collect()
    }
}

/// A host row as the operator sees it.
struct HostStateRow {
    id: Uuid,
    name: String,
    endpoint: Option<String>,
    admitting: bool,
    max_concurrent_starts: i32,
    cpu_allocation_percent: i32,
    ram_allocation_percent: i32,
    reserved_vcpus: i32,
    reserved_memory_gib: i32,
    oversell_factor: i32,
    memory_low_watermark_percent: i32,
    memory_high_watermark_percent: i32,
    memory_hard_ceiling_percent: i32,
    start_resident_memory_mib: i64,
    minimum_idle_seconds: i32,
    memory_report_freshness_seconds: i32,
    pool_ceiling_percent: i32,
    awake_capacity_units: i32,
    sold_capacity_units: i32,
    total_vcpus: Option<i32>,
    total_memory_mib: Option<i64>,
    resident_memory_mib: Option<i64>,
    memory_reported_at: Option<chrono::DateTime<chrono::Utc>>,
    pool_used_bytes: Option<i64>,
    pool_total_bytes: Option<i64>,
    pool_measured_at: Option<chrono::DateTime<chrono::Utc>>,
    registered_at: chrono::DateTime<chrono::Utc>,
    computers: i64,
}

/// A host's settings columns.
struct HostSettingsRow {
    admitting: bool,
    max_concurrent_starts: i32,
    cpu_allocation_percent: i32,
    ram_allocation_percent: i32,
    reserved_vcpus: i32,
    reserved_memory_gib: i32,
    oversell_factor: i32,
    memory_low_watermark_percent: i32,
    memory_high_watermark_percent: i32,
    memory_hard_ceiling_percent: i32,
    start_resident_memory_mib: i64,
    minimum_idle_seconds: i32,
    memory_report_freshness_seconds: i32,
    pool_ceiling_percent: i32,
}

impl HostSettingsRow {
    fn settings(self) -> Result<HostSettings, PgComputerError> {
        Ok(HostSettings {
            admitting: self.admitting,
            max_concurrent_starts: u32::try_from(self.max_concurrent_starts)?,
            cpu_allocation_percent: u32::try_from(self.cpu_allocation_percent)?,
            ram_allocation_percent: u32::try_from(self.ram_allocation_percent)?,
            reserved_vcpus: u32::try_from(self.reserved_vcpus)?,
            reserved_memory_gib: u32::try_from(self.reserved_memory_gib)?,
            oversell_factor: u32::try_from(self.oversell_factor)?,
            memory_low_watermark_percent: u32::try_from(self.memory_low_watermark_percent)?,
            memory_high_watermark_percent: u32::try_from(self.memory_high_watermark_percent)?,
            memory_hard_ceiling_percent: u32::try_from(self.memory_hard_ceiling_percent)?,
            start_resident_memory_mib: u64::try_from(self.start_resident_memory_mib)?,
            minimum_idle_seconds: u32::try_from(self.minimum_idle_seconds)?,
            memory_report_freshness_seconds: u32::try_from(self.memory_report_freshness_seconds)?,
            pool_ceiling_percent: u32::try_from(self.pool_ceiling_percent)?,
        })
    }
}

impl HostStateRow {
    fn state(self) -> Result<HostState, PgComputerError> {
        let settings = HostSettingsRow {
            admitting: self.admitting,
            max_concurrent_starts: self.max_concurrent_starts,
            cpu_allocation_percent: self.cpu_allocation_percent,
            ram_allocation_percent: self.ram_allocation_percent,
            reserved_vcpus: self.reserved_vcpus,
            reserved_memory_gib: self.reserved_memory_gib,
            oversell_factor: self.oversell_factor,
            memory_low_watermark_percent: self.memory_low_watermark_percent,
            memory_high_watermark_percent: self.memory_high_watermark_percent,
            memory_hard_ceiling_percent: self.memory_hard_ceiling_percent,
            start_resident_memory_mib: self.start_resident_memory_mib,
            minimum_idle_seconds: self.minimum_idle_seconds,
            memory_report_freshness_seconds: self.memory_report_freshness_seconds,
            pool_ceiling_percent: self.pool_ceiling_percent,
        }
        .settings()?;
        Ok(HostState {
            id: HostId::new(self.id),
            name: self.name,
            endpoint: self.endpoint,
            settings,
            awake_capacity_units: u32::try_from(self.awake_capacity_units)?,
            sold_capacity_units: u32::try_from(self.sold_capacity_units)?,
            total_vcpus: self.total_vcpus.map(u32::try_from).transpose()?,
            total_memory_mib: self.total_memory_mib.map(u64::try_from).transpose()?,
            resident_memory_mib: self.resident_memory_mib.map(u64::try_from).transpose()?,
            memory_reported_at: self.memory_reported_at,
            pool_used_bytes: self.pool_used_bytes.map(u64::try_from).transpose()?,
            pool_total_bytes: self.pool_total_bytes.map(u64::try_from).transpose()?,
            pool_measured_at: self.pool_measured_at,
            computers: u32::try_from(self.computers)?,
            registered_at: self.registered_at,
        })
    }
}

impl PgComputerRepo {
    /// Every host, or only the one named `name`, oldest first.
    async fn host_state_rows(&self, name: Option<&str>) -> Result<Vec<HostState>, PgComputerError> {
        sqlx::query_as!(
            HostStateRow,
            r#"
            SELECT host.id, host.name, host.endpoint, host.admitting, host.max_concurrent_starts,
                   host.cpu_allocation_percent, host.ram_allocation_percent, host.reserved_vcpus,
                   host.reserved_memory_gib, host.oversell_factor,
                   host.memory_low_watermark_percent, host.memory_high_watermark_percent,
                   host.memory_hard_ceiling_percent, host.start_resident_memory_mib,
                   host.minimum_idle_seconds, host.memory_report_freshness_seconds,
                   host.pool_ceiling_percent,
                   host.awake_capacity_units, host.sold_capacity_units, host.total_vcpus,
                   host.total_memory_mib, host.resident_memory_mib, host.memory_reported_at,
                   host.pool_used_bytes, host.pool_total_bytes, host.pool_measured_at,
                   host.registered_at,
                   (SELECT COUNT(*) FROM hosted_runtime computer
                    WHERE computer.host_id = host.id
                      AND (computer.state->'phase'->>'phase') <> 'destroying') AS "computers!"
            FROM hosted_runtime_host host
            WHERE $1::TEXT IS NULL OR host.name = $1
            ORDER BY host.registered_at, host.id
            "#,
            name,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        .map(HostStateRow::state)
        .collect()
    }

    async fn host_state(&self, name: &str) -> Result<HostState, PgComputerError> {
        self.host_state_rows(Some(name))
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| PgComputerError::Corrupt(format!("host {name} vanished")))
    }
}

impl HostAdminRepo for PgComputerRepo {
    type Err = PgComputerError;

    async fn host_states(&self) -> Result<Vec<HostState>, PgComputerError> {
        self.host_state_rows(None).await
    }

    async fn insert_host(&self, host: &NewHost) -> Result<Option<HostState>, PgComputerError> {
        let inserted = sqlx::query_scalar!(
            r#"
            INSERT INTO hosted_runtime_host
                (id, name, awake_capacity_units, sold_capacity_units, endpoint,
                 server_certificate_pem, admitting)
            VALUES ($1, $2, 0, 0, $3, $4, false)
            ON CONFLICT (name) DO NOTHING
            RETURNING id
            "#,
            Uuid::now_v7(),
            host.name.as_str(),
            host.endpoint.as_str(),
            host.server_certificate_pem,
        )
        .fetch_optional(&self.pool)
        .await?;
        match inserted {
            Some(_) => Ok(Some(self.host_state(host.name.as_str()).await?)),
            None => Ok(None),
        }
    }

    async fn set_host_settings(
        &self,
        host: &HostName,
        expected: &HostSettings,
        settings: &HostSettings,
    ) -> Result<HostSettingsWrite, PgComputerError> {
        let written = sqlx::query_scalar!(
            r#"
            UPDATE hosted_runtime_host
            SET admitting = $15, max_concurrent_starts = $16, cpu_allocation_percent = $17,
                ram_allocation_percent = $18, reserved_vcpus = $19, reserved_memory_gib = $20,
                oversell_factor = $21, memory_low_watermark_percent = $22,
                memory_high_watermark_percent = $23, memory_hard_ceiling_percent = $24,
                start_resident_memory_mib = $25, minimum_idle_seconds = $26,
                memory_report_freshness_seconds = $27, pool_ceiling_percent = $29,
                updated_at = now()
            WHERE name = $1
              AND admitting = $2 AND max_concurrent_starts = $3 AND cpu_allocation_percent = $4
              AND ram_allocation_percent = $5 AND reserved_vcpus = $6 AND reserved_memory_gib = $7
              AND oversell_factor = $8 AND memory_low_watermark_percent = $9
              AND memory_high_watermark_percent = $10 AND memory_hard_ceiling_percent = $11
              AND start_resident_memory_mib = $12 AND minimum_idle_seconds = $13
              AND memory_report_freshness_seconds = $14 AND pool_ceiling_percent = $28
            RETURNING id
            "#,
            host.as_str(),
            expected.admitting,
            i32::try_from(expected.max_concurrent_starts)?,
            i32::try_from(expected.cpu_allocation_percent)?,
            i32::try_from(expected.ram_allocation_percent)?,
            i32::try_from(expected.reserved_vcpus)?,
            i32::try_from(expected.reserved_memory_gib)?,
            i32::try_from(expected.oversell_factor)?,
            i32::try_from(expected.memory_low_watermark_percent)?,
            i32::try_from(expected.memory_high_watermark_percent)?,
            i32::try_from(expected.memory_hard_ceiling_percent)?,
            i64::try_from(expected.start_resident_memory_mib)?,
            i32::try_from(expected.minimum_idle_seconds)?,
            i32::try_from(expected.memory_report_freshness_seconds)?,
            settings.admitting,
            i32::try_from(settings.max_concurrent_starts)?,
            i32::try_from(settings.cpu_allocation_percent)?,
            i32::try_from(settings.ram_allocation_percent)?,
            i32::try_from(settings.reserved_vcpus)?,
            i32::try_from(settings.reserved_memory_gib)?,
            i32::try_from(settings.oversell_factor)?,
            i32::try_from(settings.memory_low_watermark_percent)?,
            i32::try_from(settings.memory_high_watermark_percent)?,
            i32::try_from(settings.memory_hard_ceiling_percent)?,
            i64::try_from(settings.start_resident_memory_mib)?,
            i32::try_from(settings.minimum_idle_seconds)?,
            i32::try_from(settings.memory_report_freshness_seconds)?,
            i32::try_from(expected.pool_ceiling_percent)?,
            i32::try_from(settings.pool_ceiling_percent)?,
        )
        .fetch_optional(&self.pool)
        .await?;
        if written.is_some() {
            return Ok(HostSettingsWrite::Written(Box::new(
                self.host_state(host.as_str()).await?,
            )));
        }
        let current = sqlx::query_as!(
            HostSettingsRow,
            r#"
            SELECT admitting, max_concurrent_starts, cpu_allocation_percent, ram_allocation_percent,
                   reserved_vcpus, reserved_memory_gib, oversell_factor,
                   memory_low_watermark_percent, memory_high_watermark_percent,
                   memory_hard_ceiling_percent, start_resident_memory_mib, minimum_idle_seconds,
                   memory_report_freshness_seconds, pool_ceiling_percent
            FROM hosted_runtime_host
            WHERE name = $1
            "#,
            host.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?;
        match current {
            Some(row) => Ok(HostSettingsWrite::Changed(row.settings()?)),
            None => Ok(HostSettingsWrite::NotFound),
        }
    }
}
