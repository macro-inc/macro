//! Bounded reads of one mailbox for the correspondent picker. Every query runs
//! under what is left of the shared deadline; running out fails the whole read.
use super::CompaniesRepositoryImpl;
use crm_core::{email_correspondents::*, model::CrmError};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use std::{collections::HashSet, time::Instant};
use tracing::Instrument;
use uuid::Uuid;

fn out_of_time(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::PoolTimedOut)
        || error
            .as_database_error()
            .and_then(|error| error.code())
            .as_deref()
            == Some("57014")
}

fn read_error(error: sqlx::Error) -> CrmError {
    if out_of_time(&error) {
        CrmError::EmailCorrespondentsDeadline
    } else {
        CrmError::StorageLayerError(error.into())
    }
}

fn shared_read_error(error: CrmError) -> CrmError {
    match error {
        CrmError::StorageLayerError(cause)
            if cause.downcast_ref::<sqlx::Error>().is_some_and(out_of_time) =>
        {
            CrmError::EmailCorrespondentsDeadline
        }
        other => other,
    }
}

async fn begin_read(
    pool: &PgPool,
    deadline: Instant,
) -> Result<Transaction<'static, Postgres>, CrmError> {
    let mut tx = tokio::time::timeout_at(deadline.into(), pool.begin())
        .await
        .map_err(|_| CrmError::EmailCorrespondentsDeadline)?
        .map_err(read_error)?;
    sqlx::query!("SET TRANSACTION READ ONLY")
        .execute(&mut *tx)
        .await
        .map_err(read_error)?;
    Ok(tx)
}

async fn limit_time(conn: &mut PgConnection, deadline: Instant) -> Result<(), CrmError> {
    let remaining = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    if remaining == 0 {
        return Err(CrmError::EmailCorrespondentsDeadline);
    }
    sqlx::query!(
        "SELECT set_config('statement_timeout', $1, true)",
        format!("{remaining}ms")
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(read_error)?;
    Ok(())
}

fn count(messages: i64) -> u32 {
    u32::try_from(messages).unwrap_or(u32::MAX)
}

impl EmailCorrespondentRepository for CompaniesRepositoryImpl {
    #[tracing::instrument(
        skip_all,
        fields(
            team_id = %request.team_id,
            link_id = %request.link_id,
            sent_addresses = tracing::field::Empty,
            received_addresses = tracing::field::Empty,
            blocked_domains = tracing::field::Empty,
        ),
        err
    )]
    async fn scan_email_correspondents(
        &self,
        request: CorrespondentScanRequest,
    ) -> Result<CorrespondentScan, CrmError> {
        let mut tx = begin_read(&self.pool, request.deadline).await?;
        limit_time(&mut tx, request.deadline).await?;
        let internal_domains =
            Self::read_mailbox_domains(&mut tx, request.team_id, &request.owner_id)
                .await
                .map_err(shared_read_error)?
                .into_iter()
                .map(|mailbox| mailbox.domain)
                .collect();

        limit_time(&mut tx, request.deadline).await?;
        let sent = sqlx::query_file!(
            "src/companies_repo/email_policy/correspondents/sent.sql",
            request.link_id,
            request.since,
            CORRESPONDENT_SENT_MESSAGES,
            CORRESPONDENT_RECIPIENTS_PER_MESSAGE,
            request.team_id,
            request.owner_id,
            CORRESPONDENT_REPLY_PROBES,
            CORRESPONDENT_REPLY_MESSAGES,
        )
        .fetch_all(&mut *tx)
        .instrument(tracing::info_span!(
            "crm.email_policy.correspondents.sent_scan"
        ))
        .await
        .map_err(read_error)?;

        limit_time(&mut tx, request.deadline).await?;
        let received = sqlx::query_file!(
            "src/companies_repo/email_policy/correspondents/received.sql",
            request.link_id,
            request.since,
            CORRESPONDENT_THREADS,
            CORRESPONDENT_MESSAGES_PER_THREAD,
            request.team_id,
            request.owner_id,
        )
        .fetch_all(&mut *tx)
        .instrument(tracing::info_span!(
            "crm.email_policy.correspondents.received_scan"
        ))
        .await
        .map_err(read_error)?;

        let span = tracing::Span::current();
        span.record("sent_addresses", sent.len());
        span.record("received_addresses", received.len());
        let facts: Vec<CorrespondentFact> = sent
            .into_iter()
            .map(|row| CorrespondentFact {
                email: row.email,
                name: row.name,
                sent: count(row.messages),
                last_sent: Some(row.last_at),
                received: u32::from(row.reply_at.is_some()),
                last_received: row.reply_at,
                latest_inbound: row.reply_message,
            })
            .chain(received.into_iter().map(|row| CorrespondentFact {
                email: row.email,
                name: row.name,
                received: count(row.messages),
                last_received: Some(row.last_at),
                latest_inbound: Some(row.latest_message),
                ..Default::default()
            }))
            .collect();

        let exclusions = tracing::info_span!("crm.email_policy.correspondents.exclusions");
        limit_time(&mut tx, request.deadline).await?;
        let blocked_domains = sqlx::query_file_scalar!(
            "src/companies_repo/email_policy/correspondents/blocked.sql",
            request.team_id,
            request.owner_id,
        )
        .fetch_all(&mut *tx)
        .instrument(exclusions.clone())
        .await
        .map_err(read_error)?;
        limit_time(&mut tx, request.deadline).await?;
        let own_addresses = sqlx::query_file_scalar!(
            "src/companies_repo/email_policy/correspondents/own_addresses.sql",
            request.owner_id,
        )
        .fetch_all(&mut *tx)
        .instrument(exclusions)
        .await
        .map_err(read_error)?;
        span.record("blocked_domains", blocked_domains.len());
        tx.commit().await.map_err(read_error)?;
        Ok(CorrespondentScan {
            facts,
            internal_domains,
            own_addresses,
            blocked_domains,
        })
    }

    #[tracing::instrument(
        name = "crm.email_policy.correspondents.bulk_check",
        skip_all,
        fields(link_id = %link_id, messages = messages.len()),
        err
    )]
    async fn bulk_email_messages(
        &self,
        link_id: Uuid,
        messages: Vec<Uuid>,
        deadline: Instant,
    ) -> Result<HashSet<Uuid>, CrmError> {
        let mut tx = begin_read(&self.pool, deadline).await?;
        limit_time(&mut tx, deadline).await?;
        let bulk = sqlx::query_file_scalar!(
            "src/companies_repo/email_policy/correspondents/bulk.sql",
            link_id,
            &messages,
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(read_error)?
        .into_iter()
        .collect();
        tx.commit().await.map_err(read_error)?;
        Ok(bulk)
    }
}
