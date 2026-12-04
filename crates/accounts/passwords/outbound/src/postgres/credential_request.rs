//! Credential request persistence. A request, its settlement and its outbox
//! events commit together; values never cross this adapter.
use super::*;
use agent_wake::WakeId;
use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords_core::agent::{
    credential_request::{
        CredentialNeed, CredentialRequestStatus, Settlement, StoredCredentialRequest,
    },
    ports::{
        CardSettlement, CredentialRequestEvent, CredentialRequestEventKind,
        CredentialRequestOpened, CredentialRequestRepository, NewCredentialRequest,
    },
};
use sqlx::PgConnection;

const UNDELIVERED_BATCH: i64 = 100;

fn user(id: String) -> Result<MacroUserIdStr<'static>, Error> {
    MacroUserIdStr::parse_from_str(&id)
        .map(CowLike::into_owned)
        .map_err(|_| Error::Unavailable)
}

/// One stored row, as every query here selects it.
struct Row {
    id: Uuid,
    team_id: Uuid,
    agent_user_id: String,
    channel_id: Uuid,
    need: String,
    host: Option<String>,
    purpose: String,
    addressed_to: Vec<String>,
    status: String,
    item_id: Option<Uuid>,
    access_request_id: Option<Uuid>,
    answered_by: Option<String>,
    answered_at: Option<DateTime<Utc>>,
    wake_id: Uuid,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}
impl Row {
    fn decode(self) -> Result<StoredCredentialRequest, Error> {
        Ok(StoredCredentialRequest {
            id: self.id,
            team: TeamId(self.team_id),
            agent: user(self.agent_user_id)?,
            channel: self.channel_id,
            need: CredentialNeed::parse(&self.need).ok_or(Error::Unavailable)?,
            host: self.host,
            purpose: self.purpose,
            addressed_to: self
                .addressed_to
                .into_iter()
                .map(user)
                .collect::<Result<_, _>>()?,
            status: CredentialRequestStatus::parse(&self.status).ok_or(Error::Unavailable)?,
            item: self.item_id.map(ItemId),
            access_request: self.access_request_id,
            answered_by: self.answered_by.map(user).transpose()?,
            answered_at: self.answered_at,
            wake: WakeId(self.wake_id),
            created_at: self.created_at,
            expires_at: self.expires_at,
        })
    }
}

/// Settle an open, unexpired request and enqueue its `answered` event inside
/// the caller's transaction; any other state is `Conflict`.
pub(super) async fn settle(
    connection: &mut PgConnection,
    settlement: &CardSettlement,
    access_request: Option<Uuid>,
) -> Result<StoredCredentialRequest, Error> {
    let status = CredentialRequestStatus::from(settlement.settlement).as_str();
    let access_request = match settlement.settlement {
        Settlement::PendingReview => Some(access_request.ok_or(Error::Invalid)?),
        Settlement::Answered | Settlement::Declined => None,
    };
    let row = sqlx::query_as!(
        Row,
        r#"UPDATE password_agent_credential_requests
        SET status=$3,item_id=$4,access_request_id=$5,answered_by=$6,answered_at=now()
        WHERE id=$1 AND team_id=$2 AND status='open' AND expires_at>now()
        RETURNING id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,item_id,access_request_id,answered_by,answered_at,wake_id,created_at,expires_at"#,
        settlement.request,
        settlement.team.0,
        status,
        settlement.item.map(|item| item.0),
        access_request,
        settlement.answered_by.as_ref()
    )
    .fetch_optional(&mut *connection)
    .await
    .map_err(database_error)?
    .ok_or(Error::Conflict)?;
    enqueue(
        connection,
        settlement.request,
        CredentialRequestEventKind::Answered,
    )
    .await?;
    row.decode()
}

/// Settle the cards awaiting vault request `access_request`'s review, inside
/// the caller's transaction: answered when it was approved, declined (without
/// the item) when denied, each with its `answered` event.
pub(super) async fn settle_reviewed(
    connection: &mut PgConnection,
    access_request: Uuid,
    approved: bool,
) -> Result<(), Error> {
    let settled = sqlx::query_scalar!(
        r#"UPDATE password_agent_credential_requests
        SET status=CASE WHEN $2 THEN 'answered' ELSE 'declined' END,
            item_id=CASE WHEN $2 THEN item_id END,
            access_request_id=NULL
        WHERE access_request_id=$1 AND status='pending_review'
        RETURNING id"#,
        access_request,
        approved
    )
    .fetch_all(&mut *connection)
    .await
    .map_err(database_error)?;
    for request in settled {
        enqueue(connection, request, CredentialRequestEventKind::Answered).await?;
    }
    Ok(())
}

