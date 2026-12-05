//! Postgres transactions and durable delivery leases.
use crate::domain::{models::*, ports::*};
use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::{share_permission::access_level::AccessLevel, sharing::SharingFacts};
use rootcause::prelude::IntoRootcause;
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use uuid::Uuid;

impl From<sqlx::Error> for RequestError {
    fn from(value: sqlx::Error) -> Self {
        Self::Internal(value.into())
    }
}

/// Postgres request store. Clone shares the pool, never an open transaction.
#[derive(Clone)]
pub struct PgRequestRepository {
    pool: PgPool,
}
impl PgRequestRepository {
    /// Construct at the composition root.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}
/// Entity-scoped transaction; the domain decides which changes to write.
pub struct PgRequestTransaction {
    tx: Transaction<'static, Postgres>,
    entity: ShareEntity,
    facts: SharingFacts,
}
#[derive(sqlx::FromRow)]
struct StoredRequest {
    id: Uuid,
    requester_id: String,
    requested_level: AccessLevel,
    status: String,
    revision: i32,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    resolved_at: Option<DateTime<Utc>>,
    granted_level: Option<AccessLevel>,
    retry_after: Option<DateTime<Utc>>,
    requested_by_agent: Option<Uuid>,
}
/// A stored request row that does not decode into an [`AccessRequest`].
#[derive(Debug, thiserror::Error)]
enum StoredRequestError {
    #[error("unknown entity_access_request.status {0:?}")]
    UnknownStatus(String),
    #[error("entity_access_request.requester_id is not a user id")]
    InvalidRequester,
}
impl From<StoredRequestError> for RequestError {
    fn from(value: StoredRequestError) -> Self {
        Self::Internal(value.into())
    }
}
impl TryFrom<StoredRequest> for AccessRequest {
    type Error = StoredRequestError;
    fn try_from(r: StoredRequest) -> Result<Self, Self::Error> {
        let status = r
            .status
            .parse::<RequestStatus>()
            .map_err(|_| StoredRequestError::UnknownStatus(r.status.clone()))?;
        Ok(Self {
            id: r.id,
            requester_id: MacroUserIdStr::try_from(r.requester_id)
                .map_err(|_| StoredRequestError::InvalidRequester)?,
            requested_level: r.requested_level,
            status,
            revision: r.revision,
            created_at: r.created_at,
            updated_at: r.updated_at,
            resolved_at: r.resolved_at,
            granted_level: r.granted_level,
            retry_after: r.retry_after,
            requested_by_agent: r.requested_by_agent,
        })
    }
}
/// Decodes a page of rows, skipping (and logging) any row that does not
/// decode so one bad row cannot hide every other request from reviewers.
fn decode_rows(rows: Vec<StoredRequest>) -> Vec<AccessRequest> {
    rows.into_iter()
        .filter_map(|row| {
            let id = row.id;
            AccessRequest::try_from(row)
                .inspect_err(|error| {
                    tracing::warn!(
                        table = "entity_access_request",
                        request_id = %id,
                        error = %error,
                        "skipping undecodable access request row"
                    );
                })
                .ok()
        })
        .collect()
}
impl RequestRepository for PgRequestRepository {
    type Transaction = PgRequestTransaction;
    async fn begin(&self, entity: ShareEntity) -> Result<Self::Transaction, RequestError> {
        let mut tx = self.pool.begin().await?;
        // Folder grant propagation and topology changes must read the same
        // serialized snapshot. Acquire the global guard before entity/row locks.
        if entity.entity_type == ShareEntityType::Project {
            entity_access_db_utils::team_share::acquire_guard(&mut tx).await?;
        }
        // Stable PostgreSQL hash: serialize first creation as well as existing rows.
        let kind = model_entity::EntityType::from(entity.entity_type);
        let lock_key = format!("access-request:{}:{}", kind.as_ref(), entity.entity_id);
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            lock_key
        )
        .execute(tx.as_mut())
        .await?;
        let facts = entity_access_db_utils::direct_share::facts(&mut tx, &entity.entity_id, kind)
            .await
            .map_err(|error| RequestError::Internal(error.into_rootcause()))?
            .ok_or(RequestError::NotFound)?;
        Ok(PgRequestTransaction { tx, entity, facts })
    }
    async fn claim_events(&self) -> Result<Vec<RequestEvent>, RequestError> {
        let rows = sqlx::query_scalar!(
            r#"WITH due AS (
            SELECT id FROM entity_access_request_event
            WHERE delivered_at IS NULL AND available_at <= now()
            ORDER BY created_at, id FOR UPDATE SKIP LOCKED LIMIT 25
        ) UPDATE entity_access_request_event e SET available_at = now() + interval '30 seconds'
        FROM due WHERE e.id = due.id RETURNING e.payload AS "payload!: Json<RequestEvent>""#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }
    async fn delivered(&self, id: Uuid) -> Result<(), RequestError> {
        sqlx::query!(
            "UPDATE entity_access_request_event SET delivered_at = now() WHERE id = $1",
            id
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
impl PgRequestTransaction {
    async fn read(
        &mut self,
        user: Option<&str>,
        id: Option<Uuid>,
    ) -> Result<Option<AccessRequest>, RequestError> {
        let kind = model_entity::EntityType::from(self.entity.entity_type);
        let row = sqlx::query_as!(StoredRequest, r#"SELECT id, requester_id, requested_level AS "requested_level: AccessLevel", status, revision, created_at, updated_at, resolved_at, granted_level AS "granted_level: AccessLevel", retry_after, requested_by_agent
            FROM entity_access_request WHERE entity_type = $1 AND entity_id = $2 AND ($3::text IS NULL OR requester_id = $3) AND ($4::uuid IS NULL OR id = $4) LIMIT 1"#,
            kind.as_ref(), self.entity.entity_id, user, id).fetch_optional(self.tx.as_mut()).await?;
        Ok(row.map(AccessRequest::try_from).transpose()?)
    }
}
impl RequestTransaction for PgRequestTransaction {
    fn facts(&self) -> &SharingFacts {
        &self.facts
    }
    async fn mine(
        &mut self,
        user: &MacroUserIdStr<'_>,
    ) -> Result<Option<AccessRequest>, RequestError> {
        self.read(Some(user.as_ref()), None).await
    }
    async fn request(&mut self, id: Uuid) -> Result<Option<AccessRequest>, RequestError> {
        self.read(None, Some(id)).await
    }
    async fn pending(
        &mut self,
        offset: u32,
        limit: u32,
    ) -> Result<(Vec<AccessRequest>, i64), RequestError> {
        let kind = model_entity::EntityType::from(self.entity.entity_type);
        // `'pending'` stays a literal: a bound status would stop generic plans
        // from using the partial index on pending requests.
        let total = sqlx::query_scalar!("SELECT count(*) AS \"count!\" FROM entity_access_request WHERE entity_type = $1 AND entity_id = $2 AND status = 'pending'", kind.as_ref(), self.entity.entity_id).fetch_one(self.tx.as_mut()).await?;
        let rows = sqlx::query_as!(StoredRequest, r#"SELECT id, requester_id, requested_level AS "requested_level: AccessLevel", status, revision, created_at, updated_at, resolved_at, granted_level AS "granted_level: AccessLevel", retry_after, requested_by_agent
            FROM entity_access_request WHERE entity_type = $1 AND entity_id = $2 AND status = 'pending' ORDER BY created_at, id LIMIT $3 OFFSET $4"#,
            kind.as_ref(), self.entity.entity_id, i64::from(limit), i64::from(offset)).fetch_all(self.tx.as_mut()).await?;
        Ok((decode_rows(rows), total))
    }
    async fn save(&mut self, r: &AccessRequest) -> Result<(), RequestError> {
        let kind = model_entity::EntityType::from(self.entity.entity_type);
        let status = r.status.as_ref();
        sqlx::query!(r#"INSERT INTO entity_access_request(id, entity_type, entity_id, requester_id, requested_level, status, revision, created_at, updated_at, resolved_at, granted_level, retry_after, requested_by_agent)
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)
            ON CONFLICT(id) DO UPDATE SET requested_level = EXCLUDED.requested_level, status = EXCLUDED.status, revision = EXCLUDED.revision, created_at = EXCLUDED.created_at, updated_at = EXCLUDED.updated_at, resolved_at = EXCLUDED.resolved_at, granted_level = EXCLUDED.granted_level, retry_after = EXCLUDED.retry_after, requested_by_agent = EXCLUDED.requested_by_agent"#,
            r.id, kind.as_ref(), self.entity.entity_id, r.requester_id.as_ref(), r.requested_level as _, status, r.revision, r.created_at, r.updated_at, r.resolved_at, r.granted_level as _, r.retry_after, r.requested_by_agent).execute(self.tx.as_mut()).await?;
        Ok(())
    }
    async fn shares_team(
        &mut self,
        a: &MacroUserIdStr<'_>,
        b: &MacroUserIdStr<'_>,
    ) -> Result<bool, RequestError> {
        let shared = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                SELECT 1 FROM team_user mine
                JOIN team_user theirs ON theirs.team_id = mine.team_id
                WHERE mine.user_id = $1 AND theirs.user_id = $2
            ) AS "shared!""#,
            a.as_ref(),
            b.as_ref(),
        )
        .fetch_one(self.tx.as_mut())
        .await?;
        Ok(shared)
    }
    async fn direct_access(&mut self) -> Result<Vec<DirectAccess>, RequestError> {
        Ok(entity_access_db_utils::direct_share::list(
            &mut self.tx,
            &self.entity.entity_id,
            self.entity.entity_type.into(),
        )
        .await
        .map_err(|error| RequestError::Internal(error.into_rootcause()))?
        .into_iter()
        .map(|(user_id, access_level)| DirectAccess {
            user_id,
            access_level,
        })
        .collect())
    }
    async fn grant(
        &mut self,
        user: &MacroUserIdStr<'_>,
        level: Option<AccessLevel>,
        upgrade_only: bool,
    ) -> Result<(), RequestError> {
        entity_access_db_utils::direct_share::set(
            &mut self.tx,
            &self.entity.entity_id,
            self.entity.entity_type.into(),
            user,
            level,
            upgrade_only,
        )
        .await
        .map_err(|error| RequestError::Internal(error.into_rootcause()))
    }
    async fn stopped_residents(
        &mut self,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Resident>, RequestError> {
        if self.entity.entity_type != ShareEntityType::Harness {
            return Ok(Vec::new());
        }
        let rows = sqlx::query!(
            r#"
            SELECT b.id, b.name
            FROM agent_configs ac
            JOIN bots b ON b.id = ac.bot_id
            WHERE ac.harness_id = $1
              AND b.owner_user_id = $2
              AND b.deleted_at IS NULL
              AND b.has_agent
              AND NOT ac.is_coding
              AND NOT agent_owner_can_run(b.id)
            ORDER BY b.created_at
            "#,
            self.entity.entity_id,
            owner.as_ref(),
        )
        .fetch_all(self.tx.as_mut())
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| Resident {
                bot_id: row.id,
                name: row.name,
            })
            .collect())
    }
    async fn enqueue(&mut self, mut event: RequestEvent) -> Result<(), RequestError> {
        opentelemetry::global::get_text_map_propagator(|propagator| {
            propagator.inject_context(
                &tracing::Span::current().context(),
                &mut event.trace_context,
            );
        });
        let request_id = event.request.as_ref().map(|r| r.id);
        if let Some(id) = request_id {
            // Each durable event withdraws its immediate predecessor. Chaining
            // those withdrawals also handles delivery in reverse order without
            // copying the entire notification history into every new payload.
            let previous_revision = event.request.as_ref().map(|request| request.revision - 1);
            let previous = sqlx::query_scalar!(r#"SELECT payload AS "payload!: Json<RequestEvent>" FROM entity_access_request_event WHERE request_id = $1 AND (payload->'request'->>'revision')::int = $2 LIMIT 1"#, id, previous_revision)
                .fetch_optional(self.tx.as_mut()).await?;
            event.superseded = previous
                .filter(|e| {
                    e.0.request
                        .as_ref()
                        .is_some_and(|r| r.status == RequestStatus::Pending)
                })
                .map(|e| vec![(e.0.id, e.0.reviewers)])
                .unwrap_or_default();
        }
        sqlx::query!(
            "INSERT INTO entity_access_request_event(id, request_id, payload) VALUES ($1,$2,$3)",
            event.id,
            request_id,
            Json(&event) as _
        )
        .execute(self.tx.as_mut())
        .await?;
        Ok(())
    }
    async fn commit(self) -> Result<(), RequestError> {
        self.tx.commit().await.map_err(Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_rows_skips_a_row_with_an_unknown_status() {
        let created_at = DateTime::parse_from_rfc3339("2026-12-05T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let good_id = Uuid::parse_str("019aee00-0000-7000-8000-000000000001").unwrap();
        let bad_id = Uuid::parse_str("019aee00-0000-7000-8000-000000000002").unwrap();
        let rows = vec![
            StoredRequest {
                id: bad_id,
                requester_id: "macro|first@example.com".to_string(),
                requested_level: AccessLevel::Edit,
                status: "archived".to_string(),
                revision: 1,
                created_at,
                updated_at: created_at,
                resolved_at: None,
                granted_level: None,
                retry_after: None,
                requested_by_agent: None,
            },
            StoredRequest {
                id: good_id,
                requester_id: "macro|second@example.com".to_string(),
                requested_level: AccessLevel::View,
                status: "pending".to_string(),
                revision: 1,
                created_at,
                updated_at: created_at,
                resolved_at: None,
                granted_level: None,
                retry_after: None,
                requested_by_agent: None,
            },
        ];

        let decoded = decode_rows(rows);

        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].id, good_id);
        assert_eq!(decoded[0].status, RequestStatus::Pending);
        assert_eq!(decoded[0].requester_id.as_ref(), "macro|second@example.com");
    }

    #[test]
    fn stored_status_spellings_are_unchanged() {
        assert_eq!(RequestStatus::Pending.as_ref(), "pending");
        assert_eq!(RequestStatus::Granted.as_ref(), "granted");
        assert_eq!(RequestStatus::Denied.as_ref(), "denied");
        assert_eq!(RequestStatus::Cancelled.as_ref(), "cancelled");
        assert_eq!(
            "cancelled".parse::<RequestStatus>().unwrap(),
            RequestStatus::Cancelled
        );
    }
}
