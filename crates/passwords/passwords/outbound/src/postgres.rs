//! Metadata-only PostgreSQL adapter. The secret payload type never crosses this boundary.
use async_trait::async_trait;
use opentelemetry::trace::TraceContextExt;
use passwords_core::{
    models::*,
    ports::{IntentOrigin, ItemLock, Repository},
};
use sqlx::{PgPool, Postgres, Transaction};
use std::sync::Arc;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing_opentelemetry::OpenTelemetrySpanExt;
use uuid::Uuid;

/// Postgres metadata repository and distributed item-lock adapter.
pub struct PgRepository {
    /// Metadata database pool; private payloads never cross this adapter.
    pool: PgPool,
    lock_admission: Arc<Semaphore>,
    import_capacity: std::num::NonZeroUsize,
}
impl PgRepository {
    /// Construct one shared adapter per pool, reserving half its connections for repository queries.
    /// Pools with fewer than two connections cannot host an independent lease transaction.
    pub fn new(pool: PgPool) -> Result<Self, Error> {
        let capacity = pool.options().get_max_connections() / 2;
        if capacity == 0 {
            return Err(Error::Invalid);
        }
        Ok(Self {
            import_capacity: std::num::NonZeroUsize::new(
                usize::try_from(pool.options().get_max_connections() - 1)
                    .map_err(|_| Error::Invalid)?,
            )
            .ok_or(Error::Invalid)?,
            pool,
            lock_admission: Arc::new(Semaphore::new(
                usize::try_from(capacity).map_err(|_| Error::Invalid)?,
            )),
        })
    }
    /// Whether this namespace has any retained metadata, setup request or closure fence.
    // Order the one-row audit lookup so absent teams cannot scan the growing activity table.
    pub async fn has_team_data(&self, team: TeamId) -> Result<bool, Error> {
        sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM password_item_entities WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_write_intents WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_folders WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_totp_enrollments WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_team_lifecycle WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_vault_setup WHERE team_id=$1) OR (SELECT id FROM password_import_activity WHERE team_id=$1 ORDER BY id LIMIT 1) IS NOT NULL AS "present!""#,team.0)
            .fetch_one(&self.pool).await.map_err(database_error)
    }

    async fn bounded_transaction(&self) -> Result<Transaction<'static, Postgres>, Error> {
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

/// Serialize every journal stage of one operation id across the human intent,
/// agent intent and agent enrollment paths. The lock is the transaction's first
/// statement, before any guard read, so a writer that waited reads the winner's
/// committed row with a fresh snapshot. It is held only for the short stage
/// transaction (never across provider I/O); past the 2s lock budget it is Busy.
async fn reserve_operation(
    transaction: &mut Transaction<'static, Postgres>,
    operation: Uuid,
) -> Result<(), Error> {
    let key = format!("passwords/operation/{operation}");
    sqlx::query!(
        r#"SELECT 1 AS "locked!" FROM pg_advisory_xact_lock(hashtextextended($1, 0))"#,
        key
    )
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    Ok(())
}

fn database_error(error: sqlx::Error) -> Error {
    match error
        .as_database_error()
        .and_then(|error| error.code())
        .as_deref()
    {
        Some("55P03") => Error::Busy,
        Some("23505") => Error::Conflict,
        _ => Error::Unavailable,
    }
}

/// The agent publishing an intent: its account, original wake and stored action.
pub(super) struct IntentPublisher<'a> {
    pub agent: &'a str,
    pub wake: Uuid,
    pub action: &'a str,
}

/// Insert a metadata intent, or accept the identical intent of a retried
/// operation. A retry must match the stored team, item, target version, creator
/// and publisher identity: a human publisher only a row without an agent, an
/// agent only its own row for the same action. The original wake is kept.
async fn publish_intent(
    transaction: &mut Transaction<'static, Postgres>,
    operation: Uuid,
    record: &Record,
    publisher: Option<IntentPublisher<'_>>,
) -> Result<(), Error> {
    let value = serde_json::to_value(record).map_err(|_| Error::Invalid)?;
    let (agent, wake, action) = match &publisher {
        Some(publisher) => (
            Some(publisher.agent),
            Some(publisher.wake),
            Some(publisher.action),
        ),
        None => (None, None, None),
    };
    let result=sqlx::query!("INSERT INTO password_write_intents(operation_id,team_id,item_id,record,agent_user_id,wake_id,agent_action) VALUES($1,$2,$3,$4,$5,$6,$7) ON CONFLICT(operation_id) DO NOTHING",operation,record.metadata.team_id.0,record.metadata.id.0,value,agent,wake,action).execute(&mut **transaction).await.map_err(database_error)?;
    if result.rows_affected() == 0 {
        let row=sqlx::query!("SELECT record,agent_user_id,agent_action FROM password_write_intents WHERE operation_id=$1 AND team_id=$2 AND item_id=$3",operation,record.metadata.team_id.0,record.metadata.id.0).fetch_optional(&mut **transaction).await.map_err(database_error)?.ok_or(Error::Conflict)?;
        let previous: Record =
            serde_json::from_value(row.record).map_err(|_| Error::Unavailable)?;
        if previous.user_id != record.user_id
            || previous.metadata.version != record.metadata.version
            || row.agent_user_id.as_deref() != agent
            || row.agent_action.as_deref() != action
        {
            return Err(Error::Conflict);
        }
    }
    Ok(())
}

