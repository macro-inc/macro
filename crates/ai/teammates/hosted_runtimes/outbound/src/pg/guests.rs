//! Postgres adapter for [`GuestStore`], and the guest claim secrets the
//! operator issues and revokes ([`PgComputerRepo`]'s share).

use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

use super::{PgComputerError, PgComputerRepo};
use hosted_runtimes_core::enrollment::EnrollmentGeneration;
use hosted_runtimes_core::guest::{
    ClaimFacts, ClaimVerdict, GUEST_CONNECTION_LEASE, GuestClaim, GuestConnection,
    GuestConnectionId, GuestCredentialId, GuestIdentity, GuestStore, HarnessReplica, judge_claim,
};
use hosted_runtimes_core::ids::ComputerId;

/// How long a renewal may take in all: half the renewal period, so a stalled
/// one ends before the next tick and that one still lands inside the lease.
const RENEWAL_TIMEOUT: Duration = Duration::from_secs(5);

/// SQLSTATE `lock_not_available`: a `lock_timeout` ran out.
const LOCK_NOT_AVAILABLE: &str = "55P03";

/// [`GuestStore`] (and `GuestCommandStore`) over the `hosted_runtime_guest_*` tables.
#[derive(Clone)]
pub struct PgGuests {
    pub(super) pool: PgPool,
    /// One connection only renewals use, so a burst of other work can't hold
    /// them past the lease.
    renewal_pool: PgPool,
}

impl PgGuests {
    /// Over `pool`; renewals get their own connection to the same database.
    pub fn new(pool: PgPool) -> Self {
        let statement_timeout = format!("{}ms", RENEWAL_TIMEOUT.as_millis());
        let renewal_pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(RENEWAL_TIMEOUT)
            .connect_lazy_with(
                pool.connect_options()
                    .as_ref()
                    .clone()
                    .options([("statement_timeout", statement_timeout.as_str())]),
            );
        Self { pool, renewal_pool }
    }
}

fn stored_generation(generation: i64) -> Result<EnrollmentGeneration, PgComputerError> {
    Ok(EnrollmentGeneration::new(u32::try_from(generation)?))
}

fn stored_hash(hash: Vec<u8>) -> Result<[u8; 32], PgComputerError> {
    hash.try_into()
        .map_err(|_| PgComputerError::Corrupt("a stored hash is not 32 bytes".to_owned()))
}

/// The serde name of a hello value, as presence stores it.
pub(super) fn wire_name(value: impl serde::Serialize) -> Result<String, PgComputerError> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(name) => Ok(name),
        _ => Err(PgComputerError::Corrupt(
            "a hello value is not a string".to_owned(),
        )),
    }
}

impl GuestStore for PgGuests {
    type Err = PgComputerError;

