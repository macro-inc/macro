//! Packets in Postgres.
//!
//! A packet is one row whose `state` column holds the whole aggregate. Every
//! change runs in one transaction that locks the row, so two changes to one
//! packet never interleave, and what a change owes (secrets, mail, document
//! records) commits with it or not at all.

use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use rootcause::Report;
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::domain::models::{
    AccessId, ContractDatabase, ConvertedFrom, DatabaseColor, DatabaseId, DocumentId,
    DocumentSource, Packet, PacketId, RecipientId,
};
use crate::domain::ports::{
    Allow, Change, ContractsError, Decide, DecideMerge, MailMessage, NewToken, PacketStore,
    QueuedMail, Reach, StoredDocument, StoredToken, TokenGrant,
};

/// What a signing secret's row says it is for.
const PURPOSE_SIGN: &str = "sign";
/// What a completed packet's link row says it is for.
const PURPOSE_VIEW: &str = "view";

/// Why the store failed.
#[derive(Debug, thiserror::Error)]
pub enum PgPacketStoreError {
    /// The database refused or failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// A stored packet or message is not the shape this code writes.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A stored value is outside the set this code writes.
    #[error("unexpected stored {kind}: {value}")]
    Corrupt {
        /// What was being read.
        kind: &'static str,
        /// What was found.
        value: String,
    },
}

/// Packets, document records, secrets, and the outbox, in MacroDB.
#[derive(Debug, Clone)]
pub struct PgPacketStore {
    pool: PgPool,
}

impl PgPacketStore {
    /// A store over this pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Begin a transaction that gives up rather than run long: none of these
    /// statements has reason to.
    async fn begin(&self) -> Result<Transaction<'static, Postgres>, PgPacketStoreError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '10s'")
            .execute(&mut *transaction)
            .await?;
        Ok(transaction)
    }
}

/// An adapter failure, as the domain carries it.
fn report(error: impl Into<PgPacketStoreError>) -> Report {
    Report::new(error.into()).into_dynamic()
}

/// An adapter failure inside a use case that can also refuse.
fn failed(error: impl Into<PgPacketStoreError>) -> ContractsError {
    ContractsError::Internal(report(error))
}

fn packet_from(state: serde_json::Value) -> Result<Packet, PgPacketStoreError> {
    Ok(serde_json::from_value(state)?)
}

fn corrupt(kind: &'static str, value: &str) -> PgPacketStoreError {
    PgPacketStoreError::Corrupt {
        kind,
        value: value.to_owned(),
    }
}