async fn enqueue(
    connection: &mut PgConnection,
    request: Uuid,
    kind: CredentialRequestEventKind,
) -> Result<(), Error> {
    let kind = match kind {
        CredentialRequestEventKind::Created => "created",
        CredentialRequestEventKind::Answered => "answered",
    };
    sqlx::query!(
        "INSERT INTO password_agent_credential_request_events(id,request_id,kind,traceparent) VALUES($1,$2,$3,$4)",
        Uuid::now_v7(),
        request,
        kind,
        passwords_core::trace_context::current()
    )
    .execute(connection)
    .await
    .map_err(database_error)?;
    Ok(())
}

#[async_trait]
impl CredentialRequestRepository for PgRepository {
    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.commit", fields(team_id = %request.team.0, outcome = tracing::field::Empty))]
    async fn open_credential_request(
        &self,
        request: NewCredentialRequest,
    ) -> Result<CredentialRequestOpened, Error> {
        let mut transaction = self.bounded_transaction().await?;
        // Serialize one agent's asks in a team, so the open check, the rate
        // count and the insert see each other.
        let key = format!(
            "passwords/agent-credential-requests/{}/{}",
            request.team.0, request.agent
        );
        sqlx::query!("SELECT pg_advisory_xact_lock(hashtextextended($1,0))", key)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        let need = request.need.as_str();
        // Lapsed open requests for this ask are expired before a new one.
        sqlx::query!(
            "UPDATE password_agent_credential_requests SET status='expired'
            WHERE team_id=$1 AND agent_user_id=$2 AND channel_id=$3 AND need=$4 AND COALESCE(host,'')=COALESCE($5,'')
                AND status='open' AND expires_at<=now()",
            request.team.0,
            request.agent.as_ref(),
            request.channel,
            need,
            request.host.as_deref()
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        let existing = sqlx::query_as!(
            Row,
            r#"SELECT id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,item_id,access_request_id,answered_by,answered_at,wake_id,created_at,expires_at
            FROM password_agent_credential_requests
            WHERE team_id=$1 AND agent_user_id=$2 AND channel_id=$3 AND need=$4 AND COALESCE(host,'')=COALESCE($5,'') AND status='open'"#,
            request.team.0,
            request.agent.as_ref(),
            request.channel,
            need,
            request.host.as_deref()
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?;
        if let Some(existing) = existing {
            transaction.commit().await.map_err(database_error)?;
            tracing::Span::current().record("outcome", "existing");
            return Ok(CredentialRequestOpened::Existing(existing.decode()?));
        }
        let window_start = Utc::now() - request.limits.window;
        let recent = sqlx::query!(
            r#"SELECT count(*) AS "count!",min(created_at) AS oldest FROM password_agent_credential_requests
            WHERE team_id=$1 AND agent_user_id=$2 AND created_at>$3"#,
            request.team.0,
            request.agent.as_ref(),
            window_start
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        if recent.count >= request.limits.max_new_requests {
            // Commit the expiry marks; nothing else was written.
            transaction.commit().await.map_err(database_error)?;
            tracing::Span::current().record("outcome", "rate_limited");
            let oldest = recent.oldest.ok_or(Error::Unavailable)?;
            return Ok(CredentialRequestOpened::RetryAt(
                oldest + request.limits.window,
            ));
        }
        let addressed_to: Vec<String> = request
            .addressed_to
            .iter()
            .map(ToString::to_string)
            .collect();
        let created = sqlx::query_as!(
            Row,
            r#"INSERT INTO password_agent_credential_requests(id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,wake_id,expires_at)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,'open',$9,$10)
            RETURNING id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,item_id,access_request_id,answered_by,answered_at,wake_id,created_at,expires_at"#,
            request.id,
            request.team.0,
            request.agent.as_ref(),
            request.channel,
            need,
            request.host.as_deref(),
            request.purpose,
            &addressed_to,
            request.wake.0,
            request.expires_at
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        enqueue(
            &mut transaction,
            request.id,
            CredentialRequestEventKind::Created,
        )
        .await?;
        transaction.commit().await.map_err(database_error)?;
        tracing::Span::current().record("outcome", "created");
        Ok(CredentialRequestOpened::Created(created.decode()?))
    }

    async fn credential_request(
        &self,
        team: TeamId,
        request: Uuid,
    ) -> Result<Option<StoredCredentialRequest>, Error> {
        sqlx::query_as!(
            Row,
            r#"SELECT id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,item_id,access_request_id,answered_by,answered_at,wake_id,created_at,expires_at
            FROM password_agent_credential_requests WHERE id=$1 AND team_id=$2"#,
            request,
            team.0
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?
        .map(Row::decode)
        .transpose()
    }

    #[tracing::instrument(skip_all, err, name = "passwords.agent.credential_request.settle", fields(team_id = %settlement.team.0, request_id = %settlement.request))]
    async fn settle_credential_request(
        &self,
        settlement: &CardSettlement,
    ) -> Result<StoredCredentialRequest, Error> {
        let mut transaction = self.bounded_transaction().await?;
        let settled = settle(&mut transaction, settlement, None).await?;
        transaction.commit().await.map_err(database_error)?;
        Ok(settled)
    }

    async fn undelivered_credential_request_events(
        &self,
    ) -> Result<Vec<CredentialRequestEvent>, Error> {
        let rows = sqlx::query!(
            r#"SELECT event.id AS event_id,event.kind,event.traceparent,request.id,request.team_id,request.agent_user_id,request.channel_id,request.need,request.host,request.purpose,request.addressed_to,request.status,request.item_id,request.access_request_id,request.answered_by,request.answered_at,request.wake_id,request.created_at,request.expires_at
            FROM password_agent_credential_request_events event
            JOIN password_agent_credential_requests request ON request.id=event.request_id
            WHERE event.delivered_at IS NULL AND event.retry_after<=now()
            ORDER BY event.retry_after,event.id LIMIT $1"#,
            UNDELIVERED_BATCH
        )
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?;
        let mut events = Vec::with_capacity(rows.len());
        for stored in rows {
            let event_id = stored.event_id;
            let traceparent = stored.traceparent;
            let kind = match stored.kind.as_str() {
                "created" => Some(CredentialRequestEventKind::Created),
                "answered" => Some(CredentialRequestEventKind::Answered),
                _ => None,
            };
            let request = Row {
                id: stored.id,
                team_id: stored.team_id,
                agent_user_id: stored.agent_user_id,
                channel_id: stored.channel_id,
                need: stored.need,
                host: stored.host,
                purpose: stored.purpose,
                addressed_to: stored.addressed_to,
                status: stored.status,
                item_id: stored.item_id,
                access_request_id: stored.access_request_id,
                answered_by: stored.answered_by,
                answered_at: stored.answered_at,
                wake_id: stored.wake_id,
                created_at: stored.created_at,
                expires_at: stored.expires_at,
            }
            .decode();
            match (kind, request) {
                (Some(kind), Ok(request)) => events.push(CredentialRequestEvent {
                    id: event_id,
                    kind,
                    request,
                    traceparent,
                }),
                // An undecodable row backs off instead of holding the batch's head.
                _ => {
                    tracing::warn!(event_id = %event_id, "passwords credential request event undecodable; deferred");
                    self.defer_credential_request_event(event_id).await?;
                }
            }
        }
        Ok(events)
    }

    async fn credential_request_event_delivered(&self, id: Uuid) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE password_agent_credential_request_events SET delivered_at=COALESCE(delivered_at,now()) WHERE id=$1",
            id
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(())
    }

    async fn defer_credential_request_event(&self, id: Uuid) -> Result<(), Error> {
        // 2^attempts seconds, capped at one hour, as for request events.
        sqlx::query!(
            "UPDATE password_agent_credential_request_events SET attempts=attempts+1,retry_after=now()+LEAST(interval '1 hour',interval '1 second'*power(2,LEAST(attempts,12))) WHERE id=$1 AND delivered_at IS NULL",
            id
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(())
    }
}

#[cfg(test)]
mod test;