    #[tracing::instrument(skip_all, fields(computer_id = %claim.computer_id), err)]
    async fn claim(&self, claim: GuestClaim) -> Result<ClaimVerdict, PgComputerError> {
        let computer = claim.computer_id.as_uuid();
        let generation = i64::from(claim.generation.get());
        let mut transaction = self.pool.begin().await?;

        // The guard the operator holds while it issues a secret, through the
        // fleet's create. A claim waits for it only briefly, off the shared
        // pool's time, and the guest retries.
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *transaction)
            .await?;
        let key = format!("hosted-enrollment:{}", claim.computer_id);
        let locked = sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))", key)
            .execute(&mut *transaction)
            .await;
        match locked {
            Ok(_) => {}
            Err(sqlx::Error::Database(error))
                if error.code().as_deref() == Some(LOCK_NOT_AVAILABLE) =>
            {
                return Ok(ClaimVerdict::Busy);
            }
            Err(error) => return Err(error.into()),
        }

        let current = sqlx::query_scalar!(
            "SELECT enrollment_generation FROM hosted_runtime WHERE id = $1",
            computer,
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(stored_generation)
        .transpose()?;
        let issued = sqlx::query_scalar!(
            r#"
            SELECT secret_hash
            FROM hosted_runtime_guest_claim
            WHERE computer_id = $1 AND generation = $2
            FOR UPDATE
            "#,
            computer,
            generation,
        )
        .fetch_optional(&mut *transaction)
        .await?
        .map(stored_hash)
        .transpose()?;

        let verdict = judge_claim(
            &ClaimFacts { current, issued },
            claim.generation,
            &claim.secret_hash,
        );
        if verdict != ClaimVerdict::Granted {
            return Ok(verdict);
        }

        sqlx::query!(
            "UPDATE hosted_runtime_guest_claim SET claimed_at = now() WHERE computer_id = $1 AND generation = $2",
            computer,
            generation,
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            r#"
            UPDATE hosted_runtime_guest_credential SET revoked_at = now()
            WHERE computer_id = $1 AND generation <= $2 AND revoked_at IS NULL
            "#,
            computer,
            generation,
        )
        .execute(&mut *transaction)
        .await?;
        sqlx::query!(
            r#"
            INSERT INTO hosted_runtime_guest_credential (id, computer_id, generation, token_hash, prefix)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            claim.credential.id.as_uuid(),
            computer,
            generation,
            claim.credential.hash.as_slice(),
            claim.credential.prefix,
        )
        .execute(&mut *transaction)
        .await?;
        // The computer's harness, as macrod's connect records it on a
        // person's computer (`set_harness`): the live one its enrollment
        // paired, which the screen and the computer list name. An agent
        // computer runs no macrod, so its guest's claim records it.
        sqlx::query!(
            r#"
            UPDATE hosted_runtime c SET harness_id = h.id
            FROM harnesses h
            WHERE c.id = $1
              AND h.computer_id = c.id
              AND h.deleted_at IS NULL
              AND c.harness_id IS DISTINCT FROM h.id
              AND NOT EXISTS (
                  SELECT 1 FROM hosted_runtime other
                  WHERE other.harness_id = h.id AND other.id <> c.id
              )
            "#,
            computer,
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(verdict)
    }

    #[tracing::instrument(skip_all, err)]
    async fn authenticate(&self, hash: [u8; 32]) -> Result<Option<GuestIdentity>, PgComputerError> {
        // A redialing guest writes `last_used_at` at most once a minute.
        let row = sqlx::query!(
            r#"
            WITH found AS (
                SELECT id, computer_id, generation, last_used_at
                FROM hosted_runtime_guest_credential
                WHERE token_hash = $1 AND revoked_at IS NULL
            ), touched AS (
                UPDATE hosted_runtime_guest_credential AS credential SET last_used_at = now()
                FROM found
                WHERE credential.id = found.id
                    AND (found.last_used_at IS NULL OR found.last_used_at < now() - interval '1 minute')
            )
            SELECT id AS "id!", computer_id AS "computer_id!", generation AS "generation!" FROM found
            "#,
            hash.as_slice(),
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|row| {
            Ok(GuestIdentity {
                credential: GuestCredentialId::from_uuid(row.id),
                computer_id: ComputerId::new_from_uuid(row.computer_id),
                generation: stored_generation(row.generation)?,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, fields(credentials = credentials.len()), err)]
    async fn revoked(
        &self,
        credentials: Vec<GuestCredentialId>,
    ) -> Result<Vec<GuestCredentialId>, PgComputerError> {
        let ids: Vec<_> = credentials.iter().map(|id| id.as_uuid()).collect();
        let revoked = sqlx::query_scalar!(
            r#"
            SELECT id FROM hosted_runtime_guest_credential
            WHERE id = ANY($1) AND revoked_at IS NOT NULL
            "#,
            &ids,
        )
        .fetch_all(&self.renewal_pool);
        let revoked = tokio::time::timeout(RENEWAL_TIMEOUT, revoked)
            .await
            .map_err(|_| sqlx::Error::PoolTimedOut)??;
        Ok(revoked
            .into_iter()
            .map(GuestCredentialId::from_uuid)
            .collect())
    }

    #[tracing::instrument(skip_all, fields(computer_id = %connection.identity.computer_id, connection = %connection.id), err)]
    async fn connected(&self, connection: GuestConnection) -> Result<(), PgComputerError> {
        let hello = &connection.hello;
        let capabilities: Vec<String> = hello
            .capabilities
            .known
            .iter()
            .map(|capability| <&str>::from(*capability).to_owned())
            .collect();
        // The newest socket of a computer is its socket, whichever replica
        // holds it.
        sqlx::query!(
            r#"
            INSERT INTO hosted_runtime_guest_connection (
                computer_id, connection_id, credential_id, replica_id, lease_expires_at,
                protocol, build_version, build_commit, capabilities, image, runtime_version,
                home_status, connected_at
            )
            VALUES ($1, $2, $3, $4, now() + make_interval(secs => $5), $6, $7, $8, $9, $10, $11, $12, now())
            ON CONFLICT (computer_id) DO UPDATE SET
                connection_id = EXCLUDED.connection_id,
                credential_id = EXCLUDED.credential_id,
                replica_id = EXCLUDED.replica_id,
                lease_expires_at = EXCLUDED.lease_expires_at,
                protocol = EXCLUDED.protocol,
                build_version = EXCLUDED.build_version,
                build_commit = EXCLUDED.build_commit,
                capabilities = EXCLUDED.capabilities,
                image = EXCLUDED.image,
                runtime_version = EXCLUDED.runtime_version,
                home_status = EXCLUDED.home_status,
                connected_at = EXCLUDED.connected_at
            "#,
            connection.identity.computer_id.as_uuid(),
            connection.id.as_uuid(),
            connection.identity.credential.as_uuid(),
            connection.replica.as_uuid(),
            GUEST_CONNECTION_LEASE.as_secs_f64(),
            i32::from(hello.protocol),
            hello.build.version,
            hello.build.commit,
            &capabilities,
            hello.image,
            hello.runtime,
            wire_name(hello.home)?,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(connections = live.len()), err)]
    async fn renew(
        &self,
        replica: HarnessReplica,
        live: Vec<(ComputerId, GuestConnectionId)>,
    ) -> Result<Vec<GuestConnectionId>, PgComputerError> {
        let (computers, connections): (Vec<_>, Vec<_>) = live
            .iter()
            .map(|(computer, connection)| (computer.as_uuid(), connection.as_uuid()))
            .unzip();
        let renewed = sqlx::query_scalar!(
            r#"
            UPDATE hosted_runtime_guest_connection AS connection
            SET lease_expires_at = now() + make_interval(secs => $4), replica_id = $3
            FROM UNNEST($1::uuid[], $2::uuid[]) AS live(computer_id, connection_id)
            WHERE connection.computer_id = live.computer_id
                AND connection.connection_id = live.connection_id
            RETURNING connection.connection_id
            "#,
            &computers,
            &connections,
            replica.as_uuid(),
            GUEST_CONNECTION_LEASE.as_secs_f64(),
        )
        .fetch_all(&self.renewal_pool);
        // The pool's own timeouts can't bound a socket that went silent.
        let renewed = tokio::time::timeout(RENEWAL_TIMEOUT, renewed)
            .await
            .map_err(|_| sqlx::Error::PoolTimedOut)??;
        Ok(renewed
            .into_iter()
            .map(GuestConnectionId::from_uuid)
            .collect())
    }

    #[tracing::instrument(skip_all, fields(%computer_id, %connection), err)]
    async fn disconnected(
        &self,
        computer_id: ComputerId,
        connection: GuestConnectionId,
    ) -> Result<bool, PgComputerError> {
        let forgotten = sqlx::query!(
            "DELETE FROM hosted_runtime_guest_connection WHERE computer_id = $1 AND connection_id = $2",
            computer_id.as_uuid(),
            connection.as_uuid(),
        )
        .execute(&self.pool)
        .await?
        .rows_affected();
        Ok(forgotten > 0)
    }
}

impl PgComputerRepo {
    pub(super) async fn insert_guest_secret(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
        secret_hash: [u8; 32],
    ) -> Result<(), PgComputerError> {
        // A claimed generation keeps its secret: re-issuing it changes nothing.
        sqlx::query!(
            r#"
            INSERT INTO hosted_runtime_guest_claim (computer_id, generation, secret_hash)
            VALUES ($1, $2, $3)
            ON CONFLICT (computer_id, generation) DO UPDATE
            SET secret_hash = EXCLUDED.secret_hash, issued_at = now()
            WHERE hosted_runtime_guest_claim.claimed_at IS NULL
            "#,
            computer_id.as_uuid(),
            i64::from(generation.get()),
            secret_hash.as_slice(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub(super) async fn guest_claim_made(
        &self,
        computer_id: ComputerId,
        generation: EnrollmentGeneration,
    ) -> Result<bool, PgComputerError> {
        let claimed = sqlx::query_scalar!(
            r#"
            SELECT claimed_at IS NOT NULL AS "claimed!"
            FROM hosted_runtime_guest_claim
            WHERE computer_id = $1 AND generation = $2
            "#,
            computer_id.as_uuid(),
            i64::from(generation.get()),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(claimed.unwrap_or(false))
    }

    pub(super) async fn revoke_guests(
        &self,
        computer_id: ComputerId,
    ) -> Result<(), PgComputerError> {
        sqlx::query!(
            r#"
            WITH revoked AS (
                UPDATE hosted_runtime_guest_credential SET revoked_at = now()
                WHERE computer_id = $1 AND revoked_at IS NULL
            )
            DELETE FROM hosted_runtime_guest_claim WHERE computer_id = $1 AND claimed_at IS NULL
            "#,
            computer_id.as_uuid(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
