//! Approval request persistence. A request, its answer and its outbox events
//! commit together.
use agent_approval_events::{AgentApprovalDanger, AgentApprovalScreenshot};
use agent_approvals_core::{
    models::{Answer, ApprovalStatus, StoredApprovalRequest},
    ports::{
        ApprovalError, ApprovalEvent, ApprovalEventKind, ApprovalOpened, ApprovalRepository,
        NewApprovalRequest,
    },
};
use chrono::{DateTime, Utc};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[cfg(test)]
mod test;

const UNDELIVERED_BATCH: i64 = 100;

/// Approval requests in MacroDB.
pub struct PgApprovalRepository {
    pool: PgPool,
}

impl PgApprovalRepository {
    /// Store in `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// A transaction no statement or lock wait can hold for long.
    async fn bounded_transaction(&self) -> Result<Transaction<'static, Postgres>, ApprovalError> {
        let mut transaction = self.pool.begin().await.map_err(database_error)?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        sqlx::query!("SET LOCAL lock_timeout = '2s'")
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        Ok(transaction)
    }
}

fn database_error(error: sqlx::Error) -> ApprovalError {
    tracing::warn!(error = %error, "agent approvals database error");
    ApprovalError::Unavailable
}

fn user(id: String) -> Result<MacroUserIdStr<'static>, ApprovalError> {
    MacroUserIdStr::parse_from_str(&id)
        .map(CowLike::into_owned)
        .map_err(|_| ApprovalError::Unavailable)
}

/// One stored row, as every query here selects it.
struct Row {
    id: Uuid,
    team_id: Uuid,
    agent_user_id: String,
    channel_id: Uuid,
    danger: String,
    purpose: String,
    screenshot_file_id: Option<String>,
    screenshot_width: Option<i32>,
    screenshot_height: Option<i32>,
    addressed_to: Vec<String>,
    status: String,
    answered_by: Option<String>,
    answered_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    used_at: Option<DateTime<Utc>>,
}

impl Row {
    fn decode(self) -> Result<StoredApprovalRequest, ApprovalError> {
        // The table's CHECK keeps the three screenshot columns null together.
        let screenshot = match (
            self.screenshot_file_id,
            self.screenshot_width,
            self.screenshot_height,
        ) {
            (Some(file_id), Some(width), Some(height)) => Some(AgentApprovalScreenshot {
                file_id,
                width: u32::try_from(width).map_err(|_| ApprovalError::Unavailable)?,
                height: u32::try_from(height).map_err(|_| ApprovalError::Unavailable)?,
            }),
            (None, None, None) => None,
            _ => return Err(ApprovalError::Unavailable),
        };
        Ok(StoredApprovalRequest {
            id: self.id,
            team: self.team_id,
            agent: user(self.agent_user_id)?,
            channel: self.channel_id,
            danger: AgentApprovalDanger::parse(&self.danger).ok_or(ApprovalError::Unavailable)?,
            purpose: self.purpose,
            screenshot,
            addressed_to: self
                .addressed_to
                .into_iter()
                .map(user)
                .collect::<Result<_, _>>()?,
            status: ApprovalStatus::parse(&self.status).ok_or(ApprovalError::Unavailable)?,
            answered_by: self.answered_by.map(user).transpose()?,
            answered_at: self.answered_at,
            created_at: self.created_at,
            expires_at: self.expires_at,
            used_at: self.used_at,
        })
    }
}

async fn enqueue(
    connection: &mut PgConnection,
    request: Uuid,
    kind: ApprovalEventKind,
) -> Result<(), ApprovalError> {
    let kind = match kind {
        ApprovalEventKind::Created => "created",
        ApprovalEventKind::Answered => "answered",
    };
    sqlx::query!(
        "INSERT INTO agent_approval_request_events(id,request_id,kind) VALUES($1,$2,$3)",
        Uuid::now_v7(),
        request,
        kind
    )
    .execute(connection)
    .await
    .map_err(database_error)?;
    Ok(())
}