/// Commit metadata with its version and revision guard inside `transaction`.
/// A live record's folder is share-locked in the same transaction.
async fn save_record(
    transaction: &mut Transaction<'static, Postgres>,
    record: &Record,
    expected_version: Option<i32>,
) -> Result<(), Error> {
    if !record.deleting
        && let Some(folder) = record.metadata.folder_id
    {
        let live = sqlx::query_scalar!(
            "SELECT id FROM password_folders WHERE team_id=$1 AND id=$2 FOR KEY SHARE",
            record.metadata.team_id.0,
            folder
        )
        .fetch_optional(&mut **transaction)
        .await
        .map_err(database_error)?;
        if live.is_none() {
            return Err(Error::FolderMissing);
        }
    }
    let metadata = serde_json::to_value(&record.metadata).map_err(|_| Error::Invalid)?;
    let grants = serde_json::to_value(&record.grants).map_err(|_| Error::Invalid)?;
    let totp_key_id = record.totp_key_id.map(|key| key.0);
    let credential_use = record
        .credential_use
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|_| Error::Invalid)?;
    let changed=if let Some(expected_version)=expected_version {
        sqlx::query_file!("src/postgres/update_record.sql",record.metadata.team_id.0,record.metadata.id.0,metadata,record.metadata.version,grants,expected_version,record.deleting,totp_key_id,record.revision,credential_use).execute(&mut **transaction).await
    }else{
        sqlx::query!("INSERT INTO password_item_entities(team_id,id,user_id,metadata,version,grants,deleting,totp_key_id,cleanup_due_at,credential_use) VALUES($1,$2,$3,$4,$5,$6,$7,$8,CASE WHEN $7 THEN now()+interval '180 seconds' ELSE NULL END,$9) ON CONFLICT(team_id,id) DO NOTHING",record.metadata.team_id.0,record.metadata.id.0,record.user_id.as_ref(),metadata,record.metadata.version,grants,record.deleting,totp_key_id,credential_use).execute(&mut **transaction).await
    }.map_err(|_|Error::Unavailable)?;
    if changed.rows_affected() != 1 {
        return Err(Error::Conflict);
    }
    // Any change to an existing item, its deletion fence included, tells each
    // agent holding a grant on it to drop a value its runtime may have cached.
    let agents: Vec<&str> = record
        .grants
        .iter()
        .filter(|grant| matches!(grant.kind, GranteeKind::Agent))
        .map(|grant| grant.id.as_str())
        .collect();
    if expected_version.is_some() && !agents.is_empty() {
        sqlx::query!(
            "INSERT INTO password_agent_credential_events(id,team_id,item_id,agent_user_id) SELECT gen_random_uuid(),$1,$2,agent FROM UNNEST($3::text[]) agent",
            record.metadata.team_id.0,
            record.metadata.id.0,
            &agents as &[&str]
        )
        .execute(&mut **transaction)
        .await
        .map_err(database_error)?;
    }
    Ok(())
}

fn trace_id() -> String {
    tracing::Span::current()
        .context()
        .span()
        .span_context()
        .trace_id()
        .to_string()
}

/// The current trace id, or none outside a sampled trace.
fn requesting_trace_id() -> Option<String> {
    let context = tracing::Span::current().context();
    let span = context.span();
    let span_context = span.span_context();
    span_context
        .is_valid()
        .then(|| span_context.trace_id().to_string())
}

struct PgItemLock {
    _admission: OwnedSemaphorePermit,
    _transaction: Transaction<'static, Postgres>,
    _span: tracing::Span,
}
#[async_trait]
impl ItemLock for PgItemLock {
    async fn release(self: Box<Self>) -> Result<(), Error> {
        self._transaction.rollback().await.map_err(database_error)
    }
}

fn setup_state(state: &str) -> Result<VaultSetupState, Error> {
    match state {
        "setting_up" => Ok(VaultSetupState::SettingUp),
        "ready" => Ok(VaultSetupState::Ready),
        "failed" => Ok(VaultSetupState::Failed),
        "needs_recovery" => Ok(VaultSetupState::NeedsRecovery),
        _ => Err(Error::Unavailable),
    }
}
fn setup_state_name(state: VaultSetupState) -> &'static str {
    match state {
        VaultSetupState::SettingUp => "setting_up",
        VaultSetupState::Ready => "ready",
        VaultSetupState::Failed => "failed",
        VaultSetupState::NeedsRecovery => "needs_recovery",
    }
}

fn decode(
    metadata: serde_json::Value,
    user_id: String,
    grants: serde_json::Value,
    deleting: bool,
    revision: i64,
    totp_key_id: Option<Uuid>,
    credential_use: Option<serde_json::Value>,
) -> Result<Record, Error> {
    Ok(Record {
        metadata: serde_json::from_value(metadata).map_err(|_| Error::Unavailable)?,
        user_id: macro_user_id::user_id::MacroUserIdStr::parse_from_str(&user_id)
            .map(macro_user_id::cowlike::CowLike::into_owned)
            .map_err(|_| Error::Unavailable)?,
        grants: serde_json::from_value(grants).map_err(|_| Error::Unavailable)?,
        deleting,
        revision,
        totp_key_id: totp_key_id.map(TotpKeyId),
        credential_use: credential_use
            .map(serde_json::from_value)
            .transpose()
            .map_err(|_| Error::Unavailable)?,
    })
}
// `list` and `matching` spell their row cap (500) as a literal, which sqlx
// needs; keep it the vault's list and match limits.
const _: () = assert!(password_import::vault::MAX_LIST_ITEMS == 500);

/// How much a search must resemble an item's name and URL to find it without
/// being part of them: pg_trgm's `word_similarity` (the `<%` operator, which
/// the team's trigram index serves), so a typo ("gogle") or a longer search
/// around a name ("google acct") finds "Google". Searches read names and URLs
/// only, never values.
const RESEMBLANCE: &str = "0.5";