/// Lock a packet's row and read it, if the caller may reach it.
async fn lock_packet(
    transaction: &mut Transaction<'static, Postgres>,
    reach: &Reach,
    id: PacketId,
) -> Result<Option<Packet>, PgPacketStoreError> {
    let row = sqlx::query!(
        "SELECT user_id, state FROM contract_packet_entities WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(&mut **transaction)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };
    if let Reach::Owner(user) = reach
        && row.user_id != *user
    {
        return Ok(None);
    }
    packet_from(row.state).map(Some)
}

/// Store everything a change carries except the packet row itself: the
/// documents it now holds, its new secrets, and its mail.
///
/// `released` names packets whose documents this packet may take over, which
/// is how a merge moves them.
async fn store_owed(
    transaction: &mut Transaction<'static, Postgres>,
    change: &Change,
    released: &[Uuid],
) -> Result<(), ContractsError> {
    let packet = &change.packet;
    let held: Vec<Uuid> = packet
        .documents
        .iter()
        .map(|document| document.id.0)
        .collect();

    sqlx::query!(
        "UPDATE contract_documents SET packet_id = NULL WHERE packet_id = $1 AND id <> ALL($2)",
        packet.id.0,
        &held
    )
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;

    let taken = sqlx::query!(
        r#"
        UPDATE contract_documents
        SET packet_id = $1
        WHERE id = ANY($2)
          AND user_id = $3
          AND (packet_id IS NULL OR packet_id = $1 OR packet_id = ANY($4))
        "#,
        packet.id.0,
        &held,
        packet.owner.id,
        released
    )
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;
    // A listed document that is missing, someone else's, or already in
    // another packet must not be signed as part of this one.
    if taken.rows_affected() != held.len() as u64 {
        return Err(ContractsError::NotFound);
    }

    store_tokens(transaction, packet.id, &change.tokens).await?;
    store_mail(transaction, packet.id, &change.mail).await
}

async fn store_tokens(
    transaction: &mut Transaction<'static, Postgres>,
    packet: PacketId,
    tokens: &[NewToken],
) -> Result<(), ContractsError> {
    if tokens.is_empty() {
        return Ok(());
    }
    let hashes: Vec<Vec<u8>> = tokens.iter().map(|token| token.hash.to_vec()).collect();
    let recipients: Vec<Uuid> = tokens.iter().map(|token| token.recipient.0).collect();
    let mut purposes = Vec::with_capacity(tokens.len());
    let mut accesses = Vec::with_capacity(tokens.len());
    let mut expiries = Vec::with_capacity(tokens.len());
    for token in tokens {
        match token.grant {
            TokenGrant::Sign { access } => {
                purposes.push(PURPOSE_SIGN.to_owned());
                accesses.push(Some(access.0));
                expiries.push(None);
            }
            TokenGrant::View { expires_at } => {
                purposes.push(PURPOSE_VIEW.to_owned());
                accesses.push(None);
                expiries.push(Some(expires_at));
            }
        }
    }

    sqlx::query!(
        r#"
        INSERT INTO contract_signing_tokens
            (token_hash, packet_id, recipient_id, purpose, access_id, expires_at)
        SELECT token.hash, $1, token.recipient_id, token.purpose, token.access_id, token.expires_at
        FROM unnest($2::bytea[], $3::uuid[], $4::text[], $5::uuid[], $6::timestamptz[])
            AS token(hash, recipient_id, purpose, access_id, expires_at)
        "#,
        packet.0,
        &hashes,
        &recipients,
        &purposes,
        &accesses as &[Option<Uuid>],
        &expiries as &[Option<DateTime<Utc>>]
    )
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;
    Ok(())
}

async fn store_mail(
    transaction: &mut Transaction<'static, Postgres>,
    packet: PacketId,
    mail: &[MailMessage],
) -> Result<(), ContractsError> {
    if mail.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = mail.iter().map(|_| Uuid::now_v7()).collect();
    let messages = mail
        .iter()
        .map(serde_json::to_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(failed)?;

    sqlx::query!(
        r#"
        INSERT INTO contract_outbox (id, packet_id, message)
        SELECT mail.id, $1, mail.message
        FROM unnest($2::uuid[], $3::jsonb[]) AS mail(id, message)
        "#,
        packet.0,
        &ids,
        &messages
    )
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;
    Ok(())
}

async fn update_packet(
    transaction: &mut Transaction<'static, Postgres>,
    change: &Change,
) -> Result<(), ContractsError> {
    let state = serde_json::to_value(&change.packet).map_err(failed)?;
    sqlx::query!(
        r#"
        UPDATE contract_packet_entities
        SET name = $2, state = $3, due_at = $4, updated_at = now()
        WHERE id = $1
        "#,
        change.packet.id.0,
        change.packet.title,
        state,
        change.due_at
    )
    .execute(&mut **transaction)
    .await
    .map_err(failed)?;
    Ok(())
}

#[async_trait]
impl PacketStore for PgPacketStore {
    #[tracing::instrument(name = "contracts.store.databases", skip_all, err)]
    async fn databases(&self, user: &str) -> Result<Vec<ContractDatabase>, Report> {
        let rows = sqlx::query!(
            "SELECT id, name, color FROM contract_databases WHERE user_id = $1 ORDER BY id LIMIT 500",
            user
        )
        .fetch_all(&self.pool)
        .await
        .map_err(report)?;

        rows.into_iter()
            .map(|row| {
                let color = DatabaseColor::from_str(&row.color)
                    .map_err(|_| report(corrupt("database color", &row.color)))?;
                Ok(ContractDatabase {
                    id: DatabaseId(row.id),
                    name: row.name,
                    color,
                })
            })
            .collect()
    }

    #[tracing::instrument(name = "contracts.store.seed_databases", skip_all, err)]
    async fn seed_databases(
        &self,
        user: &str,
        starters: &[ContractDatabase],
    ) -> Result<Vec<ContractDatabase>, Report> {
        let ids: Vec<Uuid> = starters.iter().map(|database| database.id.0).collect();
        let names: Vec<String> = starters
            .iter()
            .map(|database| database.name.clone())
            .collect();
        let colors: Vec<String> = starters
            .iter()
            .map(|database| database.color.to_string())
            .collect();

        let mut transaction = self.begin().await.map_err(report)?;
        // Two first visits at once would both find no databases; the lock
        // makes the second wait and then find the first one's.
        sqlx::query!(
            "SELECT pg_advisory_xact_lock(hashtextextended($1, 0))",
            format!("contract_databases:{user}")
        )
        .execute(&mut *transaction)
        .await
        .map_err(report)?;
        sqlx::query!(
            r#"
            INSERT INTO contract_databases (id, user_id, name, color)
            SELECT starter.id, $1, starter.name, starter.color
            FROM unnest($2::uuid[], $3::text[], $4::text[]) AS starter(id, name, color)
            WHERE NOT EXISTS (SELECT 1 FROM contract_databases WHERE user_id = $1)
            "#,
            user,
            &ids,
            &names,
            &colors
        )
        .execute(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;

        self.databases(user).await
    }

    #[tracing::instrument(name = "contracts.store.add_database", skip_all, err)]
    async fn add_database(
        &self,
        user: &str,
        database: &ContractDatabase,
        limit: u32,
    ) -> Result<bool, Report> {
        let added = sqlx::query!(
            r#"
            INSERT INTO contract_databases (id, user_id, name, color)
            SELECT $1, $2, $3, $4
            WHERE (SELECT count(*) FROM contract_databases WHERE user_id = $2) < $5
            "#,
            database.id.0,
            user,
            database.name,
            database.color.as_ref(),
            i64::from(limit)
        )
        .execute(&self.pool)
        .await
        .map_err(report)?;
        Ok(added.rows_affected() == 1)
    }

    #[tracing::instrument(name = "contracts.store.packets", skip_all, fields(rows = tracing::field::Empty), err)]
    async fn packets(
        &self,
        user: &str,
        before: Option<PacketId>,
        limit: u32,
    ) -> Result<Vec<Packet>, Report> {
        let mut transaction = self.begin().await.map_err(report)?;
        let rows = sqlx::query!(
            r#"
            SELECT id, state
            FROM contract_packet_entities
            WHERE user_id = $1
              AND id < COALESCE($2::uuid, 'ffffffff-ffff-ffff-ffff-ffffffffffff')
            ORDER BY id DESC
            LIMIT $3
            "#,
            user,
            before.map(|id| id.0),
            i64::from(limit)
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;
        tracing::Span::current().record("rows", rows.len());

        // A packet that no longer decodes is left out and logged, so one bad
        // row cannot empty the whole workspace.
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                packet_from(row.state)
                    .inspect_err(|error| {
                        tracing::error!(?error, packet_id = %row.id, "stored contract packet does not decode");
                    })
                    .ok()
            })
            .collect())
    }

    #[tracing::instrument(name = "contracts.store.changed_packets", skip_all, fields(rows = tracing::field::Empty), err)]
    async fn changed_packets(
        &self,
        user: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<(Packet, DateTime<Utc>)>, Report> {
        let mut transaction = self.begin().await.map_err(report)?;
        let rows = sqlx::query!(
            r#"
            SELECT id, state, updated_at
            FROM contract_packet_entities
            WHERE user_id = $1 AND updated_at > $2
            ORDER BY updated_at
            LIMIT $3
            "#,
            user,
            since,
            i64::from(limit)
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;
        tracing::Span::current().record("rows", rows.len());

        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let packet = packet_from(row.state)
                    .inspect_err(|error| {
                        tracing::error!(?error, packet_id = %row.id, "stored contract packet does not decode");
                    })
                    .ok()?;
                Some((packet, row.updated_at))
            })
            .collect())
    }

    #[tracing::instrument(name = "contracts.store.packet", skip_all, err)]
    async fn packet(&self, reach: &Reach, id: PacketId) -> Result<Option<Packet>, Report> {
        let row = sqlx::query!(
            "SELECT user_id, state FROM contract_packet_entities WHERE id = $1",
            id.0
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(report)?;

        let Some(row) = row else {
            return Ok(None);
        };
        if let Reach::Owner(user) = reach
            && row.user_id != *user
        {
            return Ok(None);
        }
        packet_from(row.state).map(Some).map_err(report)
    }

    #[tracing::instrument(name = "contracts.store.create", skip_all, err)]
    async fn create(&self, user: &str, change: Change) -> Result<Packet, ContractsError> {
        let state = serde_json::to_value(&change.packet).map_err(failed)?;
        let mut transaction = self.begin().await.map_err(failed)?;
        sqlx::query!(
            r#"
            INSERT INTO contract_packet_entities (id, user_id, name, state, due_at)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            change.packet.id.0,
            user,
            change.packet.title,
            state,
            change.due_at
        )
        .execute(&mut *transaction)
        .await
        .map_err(failed)?;
        store_owed(&mut transaction, &change, &[]).await?;
        transaction.commit().await.map_err(failed)?;
        Ok(change.packet)
    }

    #[tracing::instrument(name = "contracts.store.change", skip_all, fields(packet_id = %id.0), err)]
    async fn change(
        &self,
        reach: Reach,
        id: PacketId,
        decide: Decide,
    ) -> Result<Packet, ContractsError> {
        let mut transaction = self.begin().await.map_err(failed)?;
        let current = lock_packet(&mut transaction, &reach, id)
            .await
            .map_err(failed)?
            .ok_or(ContractsError::NotFound)?;

        let change = decide(&current)?;
        // A step that changed nothing, such as a second view of the same
        // packet, writes nothing.
        let unchanged =
            change.packet == current && change.tokens.is_empty() && change.mail.is_empty();
        if unchanged {
            return Ok(change.packet);
        }
        update_packet(&mut transaction, &change).await?;
        store_owed(&mut transaction, &change, &[]).await?;
        transaction.commit().await.map_err(failed)?;
        Ok(change.packet)
    }

    #[tracing::instrument(
        name = "contracts.store.merge",
        skip_all,
        fields(packet_id = %target.0, source_packet_id = %source.0),
        err
    )]
    async fn merge(
        &self,
        user: &str,
        target: PacketId,
        source: PacketId,
        decide: DecideMerge,
    ) -> Result<Packet, ContractsError> {
        let reach = Reach::Owner(user.to_owned());
        let mut transaction = self.begin().await.map_err(failed)?;

        // Both rows are locked in id order, so two merges of the same pair
        // in opposite directions cannot deadlock.
        let (first, second) = if target.0 <= source.0 {
            (target, source)
        } else {
            (source, target)
        };
        let first_packet = lock_packet(&mut transaction, &reach, first)
            .await
            .map_err(failed)?
            .ok_or(ContractsError::NotFound)?;
        let second_packet = lock_packet(&mut transaction, &reach, second)
            .await
            .map_err(failed)?
            .ok_or(ContractsError::NotFound)?;
        let (into, from) = if first == target {
            (first_packet, second_packet)
        } else {
            (second_packet, first_packet)
        };

        let change = decide(&into, &from)?;
        update_packet(&mut transaction, &change).await?;
        store_owed(&mut transaction, &change, &[source.0]).await?;
        // Deleting the source ends its links and unsent mail, and leaves any
        // document the target did not take to be cleaned up.
        sqlx::query!(
            "DELETE FROM contract_packet_entities WHERE id = $1",
            source.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(failed)?;
        transaction.commit().await.map_err(failed)?;
        Ok(change.packet)
    }

    #[tracing::instrument(name = "contracts.store.delete", skip_all, fields(packet_id = %id.0), err)]
    async fn delete(&self, user: &str, id: PacketId, allow: Allow) -> Result<(), ContractsError> {
        let reach = Reach::Owner(user.to_owned());
        let mut transaction = self.begin().await.map_err(failed)?;
        let current = lock_packet(&mut transaction, &reach, id)
            .await
            .map_err(failed)?
            .ok_or(ContractsError::NotFound)?;
        allow(&current)?;

        sqlx::query!("DELETE FROM contract_packet_entities WHERE id = $1", id.0)
            .execute(&mut *transaction)
            .await
            .map_err(failed)?;
        transaction.commit().await.map_err(failed)?;
        Ok(())
    }

    #[tracing::instrument(name = "contracts.store.token", skip_all, err)]
    async fn token(&self, hash: [u8; 32]) -> Result<Option<StoredToken>, Report> {
        let row = sqlx::query!(
            r#"
            SELECT packet_id, recipient_id, purpose, access_id, expires_at
            FROM contract_signing_tokens
            WHERE token_hash = $1
            "#,
            hash.as_slice()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(report)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let grant = match (row.purpose.as_str(), row.access_id, row.expires_at) {
            (PURPOSE_SIGN, Some(access), _) => TokenGrant::Sign {
                access: AccessId(access),
            },
            (PURPOSE_VIEW, _, Some(expires_at)) => TokenGrant::View { expires_at },
            _ => return Err(report(corrupt("signing token purpose", &row.purpose))),
        };
        Ok(Some(StoredToken {
            packet: PacketId(row.packet_id),
            recipient: RecipientId(row.recipient_id),
            grant,
        }))
    }

    #[tracing::instrument(name = "contracts.store.add_document", skip_all, fields(document_id = %document.id.0), err)]
    async fn add_document(&self, user: &str, document: &StoredDocument) -> Result<(), Report> {
        sqlx::query!(
            r#"
            INSERT INTO contract_documents
                (id, user_id, file_id, name, page_count, byte_size, sha256, source, converted_from)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            "#,
            document.id.0,
            user,
            document.file_id,
            document.name,
            i32::try_from(document.page_count).unwrap_or(i32::MAX),
            i64::try_from(document.byte_size).unwrap_or(i64::MAX),
            document.sha256,
            document.source.as_ref(),
            document.converted_from.as_ref().map(AsRef::<str>::as_ref)
        )
        .execute(&self.pool)
        .await
        .map_err(report)?;
        Ok(())
    }

    #[tracing::instrument(name = "contracts.store.documents", skip_all, fields(ids = ids.len()), err)]
    async fn documents(
        &self,
        user: &str,
        ids: &[DocumentId],
    ) -> Result<Vec<StoredDocument>, Report> {
        let ids: Vec<Uuid> = ids.iter().map(|id| id.0).collect();
        let rows = sqlx::query_as!(
            DocumentRow,
            r#"
            SELECT id, packet_id, file_id, name, page_count, byte_size, sha256, source, converted_from
            FROM contract_documents
            WHERE id = ANY($1) AND user_id = $2
            "#,
            &ids,
            user
        )
        .fetch_all(&self.pool)
        .await
        .map_err(report)?;
        rows.into_iter().map(DocumentRow::into_stored).collect()
    }

    #[tracing::instrument(name = "contracts.store.packet_document", skip_all, fields(document_id = %id.0), err)]
    async fn packet_document(
        &self,
        packet: PacketId,
        id: DocumentId,
    ) -> Result<Option<StoredDocument>, Report> {
        let row = sqlx::query_as!(
            DocumentRow,
            r#"
            SELECT id, packet_id, file_id, name, page_count, byte_size, sha256, source, converted_from
            FROM contract_documents
            WHERE id = $1 AND packet_id = $2
            "#,
            id.0,
            packet.0
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(report)?;
        row.map(DocumentRow::into_stored).transpose()
    }

    #[tracing::instrument(name = "contracts.store.forget_document", skip_all, fields(document_id = %id.0), err)]
    async fn forget_document(&self, user: &str, id: DocumentId) -> Result<Option<String>, Report> {
        sqlx::query_scalar!(
            r#"
            DELETE FROM contract_documents
            WHERE id = $1 AND user_id = $2 AND packet_id IS NULL
            RETURNING file_id
            "#,
            id.0,
            user
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(report)
    }

    #[tracing::instrument(name = "contracts.store.forget_unattached", skip_all, err)]
    async fn forget_unattached(
        &self,
        before: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<String>, Report> {
        let mut transaction = self.begin().await.map_err(report)?;
        let files = sqlx::query_scalar!(
            r#"
            DELETE FROM contract_documents
            WHERE id IN (
                SELECT id
                FROM contract_documents
                WHERE packet_id IS NULL AND created_at < $1
                ORDER BY created_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            RETURNING file_id
            "#,
            before,
            i64::from(limit)
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;
        Ok(files)
    }

    #[tracing::instrument(name = "contracts.store.due_packets", skip_all, err)]
    async fn due_packets(&self, now: DateTime<Utc>, limit: u32) -> Result<Vec<PacketId>, Report> {
        let mut transaction = self.begin().await.map_err(report)?;
        let ids = sqlx::query_scalar!(
            r#"
            SELECT id
            FROM contract_packet_entities
            WHERE due_at IS NOT NULL AND due_at <= $1
            ORDER BY due_at
            LIMIT $2
            "#,
            now,
            i64::from(limit)
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;
        Ok(ids.into_iter().map(PacketId).collect())
    }

    #[tracing::instrument(name = "contracts.store.put_off", skip_all, fields(packet_id = %id.0), err)]
    async fn put_off(&self, id: PacketId, until: DateTime<Utc>) -> Result<(), Report> {
        // Only a packet that is still due is put off, so a packet that was
        // handled, or rescheduled by a change, in the meantime keeps its time.
        sqlx::query!(
            r#"
            UPDATE contract_packet_entities
            SET due_at = $2
            WHERE id = $1 AND due_at IS NOT NULL AND due_at < $2
            "#,
            id.0,
            until
        )
        .execute(&self.pool)
        .await
        .map_err(report)?;
        Ok(())
    }

    #[tracing::instrument(name = "contracts.store.claim_mail", skip_all, err)]
    async fn claim_mail(&self, limit: u32) -> Result<Vec<QueuedMail>, Report> {
        let mut transaction = self.begin().await.map_err(report)?;
        // Claiming counts the attempt and puts the message off, doubling the
        // wait each time up to six hours. A replica that dies mid-send leaves
        // the message to be tried again instead of losing it. The exponent is
        // capped before the power is taken, so a row that is claimed many
        // times cannot overflow the interval and fail the whole claim.
        let rows = sqlx::query!(
            r#"
            UPDATE contract_outbox
            SET attempts = attempts + 1,
                next_attempt_at = now()
                    + make_interval(mins => LEAST(power(2, LEAST(attempts, 9))::int, 360))
            WHERE id IN (
                SELECT id
                FROM contract_outbox
                WHERE next_attempt_at <= now()
                ORDER BY next_attempt_at
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, packet_id, message, attempts
            "#,
            i64::from(limit)
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(report)?;
        transaction.commit().await.map_err(report)?;

        // A message that no longer decodes can never be sent. It is logged
        // and dropped rather than claimed again forever.
        let mut claimed = Vec::with_capacity(rows.len());
        let mut unreadable = Vec::new();
        for row in rows {
            match serde_json::from_value(row.message) {
                Ok(message) => claimed.push(QueuedMail {
                    id: row.id,
                    packet: PacketId(row.packet_id),
                    message,
                    attempts: u16::try_from(row.attempts).unwrap_or(u16::MAX),
                }),
                Err(error) => {
                    tracing::error!(?error, outbox_id = %row.id, packet_id = %row.packet_id, "queued contract mail does not decode; dropping it");
                    unreadable.push(row.id);
                }
            }
        }
        if !unreadable.is_empty() {
            sqlx::query!(
                "DELETE FROM contract_outbox WHERE id = ANY($1)",
                &unreadable
            )
            .execute(&self.pool)
            .await
            .map_err(report)?;
        }
        Ok(claimed)
    }

    #[tracing::instrument(name = "contracts.store.finish_mail", skip_all, err)]
    async fn finish_mail(&self, id: Uuid) -> Result<(), Report> {
        sqlx::query!("DELETE FROM contract_outbox WHERE id = $1", id)
            .execute(&self.pool)
            .await
            .map_err(report)?;
        Ok(())
    }
}

/// A `contract_documents` row.
struct DocumentRow {
    id: Uuid,
    packet_id: Option<Uuid>,
    file_id: String,
    name: String,
    page_count: i32,
    byte_size: i64,
    sha256: String,
    source: String,
    converted_from: Option<String>,
}

impl DocumentRow {
    fn into_stored(self) -> Result<StoredDocument, Report> {
        let source = DocumentSource::from_str(&self.source)
            .map_err(|_| report(corrupt("document source", &self.source)))?;
        let converted_from = self
            .converted_from
            .as_deref()
            .map(|value| {
                ConvertedFrom::from_str(value)
                    .map_err(|_| report(corrupt("document conversion", value)))
            })
            .transpose()?;
        Ok(StoredDocument {
            id: DocumentId(self.id),
            file_id: self.file_id,
            name: self.name,
            page_count: u32::try_from(self.page_count).unwrap_or_default(),
            byte_size: u64::try_from(self.byte_size).unwrap_or_default(),
            sha256: self.sha256,
            source,
            converted_from,
            packet: self.packet_id.map(PacketId),
        })
    }
}

#[cfg(test)]
mod test;
