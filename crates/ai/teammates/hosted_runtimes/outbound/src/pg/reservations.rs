//! Purchase reservations: lookups by purchase key and their insertion.

use super::*;
use hosted_runtimes_core::models::{Placement, place};
use hosted_runtimes_core::overcommit::telemetry::placement_refused;

/// Put where a purchase was placed, and every host passed over for its
/// storage pool, on the `reserve` span; count each pass-over with the
/// start and wake refusals.
fn record_placement(placement: &Placement) {
    let span = tracing::Span::current();
    if let Some(host) = placement.host {
        span.record("host_id", tracing::field::display(host));
    }
    if placement.passed_over.is_empty() {
        return;
    }
    let passed_over: Vec<String> = placement
        .passed_over
        .iter()
        .map(|(host, refusal)| {
            let reason: &'static str = (*refusal).into();
            format!("{host}:{reason}")
        })
        .collect();
    span.record("passed_over", passed_over.join(","));
    for (host, refusal) in &placement.passed_over {
        let reason: &'static str = (*refusal).into();
        tracing::info!(host_id = %host, refusal = reason, "storage pool refused a purchase");
        placement_refused(*host, *refusal);
    }
}

impl PgComputerRepo {
    pub(super) fn reservations(
        rows: Vec<ReservationRow>,
    ) -> Result<Vec<Reservation>, PgComputerError> {
        rows.into_iter()
            .map(|row| Reservation::try_from(row).map_err(PgComputerError::from))
            .collect()
    }

    pub(super) async fn computer_by_purchase_key(
        tx: &mut Tx<'_>,
        purchase_key: &str,
    ) -> Result<Option<ComputerRecord>, PgComputerError> {
        Ok(sqlx::query_as!(
            ComputerRow,
            r#"
            SELECT id, team_id, host_id, name, vcpus, memory_gib, disk_gib, catalog_entry, state, harness_id, created_by,
                   created_at, enrolled_at, enrollment_generation, setup_completed_at, default_agent_id, image, hibernated_at
            FROM hosted_runtime
            WHERE purchase_key = $1
            "#,
            purchase_key,
        )
        .fetch_optional(&mut **tx)
        .await?
        .map(Self::decode_row))
    }

    pub(super) async fn reservation_by_purchase_key(
        tx: &mut Tx<'_>,
        purchase_key: &str,
    ) -> Result<Option<Reservation>, PgComputerError> {
        sqlx::query_as!(
            ReservationRow,
            r#"
            SELECT id, team_id, host_id, vcpus, memory_gib, disk_gib, catalog_entry, name,
                   purchase_key, created_by, provision_traceparent, expires_at, created_at, agent_user_id
            FROM computer_reservation
            WHERE purchase_key = $1
            "#,
            purchase_key,
        )
        .fetch_optional(&mut **tx)
        .await?
        .map(|row| Reservation::try_from(row).map_err(PgComputerError::from))
        .transpose()
    }

    pub(super) async fn insert_reservation(
        &self,
        reservation: NewReservation,
        now: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<Reserved, ReserveError<PgComputerError>> {
        let storage = |error: PgComputerError| ReserveError::Storage(error);
        let computer_units = reservation.resources.units();
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|error| storage(error.into()))?;

        // Lock every host: purchases are rare and hosts few, and this keeps
        // two purchases from both taking the last units (or both using one key).
        sqlx::query!("SELECT id FROM hosted_runtime_host ORDER BY id FOR UPDATE")
            .fetch_all(&mut *tx)
            .await
            .map_err(|error| storage(error.into()))?;
        let key = reservation.purchase_key.as_str();
        if let Some(record) = Self::computer_by_purchase_key(&mut tx, key)
            .await
            .map_err(storage)?
        {
            return Ok(Reserved::Purchased(Box::new(record)));
        }
        if let Some(pending) = Self::reservation_by_purchase_key(&mut tx, key)
            .await
            .map_err(storage)?
        {
            return Ok(Reserved::Pending(pending));
        }
        // Read holdings in a new statement after any host-lock wait.
        let hosts = Self::allocation_in(&mut tx).await.map_err(storage)?;
        let placement = place(&hosts, computer_units, now);
        record_placement(&placement);
        let Some(host) = placement.host else {
            return Err(ReserveError::SoldOut);
        };
        let host = host.into_inner();

        let int = |value: u32| i32::try_from(value).map_err(|error| storage(error.into()));
        sqlx::query!(
            r#"
            INSERT INTO computer_reservation
                (id, team_id, host_id, vcpus, memory_gib, disk_gib, catalog_entry,
                 comp_reason, name, purchase_key, created_by, extra_items, provision_traceparent,
                 expires_at, created_at, agent_user_id)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, '[]', $12, $13, $14, $15)
            "#,
            reservation.id.as_uuid(),
            reservation.team_id,
            host,
            int(reservation.resources.vcpus.get())?,
            int(reservation.resources.memory_gib.get())?,
            int(reservation.resources.disk_gib.get())?,
            reservation.catalog_entry.as_str(),
            rollout::COMP_REASON,
            reservation.name.as_str(),
            key,
            reservation.created_by.as_ref(),
            reservation.provision_traceparent.as_deref(),
            expires_at,
            now,
            reservation.agent.as_ref().map(|agent| agent.as_ref()),
        )
        .execute(&mut *tx)
        .await
        .map_err(|error| storage(error.into()))?;
        tx.commit().await.map_err(|error| storage(error.into()))?;

        Ok(Reserved::New(Reservation {
            id: reservation.id,
            team_id: reservation.team_id,
            host: HostId::new(host),
            purchase_key: reservation.purchase_key,
            name: reservation.name,
            resources: reservation.resources,
            catalog_entry: reservation.catalog_entry,
            created_by: reservation.created_by,
            provision_traceparent: reservation.provision_traceparent,
            expires_at,
            created_at: now,
            agent: reservation.agent,
        }))
    }
}