/// Set `<%`'s threshold for this transaction's searches.
pub(crate) async fn resemblance_threshold(
    transaction: &mut Transaction<'static, Postgres>,
) -> Result<(), Error> {
    sqlx::query_scalar!(
        "SELECT set_config('pg_trgm.word_similarity_threshold', $1, true)",
        RESEMBLANCE
    )
    .fetch_one(&mut **transaction)
    .await
    .map_err(database_error)?;
    Ok(())
}
const _: () = assert!(password_import::vault::MAX_IMPORT_MATCH_NAMES == 500);

/// Creator identities whose items `actor` manages in `team`: `actor` and every
/// team agent `actor` currently owns in `team`.
pub(super) async fn managed_creators(
    transaction: &mut Transaction<'static, Postgres>,
    actor: &Actor,
    team: TeamId,
) -> Result<Vec<String>, Error> {
    let mut creators = sqlx::query_scalar!(
        "SELECT user_id FROM team_agents WHERE team_id=$1 AND created_by=$2",
        team.0,
        actor.user_id.as_ref()
    )
    .fetch_all(&mut **transaction)
    .await
    .map_err(database_error)?;
    creators.push(actor.user_id.to_string());
    Ok(creators)
}

#[async_trait]
impl Repository for PgRepository {
    fn import_capacity(&self) -> std::num::NonZeroUsize {
        self.import_capacity
    }
    async fn is_human(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<bool, Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM "User" WHERE id=$1 AND NOT "isAgent") AS "human!""#,
            user.as_ref()
        )
        .fetch_one(&self.pool)
        .await
        .map_err(database_error)
    }
    async fn is_team_admin(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'_>,
        team: TeamId,
    ) -> Result<bool, Error> {
        sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2 AND team_role IN ('owner','admin')) AS "admin!""#,team.0,user.as_ref())
            .fetch_one(&self.pool).await.map_err(database_error)
    }
    async fn agent_owner(
        &self,
        team: TeamId,
        creator: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<Option<macro_user_id::user_id::MacroUserIdStr<'static>>, Error> {
        let owner = sqlx::query_scalar!(
            r#"SELECT owner.id FROM team_agents agent JOIN "User" owner ON owner.id=agent.created_by WHERE agent.user_id=$1 AND agent.team_id=$2 AND NOT owner."isAgent""#,
            creator.as_ref(),
            team.0
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        owner
            .map(|owner| {
                macro_user_id::user_id::MacroUserIdStr::parse_from_str(&owner)
                    .map(macro_user_id::cowlike::CowLike::into_owned)
                    .map_err(|_| Error::Unavailable)
            })
            .transpose()
    }
    async fn owned_agents(
        &self,
        user: &macro_user_id::user_id::MacroUserIdStr<'_>,
        team: TeamId,
    ) -> Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>, Error> {
        let mut transaction = self.bounded_transaction().await?;
        let rows = sqlx::query_scalar!(
            "SELECT user_id FROM team_agents WHERE team_id=$1 AND created_by=$2",
            team.0,
            user.as_ref()
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)?;
        rows.into_iter()
            .map(|agent| {
                macro_user_id::user_id::MacroUserIdStr::parse_from_str(&agent)
                    .map(macro_user_id::cowlike::CowLike::into_owned)
                    .map_err(|_| Error::Unavailable)
            })
            .collect()
    }
    async fn has_team_data(&self, team: TeamId) -> Result<bool, Error> {
        PgRepository::has_team_data(self, team).await
    }

    async fn has_vault_values(&self, team: TeamId) -> Result<bool, Error> {
        sqlx::query_scalar!(r#"SELECT EXISTS(SELECT 1 FROM password_item_entities WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_write_intents WHERE team_id=$1) OR EXISTS(SELECT 1 FROM password_totp_enrollments WHERE team_id=$1) AS "present!""#,team.0)
            .fetch_one(&self.pool).await.map_err(database_error)
    }
    async fn vault_setup(&self, team: TeamId) -> Result<Option<VaultSetupState>, Error> {
        let state = sqlx::query_scalar!(
            "SELECT state FROM password_vault_setup WHERE team_id=$1",
            team.0
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(database_error)?;
        state.map(|state| setup_state(&state)).transpose()
    }
    async fn request_vault_setup(&self, team: TeamId) -> Result<bool, Error> {
        // Never for a closed team: its purge may already have run, and a retry
        // of that purge returns without asking the provider.
        let inserted = sqlx::query!(
            "INSERT INTO password_vault_setup(team_id, state, requested_trace_id) SELECT $1, 'setting_up', $2 WHERE NOT EXISTS(SELECT 1 FROM password_team_lifecycle WHERE team_id=$1) ON CONFLICT(team_id) DO NOTHING",
            team.0,
            requesting_trace_id()
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(inserted.rows_affected() == 1)
    }
    async fn record_vault_setup(&self, team: TeamId, state: VaultSetupState) -> Result<(), Error> {
        match state {
            // A failed attempt: retry after 5 s, doubling up to 10 minutes.
            VaultSetupState::SettingUp => sqlx::query!(
                "UPDATE password_vault_setup SET attempts=attempts+1, next_attempt_at=now()+LEAST(interval '10 minutes', interval '5 seconds'*power(2, LEAST(attempts, 10))), updated_at=now() WHERE team_id=$1 AND state='setting_up'",
                team.0
            )
            .execute(&self.pool)
            .await,
            // Drift may have no row yet; never record one for a closed team,
            // whose purge may already have removed it.
            VaultSetupState::NeedsRecovery => sqlx::query!(
                "INSERT INTO password_vault_setup(team_id, state) SELECT $1, 'needs_recovery' WHERE NOT EXISTS(SELECT 1 FROM password_team_lifecycle WHERE team_id=$1) ON CONFLICT(team_id) DO UPDATE SET state='needs_recovery', updated_at=now()",
                team.0
            )
            .execute(&self.pool)
            .await,
            // An attempt's outcome finishes only an open request: a purge that
            // removed the row, or another outcome, wins.
            final_state @ (VaultSetupState::Ready | VaultSetupState::Failed) => sqlx::query!(
                "UPDATE password_vault_setup SET state=$2, updated_at=now() WHERE team_id=$1 AND state='setting_up'",
                team.0,
                setup_state_name(final_state)
            )
            .execute(&self.pool)
            .await,
        }
        .map_err(database_error)?;
        Ok(())
    }
    async fn vault_setup_due(&self) -> Result<Vec<DueVaultSetup>, Error> {
        let due = sqlx::query!(
            r#"SELECT setup.team_id, setup.requested_trace_id FROM password_vault_setup setup
               WHERE setup.state='setting_up' AND setup.next_attempt_at<=now()
                 AND EXISTS(SELECT 1 FROM team WHERE team.id=setup.team_id)
                 AND NOT EXISTS(SELECT 1 FROM password_team_lifecycle closed WHERE closed.team_id=setup.team_id)
               ORDER BY setup.next_attempt_at LIMIT 50"#
        )
        .fetch_all(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(due
            .into_iter()
            .map(|row| DueVaultSetup {
                team: TeamId(row.team_id),
                requested_trace_id: row.requested_trace_id,
            })
            .collect())
    }

    async fn request_missing_vault_setups(&self, limit: i64) -> Result<u64, Error> {
        let requested = sqlx::query!(
            r#"INSERT INTO password_vault_setup(team_id, state)
               SELECT team.id, 'setting_up' FROM team
               WHERE NOT EXISTS(SELECT 1 FROM password_vault_setup setup WHERE setup.team_id=team.id)
                 AND NOT EXISTS(SELECT 1 FROM password_team_lifecycle closed WHERE closed.team_id=team.id)
                 AND NOT EXISTS(SELECT 1 FROM password_item_entities item WHERE item.team_id=team.id)
                 AND NOT EXISTS(SELECT 1 FROM password_write_intents intent WHERE intent.team_id=team.id)
                 AND NOT EXISTS(SELECT 1 FROM password_totp_enrollments enrollment WHERE enrollment.team_id=team.id)
               LIMIT $1
               ON CONFLICT(team_id) DO NOTHING"#,
            limit
        )
        .execute(&self.pool)
        .await
        .map_err(database_error)?;
        Ok(requested.rows_affected())
    }

    async fn close_team(&self, team: TeamId) -> Result<(), Error> {
        sqlx::query!("INSERT INTO password_team_lifecycle(team_id) VALUES($1) ON CONFLICT(team_id) DO NOTHING", team.0).execute(&self.pool).await.map_err(|_|Error::Unavailable)?;
        Ok(())
    }
    async fn purge_team_metadata(&self, team: TeamId) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        sqlx::query!(
            "DELETE FROM password_item_entities WHERE team_id=$1",
            team.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        sqlx::query!(
            "DELETE FROM password_write_intents WHERE team_id=$1",
            team.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        sqlx::query!("DELETE FROM password_folders WHERE team_id=$1", team.0)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        sqlx::query!(
            "DELETE FROM password_import_activity WHERE team_id=$1",
            team.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        sqlx::query!("DELETE FROM password_vault_setup WHERE team_id=$1", team.0)
            .execute(&mut *transaction)
            .await
            .map_err(database_error)?;
        sqlx::query!(
            "DELETE FROM password_agent_credential_requests WHERE team_id=$1",
            team.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        sqlx::query!(
            "UPDATE password_team_lifecycle SET purged_at = now() WHERE team_id=$1",
            team.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)
    }
    async fn team_purged(&self, team: TeamId) -> Result<bool, Error> {
        sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM password_team_lifecycle WHERE team_id=$1 AND purged_at IS NOT NULL) AS "purged!""#,
            team.0
        )
        .fetch_one(&self.pool)
        .await
        .map_err(database_error)
    }
    async fn item_cleanup_due(&self) -> Result<Vec<(TeamId, ItemId)>, Error> {
        self.pending_item_cleanup().await
    }

    async fn stage_totp(&self, team: TeamId, item: ItemId, key: TotpKeyId) -> Result<(), Error> {
        sqlx::query!("INSERT INTO password_totp_enrollments(team_id,item_id,key_id,state,cleanup_after) VALUES($1,$2,$3,'pending',now()+interval '180 seconds') ON CONFLICT(team_id,key_id) DO NOTHING",team.0,item.0,key.0).execute(&self.pool).await.map_err(|_|Error::Unavailable)?;
        Ok(())
    }
    async fn activate_totp(
        &self,
        team: TeamId,
        item: ItemId,
        key: TotpKeyId,
        expected_revision: i64,
    ) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        let item_row=sqlx::query!("SELECT revision,deleting FROM password_item_entities WHERE team_id=$1 AND id=$2 AND deleted_at IS NULL FOR UPDATE",team.0,item.0).fetch_optional(&mut *transaction).await.map_err(database_error)?.ok_or(Error::NotFound)?;
        if item_row.deleting {
            return Err(Error::NotFound);
        }
        if item_row.revision != expected_revision {
            return Err(Error::Conflict);
        }

        let enrolled=sqlx::query!("UPDATE password_totp_enrollments SET state='active' WHERE team_id=$1 AND item_id=$2 AND key_id=$3 AND state='pending'",team.0,item.0,key.0).execute(&mut *transaction).await.map_err(database_error)?;
        if enrolled.rows_affected() != 1 {
            return Err(Error::Conflict);
        }
        sqlx::query!("UPDATE password_totp_enrollments SET state='retired',cleanup_after=GREATEST(cleanup_after,now()+interval '180 seconds') WHERE team_id=$1 AND item_id=$2 AND key_id<>$3 AND state<>'retired' AND state='active'",team.0,item.0,key.0).execute(&mut *transaction).await.map_err(database_error)?;
        let selected=sqlx::query!(r#"UPDATE password_item_entities SET totp_key_id=$3,metadata=jsonb_set(metadata,'{hasTotp}','true'::jsonb),revision=revision+1 WHERE team_id=$1 AND id=$2 AND NOT deleting AND deleted_at IS NULL"#,team.0,item.0,key.0).execute(&mut *transaction).await.map_err(database_error)?;
        if selected.rows_affected() != 1 {
            return Err(Error::NotFound);
        }
        // An agent setup's audit commits with its activation, from the identity
        // retained when the enrollment was staged.
        sqlx::query!("INSERT INTO password_activity(team_id,item_id,id,user_id,action,trace_id,agent_user_id,wake_id) SELECT team_id,item_id,key_id,agent_user_id,'agent_totp_setup',$4,agent_user_id,wake_id FROM password_totp_enrollments WHERE team_id=$1 AND item_id=$2 AND key_id=$3 AND agent_user_id IS NOT NULL ON CONFLICT(team_id,item_id,id) DO NOTHING",team.0,item.0,key.0,trace_id()).execute(&mut *transaction).await.map_err(database_error)?;
        transaction.commit().await.map_err(database_error)
    }
    async fn retire_totp(
        &self,
        team: TeamId,
        item: ItemId,
        expected_revision: Option<i64>,
    ) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        let item_row = sqlx::query!(
            "SELECT revision,deleting FROM password_item_entities WHERE team_id=$1 AND id=$2 FOR UPDATE",
            team.0,
            item.0
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?.ok_or(Error::NotFound)?;
        if match expected_revision {
            Some(revision) => item_row.deleting || item_row.revision != revision,
            None => !item_row.deleting,
        } {
            return Err(Error::Conflict);
        }

        sqlx::query!("UPDATE password_totp_enrollments SET state='retired',cleanup_after=GREATEST(cleanup_after,now()+interval '180 seconds') WHERE team_id=$1 AND item_id=$2 AND state<>'retired'",team.0,item.0).execute(&mut *transaction).await.map_err(database_error)?;
        sqlx::query!(r#"UPDATE password_item_entities SET totp_key_id=NULL,metadata=jsonb_set(metadata,'{hasTotp}','false'::jsonb),revision=revision+1 WHERE team_id=$1 AND id=$2"#,team.0,item.0).execute(&mut *transaction).await.map_err(database_error)?;
        transaction.commit().await.map_err(database_error)
    }
    async fn totp_keys(&self, team: TeamId, item: ItemId) -> Result<Vec<TotpKeyId>, Error> {
        let mut transaction = self.bounded_transaction().await?;
        let keys = sqlx::query!(
            "SELECT key_id FROM password_totp_enrollments WHERE team_id=$1 AND item_id=$2",
            team.0,
            item.0
        )
        .fetch_all(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)?;
        Ok(keys.into_iter().map(|key| TotpKeyId(key.key_id)).collect())
    }
    async fn totp_cleanup_due(&self) -> Result<Vec<TotpCleanup>, Error> {
        self.discover_totp_cleanup().await
    }
    async fn totp_cleanup_ready(&self, cleanup: TotpCleanup) -> Result<bool, Error> {
        let mut transaction = self.bounded_transaction().await?;
        sqlx::query!(
            "SELECT id FROM password_item_entities WHERE team_id=$1 AND id=$2 FOR UPDATE",
            cleanup.team_id.0,
            cleanup.item_id.0
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(|_| Error::Unavailable)?;
        // Establish quarantine only after the owning service scope released its vault lease.
        let row=sqlx::query!(r#"UPDATE password_totp_enrollments enrollment SET state='retired',cleanup_after=CASE WHEN enrollment.cleanup_started_at IS NULL THEN now()+interval '180 seconds' ELSE enrollment.cleanup_after END,cleanup_started_at=COALESCE(enrollment.cleanup_started_at,now()) FROM password_item_entities item WHERE item.team_id=enrollment.team_id AND item.id=enrollment.item_id AND enrollment.team_id=$1 AND enrollment.item_id=$2 AND enrollment.key_id=$3 AND (item.totp_key_id IS DISTINCT FROM enrollment.key_id OR item.deleting) RETURNING enrollment.cleanup_after<=now() AS "ready!""#,cleanup.team_id.0,cleanup.item_id.0,cleanup.key_id.0).fetch_optional(&mut *transaction).await.map_err(|_|Error::Unavailable)?;
        sqlx::query!(
            "DELETE FROM password_totp_cleanup_candidates WHERE team_id=$1 AND key_id=$2",
            cleanup.team_id.0,
            cleanup.key_id.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(|_| Error::Unavailable)?;
        Ok(row.is_some_and(|row| row.ready))
    }
    async fn finish_totp_cleanup(&self, cleanup: TotpCleanup) -> Result<(), Error> {
        sqlx::query!(
            "UPDATE password_totp_enrollments SET state='retired',erased_at=now(),cleanup_after=now()+interval '1 hour' WHERE team_id=$1 AND item_id=$2 AND key_id=$3",
            cleanup.team_id.0,
            cleanup.item_id.0,
            cleanup.key_id.0
        )
        .execute(&self.pool)
        .await
        .map_err(|_| Error::Unavailable)?;
        Ok(())
    }

    async fn lock(&self, team: TeamId, _item: ItemId) -> Result<Box<dyn ItemLock>, Error> {
        let admission = self
            .lock_admission
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::Busy)?;
        let mut transaction = self.pool.begin().await.map_err(|_| Error::Unavailable)?;
        let key = format!("passwords/{}", team.0);
        let lock = sqlx::query!(
            "SELECT pg_try_advisory_xact_lock(hashtextextended($1,0)) AS locked",
            key
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| Error::Unavailable)?;
        if lock.locked != Some(true) {
            return Err(Error::Busy);
        }
        Ok(Box::new(PgItemLock {
            _admission: admission,
            _transaction: transaction,
            _span: tracing::info_span!("passwords.lease.hold", team_id = %team.0),
        }))
    }
    #[tracing::instrument(skip_all,err,name="passwords.intent.publish",fields(team_id=%record.metadata.team_id.0,item_id=%record.metadata.id.0,outcome=tracing::field::Empty))]
    async fn stage(
        &self,
        operation: Uuid,
        record: &Record,
        publisher: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        reserve_operation(&mut transaction, operation).await?;
        // Match revocation's team -> member lock order. A publisher must commit
        // before the revocation scan, or observe revoked admission after it.
        let team = sqlx::query_scalar!(
            "SELECT id FROM team WHERE id=$1 FOR KEY SHARE",
            record.metadata.team_id.0
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?;
        let member=sqlx::query_scalar!(r#"SELECT membership.user_id FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$2 AND NOT EXISTS(SELECT 1 FROM password_team_lifecycle closed WHERE closed.team_id=membership.team_id) AND NOT profile."isAgent" FOR KEY SHARE OF membership"#,record.metadata.team_id.0,publisher.as_ref()).fetch_optional(&mut *transaction).await.map_err(database_error)?;
        if team.is_none() || member.is_none() {
            tracing::Span::current().record("outcome", "admission_revoked");
            return Err(Error::NotFound);
        }
        // The id must not name an enrollment or another audit entry of the item,
        // so this update's own audit is never silently dropped; only the same
        // human's replay of their create or update passes.
        let identity_free = sqlx::query_scalar!(
            r#"SELECT NOT EXISTS(SELECT 1 FROM password_totp_enrollments WHERE team_id=$1 AND key_id=$3) AND NOT EXISTS(SELECT 1 FROM password_activity WHERE team_id=$1 AND item_id=$2 AND id=$3 AND NOT (action IN ('create','update') AND user_id=$4 AND agent_user_id IS NULL)) AS "identity_free!""#,
            record.metadata.team_id.0,
            record.metadata.id.0,
            operation,
            publisher.as_ref()
        )
        .fetch_one(&mut *transaction)
        .await
        .map_err(database_error)?;
        if !identity_free {
            tracing::Span::current().record("outcome", "operation_conflict");
            return Err(Error::Conflict);
        }
        publish_intent(&mut transaction, operation, record, None).await?;
        transaction.commit().await.map_err(database_error)?;
        tracing::Span::current().record("outcome", "published");
        Ok(())
    }
    async fn intent_origin(
        &self,
        team: TeamId,
        item: ItemId,
        operation: Uuid,
    ) -> Result<Option<IntentOrigin>, Error> {
        // Bounded like every short repository read-then-decide: 5s/2s, then Busy.
        let mut transaction = self.bounded_transaction().await?;
        let row = sqlx::query!(
            "SELECT agent_user_id,agent_action FROM password_write_intents WHERE operation_id=$1 AND team_id=$2 AND item_id=$3",
            operation,
            team.0,
            item.0
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)?;
        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some(match (row.agent_user_id, row.agent_action) {
            (None, _) => IntentOrigin::Human,
            (Some(agent), Some(action)) => IntentOrigin::Agent {
                agent: macro_user_id::cowlike::CowLike::into_owned(
                    macro_user_id::user_id::MacroUserIdStr::parse_from_str(&agent)
                        .map_err(|_| Error::Unavailable)?,
                ),
                action: serde_json::from_value(serde_json::Value::String(action))
                    .map_err(|_| Error::Unavailable)?,
            },
            (Some(_), None) => return Err(Error::Unavailable),
        }))
    }
    async fn staged(&self, team: TeamId, item: ItemId, operation: Uuid) -> Result<Record, Error> {
        let row=sqlx::query!("SELECT record FROM password_write_intents WHERE operation_id=$1 AND team_id=$2 AND item_id=$3",operation,team.0,item.0).fetch_optional(&self.pool).await.map_err(|_|Error::Unavailable)?.ok_or(Error::NotFound)?;
        serde_json::from_value(row.record).map_err(|_| Error::Unavailable)
    }
    async fn save_reconciled(
        &self,
        record: &Record,
        expected_version: Option<i32>,
        operation: Uuid,
    ) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        save_record(&mut transaction, record, expected_version).await?;
        // The agent audit retained on the intent lands with the metadata it describes.
        sqlx::query!("INSERT INTO password_activity(team_id,item_id,id,user_id,action,trace_id,agent_user_id,wake_id) SELECT team_id,item_id,operation_id,agent_user_id,agent_action,$2,agent_user_id,wake_id FROM password_write_intents WHERE operation_id=$1 AND agent_user_id IS NOT NULL ON CONFLICT(team_id,item_id,id) DO NOTHING",operation,trace_id()).execute(&mut *transaction).await.map_err(database_error)?;
        sqlx::query!(
            "UPDATE password_write_intents SET completed_at=COALESCE(completed_at,now()) WHERE operation_id=$1",
            operation
        )
        .execute(&mut *transaction)
        .await
        .map_err(database_error)?;
        transaction.commit().await.map_err(database_error)
    }
    async fn teams(&self, actor: &Actor) -> Result<Vec<TeamId>, Error> {
        let teams = macro_db_client::team::get::get_user_teams(&self.pool, actor.user_id.as_ref())
            .await
            .map_err(|_| Error::Unavailable)?;
        let ids: Vec<_> = teams.iter().map(|team| team.id).collect();
        let closed = sqlx::query!(
            "SELECT team_id FROM password_team_lifecycle WHERE team_id=ANY($1)",
            &ids
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|_| Error::Unavailable)?;
        let closed: std::collections::HashSet<_> =
            closed.into_iter().map(|row| row.team_id).collect();
        Ok(teams
            .into_iter()
            .filter(|team| !closed.contains(&team.id))
            .map(|team| TeamId(team.id))
            .collect())
    }
    async fn list(&self, actor: &Actor, team: TeamId, search: &str) -> Result<Vec<Record>, Error> {
        let mut transaction = self.bounded_transaction().await?;
        let creators = managed_creators(&mut transaction, actor, team).await?;
        let user_grant = serde_json::json!([{"kind":"user","id":actor.user_id.as_ref()}]);
        let team_grant = serde_json::json!([{"kind":"team","id":team.0.to_string()}]);
        let pattern = format!(
            "%{}%",
            search
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let search = search.trim().to_lowercase();
        let rows = if search.is_empty() {
            // Everything visible, newest first: the primary key's order.
            sqlx::query!(r#"SELECT metadata,user_id,grants,deleting,revision,totp_key_id,credential_use FROM password_item_entities WHERE team_id=$1 AND deleted_at IS NULL AND NOT deleting AND EXISTS(SELECT 1 FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$2 AND NOT profile."isAgent") AND (user_id=ANY($5) OR grants @> $3 OR grants @> $4 OR EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$2 AND team_role IN ('owner','admin'))) ORDER BY id DESC LIMIT 500"#,team.0,actor.user_id.as_ref(),user_grant,team_grant,&creators)
                .fetch_all(&mut *transaction)
                .await
                .map_err(database_error)?
                .into_iter()
                .map(|row| (row.metadata, row.user_id, row.grants, row.deleting, row.revision, row.totp_key_id, row.credential_use))
                .collect::<Vec<_>>()
        } else {
            resemblance_threshold(&mut transaction).await?;
            // Through the team's trigram index on name and URL: those that
            // contain the search first, then those it resembles (a typo, or
            // a longer search around a name), then newest. Never values.
            sqlx::query!(r#"SELECT metadata,user_id,grants,deleting,revision,totp_key_id,credential_use FROM password_item_entities WHERE team_id=$1 AND deleted_at IS NULL AND NOT deleting AND EXISTS(SELECT 1 FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$3 AND NOT profile."isAgent") AND (user_id=ANY($7) OR grants @> $4 OR grants @> $5 OR EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$3 AND team_role IN ('owner','admin'))) AND ((lower(metadata->>'name') || ' ' || lower(COALESCE(metadata->>'url',''))) LIKE lower($2) ESCAPE '\' OR $6 <% (lower(metadata->>'name') || ' ' || lower(COALESCE(metadata->>'url','')))) ORDER BY (lower(metadata->>'name') || ' ' || lower(COALESCE(metadata->>'url',''))) LIKE lower($2) ESCAPE '\' DESC, word_similarity($6, lower(metadata->>'name') || ' ' || lower(COALESCE(metadata->>'url',''))) DESC, similarity($6, lower(metadata->>'name') || ' ' || lower(COALESCE(metadata->>'url',''))) DESC, id DESC LIMIT 500"#,team.0,pattern,actor.user_id.as_ref(),user_grant,team_grant,search,&creators)
                .fetch_all(&mut *transaction)
                .await
                .map_err(database_error)?
                .into_iter()
                .map(|row| (row.metadata, row.user_id, row.grants, row.deleting, row.revision, row.totp_key_id, row.credential_use))
                .collect::<Vec<_>>()
        };
        transaction.commit().await.map_err(database_error)?;
        rows.into_iter()
            .map(
                |(metadata, user_id, grants, deleting, revision, totp_key_id, credential_use)| {
                    decode(
                        metadata,
                        user_id,
                        grants,
                        deleting,
                        revision,
                        totp_key_id,
                        credential_use,
                    )
                },
            )
            .collect()
    }
    async fn page(
        &self,
        actor: &Actor,
        team: TeamId,
        query: &PageQuery,
    ) -> Result<Vec<RankedRecord>, Error> {
        self.list_page(actor, team, query).await
    }
    async fn matching(
        &self,
        actor: &Actor,
        team: TeamId,
        names: &[String],
    ) -> Result<Vec<Record>, Error> {
        let mut transaction = self.bounded_transaction().await?;
        let creators = managed_creators(&mut transaction, actor, team).await?;
        let user_grant = serde_json::json!([{"kind":"user","id":actor.user_id.as_ref()}]);
        let team_grant = serde_json::json!([{"kind":"team","id":team.0.to_string()}]);
        let rows=sqlx::query!(r#"SELECT metadata,user_id,grants,deleting,revision,totp_key_id,credential_use FROM password_item_entities WHERE team_id=$1 AND deleted_at IS NULL AND NOT deleting AND EXISTS(SELECT 1 FROM team_user membership JOIN "User" profile ON profile.id=membership.user_id WHERE membership.team_id=$1 AND membership.user_id=$3 AND NOT profile."isAgent") AND (user_id=ANY($6) OR grants @> $4 OR grants @> $5 OR EXISTS(SELECT 1 FROM team_user WHERE team_id=$1 AND user_id=$3 AND team_role IN ('owner','admin'))) AND lower(metadata->>'name') = ANY($2::text[]) ORDER BY id DESC LIMIT 500"#,team.0,names,actor.user_id.as_ref(),user_grant,team_grant,&creators).fetch_all(&mut *transaction).await.map_err(database_error)?;
        transaction.commit().await.map_err(database_error)?;
        rows.into_iter()
            .map(|row| {
                decode(
                    row.metadata,
                    row.user_id,
                    row.grants,
                    row.deleting,
                    row.revision,
                    row.totp_key_id,
                    row.credential_use,
                )
            })
            .collect()
    }
    async fn favorites(
        &self,
        actor: &Actor,
        team: TeamId,
        items: &[ItemId],
    ) -> Result<Vec<ItemId>, Error> {
        self.list_favorites(actor, team, items).await
    }
    async fn set_favorite(
        &self,
        actor: &Actor,
        team: TeamId,
        item: ItemId,
        favorite: bool,
    ) -> Result<(), Error> {
        self.store_favorite(actor, team, item, favorite).await
    }
    async fn get(&self, team: TeamId, item: ItemId) -> Result<Record, Error> {
        let row=sqlx::query!(r#"SELECT metadata,user_id,grants,(deleting OR deleted_at IS NOT NULL) AS "deleting!",revision,totp_key_id,credential_use FROM password_item_entities WHERE team_id=$1 AND id=$2"#,team.0,item.0).fetch_optional(&self.pool).await.map_err(|_|Error::Unavailable)?.ok_or(Error::NotFound)?;
        decode(
            row.metadata,
            row.user_id,
            row.grants,
            row.deleting,
            row.revision,
            row.totp_key_id,
            row.credential_use,
        )
    }
    async fn save(&self, record: &Record, expected_version: Option<i32>) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        save_record(&mut transaction, record, expected_version).await?;
        transaction.commit().await.map_err(database_error)
    }
    async fn delete(&self, team: TeamId, item: ItemId) -> Result<(), Error> {
        let mut transaction = self.bounded_transaction().await?;
        sqlx::query!(
            "UPDATE password_item_entities SET deleted_at=COALESCE(deleted_at,now()),cleanup_due_at=now()+interval '1 hour' WHERE team_id=$1 AND id=$2",
            team.0,
            item.0
        )
        .execute(&mut *transaction)
        .await
        .map_err(|_| Error::Unavailable)?;
        transaction.commit().await.map_err(database_error)
    }
    #[tracing::instrument(skip_all,err,name="passwords.audit",fields(team_id=%team.0,item_id=%item.0,event_id=%id))]
    async fn audit(
        &self,
        team: TeamId,
        item: ItemId,
        actor: &Actor,
        action: Action,
        id: Uuid,
    ) -> Result<(), Error> {
        let trace_id = tracing::Span::current()
            .context()
            .span()
            .span_context()
            .trace_id()
            .to_string();
        let action = serde_json::to_value(action).map_err(|_| Error::Invalid)?;
        let action = action.as_str().ok_or(Error::Invalid)?;
        sqlx::query!("INSERT INTO password_activity(team_id,item_id,id,user_id,action,trace_id) VALUES($1,$2,$3,$4,$5,$6) ON CONFLICT(team_id,item_id,id) DO NOTHING",team.0,item.0,id,actor.user_id.as_ref(),action,trace_id).execute(&self.pool).await.map_err(|_|Error::Unavailable)?;
        Ok(())
    }
    async fn activity(&self, team: TeamId, item: ItemId) -> Result<Vec<Activity>, Error> {
        let rows=sqlx::query!("SELECT id,user_id,action,occurred_at FROM password_activity WHERE team_id=$1 AND item_id=$2 AND agent_user_id IS NULL ORDER BY id DESC LIMIT 200",team.0,item.0).fetch_all(&self.pool).await.map_err(|_|Error::Unavailable)?;
        rows.into_iter()
            .map(|row| {
                Ok(Activity {
                    id: row.id,
                    item_id: item,
                    user_id: row.user_id,
                    action: serde_json::from_value(serde_json::Value::String(row.action))
                        .map_err(|_| Error::Unavailable)?,
                    occurred_at: row.occurred_at,
                })
            })
            .collect()
    }
    async fn folders(&self, team: TeamId) -> Result<Vec<Folder>, Error> {
        self.list_folders(team).await
    }
    async fn ensure_folder(
        &self,
        team: TeamId,
        id: Uuid,
        name: &str,
        parent_id: Option<Uuid>,
    ) -> Result<Folder, Error> {
        self.ensure_stored_folder(team, id, name, parent_id).await
    }
    async fn audit_import(
        &self,
        team: TeamId,
        import_id: Uuid,
        actor: &Actor,
        format: ImportFormat,
        counts: ImportCounts,
    ) -> Result<(), Error> {
        self.record_import(team, import_id, actor, format, counts)
            .await
    }
    async fn save_folder(&self, folder: &Folder) -> Result<(), Error> {
        self.create_folder(folder).await
    }
    async fn rename_folder(&self, team: TeamId, id: Uuid, name: &str) -> Result<Folder, Error> {
        self.rename_stored_folder(team, id, name).await
    }
    async fn move_folder(
        &self,
        team: TeamId,
        id: Uuid,
        parent: Option<Uuid>,
    ) -> Result<Folder, Error> {
        self.move_stored_folder(team, id, parent).await
    }
    async fn delete_folder(&self, team: TeamId, id: Uuid) -> Result<FolderDeletion, Error> {
        self.delete_folder_tree(team, id).await
    }
}

#[cfg(test)]
mod test;

mod agent;
mod cleanup;
mod credential_request;
mod folders;
mod page;

mod import;

mod favorites;