#[async_trait::async_trait]
impl ApprovalRepository for PgApprovalRepository {
    #[tracing::instrument(
        name = "agent_approvals.request.commit",
        skip_all,
        err,
        fields(danger = request.danger.as_str(), outcome = tracing::field::Empty)
    )]
    async fn open(&self, request: NewApprovalRequest) -> Result<ApprovalOpened, ApprovalError> {
        let mut transaction = self.bounded_transaction().await?;
        let danger = request.danger.as_str();

        // A lapsed open request for this ask is expired first, so the open
        // index admits a new one.
        sqlx::query!(
            "UPDATE agent_approval_requests SET status='expired'
            WHERE agent_user_id=$1 AND channel_id=$2 AND danger=$3 AND purpose=$4
                AND status='open' AND expires_at<=now()",
            request.agent.as_ref(),
            request.channel,
            danger,
            request.purpose
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;

        let addressed_to: Vec<String> = request
            .addressed_to
            .iter()
            .map(ToString::to_string)
            .collect();
        let screenshot = request.screenshot.as_ref();
        let width = screenshot
            .map(|screenshot| i32::try_from(screenshot.width))
            .transpose()
            .map_err(|_| ApprovalError::Invalid)?;
        let height = screenshot
            .map(|screenshot| i32::try_from(screenshot.height))
            .transpose()
            .map_err(|_| ApprovalError::Invalid)?;

        // The open index decides between two concurrent asks: the loser
        // inserts nothing and reads the winner's request below.
        let created = sqlx::query_as!(
            Row,
            r#"INSERT INTO agent_approval_requests(id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,expires_at)
            VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,'open',$11)
            ON CONFLICT (agent_user_id,channel_id,danger,purpose) WHERE status='open' DO NOTHING
            RETURNING id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,answered_by,answered_at,created_at,expires_at,used_at"#,
            request.id,
            request.team,
            request.agent.as_ref(),
            request.channel,
            danger,
            request.purpose,
            screenshot.map(|screenshot| screenshot.file_id.as_str()),
            width,
            height,
            &addressed_to,
            request.expires_at
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?;

        let opened = match created {
            Some(created) => {
                enqueue(&mut transaction, request.id, ApprovalEventKind::Created).await?;
                ApprovalOpened::Created(created.decode()?)
            }
            None => {
                let existing = sqlx::query_as!(
                    Row,
                    r#"SELECT id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,answered_by,answered_at,created_at,expires_at,used_at
                    FROM agent_approval_requests
                    WHERE agent_user_id=$1 AND channel_id=$2 AND danger=$3 AND purpose=$4 AND status='open'"#,
                    request.agent.as_ref(),
                    request.channel,
                    danger,
                    request.purpose
                )
                .fetch_one(&mut *transaction)
                .await
                .map_err(database_error)?;
                ApprovalOpened::Existing(existing.decode()?)
            }
        };
        transaction.commit().await.map_err(database_error)?;

        let outcome = match opened {
            ApprovalOpened::Created(_) => "created",
            ApprovalOpened::Existing(_) => "existing",
        };
        tracing::Span::current().record("outcome", outcome);
        Ok(opened)
    }

    #[tracing::instrument(name = "agent_approvals.request.read", skip_all, err, fields(request_id = %id))]
    async fn request(&self, id: Uuid) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        sqlx::query_as!(
            Row,
            r#"SELECT id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,answered_by,answered_at,created_at,expires_at,used_at
            FROM agent_approval_requests WHERE id=$1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?
        .map(Row::decode)
        .transpose()
    }

    #[tracing::instrument(name = "agent_approvals.request.settle", skip_all, err, fields(request_id = %id, answered = tracing::field::Empty))]
    async fn answer(
        &self,
        id: Uuid,
        answer: Answer,
        answered_by: &MacroUserIdStr<'static>,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        let mut transaction = self.bounded_transaction().await?;
        let status = ApprovalStatus::from(answer).as_str();
        let answered = sqlx::query_as!(
            Row,
            r#"UPDATE agent_approval_requests
            SET status=$2,answered_by=$3,answered_at=now()
            WHERE id=$1 AND status='open' AND expires_at>now()
            RETURNING id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,answered_by,answered_at,created_at,expires_at,used_at"#,
            id,
            status,
            answered_by.as_ref()
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?;
        let Some(answered) = answered else {
            tracing::Span::current().record("answered", false);
            return Ok(None);
        };
        enqueue(&mut transaction, id, ApprovalEventKind::Answered).await?;
        transaction.commit().await.map_err(database_error)?;
        tracing::Span::current().record("answered", true);
        answered.decode().map(Some)
    }

    #[tracing::instrument(name = "agent_approvals.request.mark_used", skip_all, err, fields(request_id = %id, used = tracing::field::Empty))]
    async fn mark_used(
        &self,
        id: Uuid,
        danger: AgentApprovalDanger,
    ) -> Result<Option<StoredApprovalRequest>, ApprovalError> {
        let used = sqlx::query_as!(
            Row,
            r#"UPDATE agent_approval_requests SET used_at=now()
            WHERE id=$1 AND danger=$2 AND status='approved' AND used_at IS NULL AND expires_at>now()
            RETURNING id,team_id,agent_user_id,channel_id,danger,purpose,screenshot_file_id,screenshot_width,screenshot_height,addressed_to,status,answered_by,answered_at,created_at,expires_at,used_at"#,
            id,
            danger.as_str()
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        tracing::Span::current().record("used", used.is_some());
        used.map(Row::decode).transpose()
    }

    #[tracing::instrument(name = "agent_approvals.events.due", skip_all, err, fields(count = tracing::field::Empty))]
    async fn undelivered_events(&self) -> Result<Vec<ApprovalEvent>, ApprovalError> {
        let rows = sqlx::query!(
            r#"SELECT event.id AS event_id,event.kind,request.id,request.team_id,request.agent_user_id,request.channel_id,request.danger,request.purpose,request.screenshot_file_id,request.screenshot_width,request.screenshot_height,request.addressed_to,request.status,request.answered_by,request.answered_at,request.created_at,request.expires_at,request.used_at
            FROM agent_approval_request_events event
            JOIN agent_approval_requests request ON request.id=event.request_id
            WHERE event.delivered_at IS NULL AND event.retry_after<=now()
            ORDER BY event.retry_after,event.id LIMIT $1"#,
            UNDELIVERED_BATCH
        )
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?;
        tracing::Span::current().record("count", rows.len());

        let mut events = Vec::with_capacity(rows.len());
        for stored in rows {
            let event_id = stored.event_id;
            let kind = match stored.kind.as_str() {
                "created" => Some(ApprovalEventKind::Created),
                "answered" => Some(ApprovalEventKind::Answered),
                _ => None,
            };
            let request = Row {
                id: stored.id,
                team_id: stored.team_id,
                agent_user_id: stored.agent_user_id,
                channel_id: stored.channel_id,
                danger: stored.danger,
                purpose: stored.purpose,
                screenshot_file_id: stored.screenshot_file_id,
                screenshot_width: stored.screenshot_width,
                screenshot_height: stored.screenshot_height,
                addressed_to: stored.addressed_to,
                status: stored.status,
                answered_by: stored.answered_by,
                answered_at: stored.answered_at,
                created_at: stored.created_at,
                expires_at: stored.expires_at,
                used_at: stored.used_at,
            }
            .decode();
            match (kind, request) {
                (Some(kind), Ok(request)) => events.push(ApprovalEvent {
                    id: event_id,
                    kind,
                    request,
                }),
                // An undecodable row backs off instead of holding the batch's head.
                _ => {
                    tracing::warn!(event_id = %event_id, "agent approval event undecodable; deferred");
                    self.defer_event(event_id).await?;
                }
            }
        }
        Ok(events)
    }

    async fn event_delivered(&self, id: Uuid) -> Result<(), ApprovalError> {
        sqlx::query!(
            "UPDATE agent_approval_request_events SET delivered_at=COALESCE(delivered_at,now()) WHERE id=$1",
            id
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(())
    }

    async fn defer_event(&self, id: Uuid) -> Result<(), ApprovalError> {
        // 2^attempts seconds, capped at one hour.
        sqlx::query!(
            "UPDATE agent_approval_request_events SET attempts=attempts+1,retry_after=now()+LEAST(interval '1 hour',interval '1 second'*power(2,LEAST(attempts,12))) WHERE id=$1 AND delivered_at IS NULL",
            id
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(())
    }
}
