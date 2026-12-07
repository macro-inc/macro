//! The `connector_connections` table: the connections a user holds in the
//! connector service, as Macro knows them.
//!
//! The service keeps the grants and is the truth about a connection; this
//! table is Macro's index of them: which app each connection serves, its
//! account label and status (kept current by the service's events), and the
//! user's own toggle and name. A user may hold several connections to one
//! app, one per account, so rows are keyed by the service's connection id.
//!
//! Every query is scoped to one user except [`ConnectorConnectionsRepo::holders`],
//! which serves background syncs. A connection id another user holds is
//! never read or changed through someone else's call.

use chrono::{DateTime, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;

#[cfg(test)]
mod test;

/// How long an applied event's id is kept: well past the service's longest
/// retry, so a late retry is still recognised.
const APPLIED_EVENTS_KEPT_DAYS: i32 = 7;

/// At most this many expired event ids are pruned per event applied, so
/// pruning never becomes a long statement.
const APPLIED_EVENTS_PRUNED_PER_EVENT: i64 = 100;

/// A connection's status at the service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectionStatus {
    /// The grant works, as far as the service knows.
    Active,
    /// The grant stopped working; only the user authorizing again mends it.
    NeedsReauth,
}

impl ConnectionStatus {
    /// The value stored in `connector_connections.status`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::NeedsReauth => "needs_reauth",
        }
    }

    fn parse(stored: &str) -> Result<Self, Report> {
        match stored {
            "active" => Ok(Self::Active),
            "needs_reauth" => Ok(Self::NeedsReauth),
            other => Err(rootcause::report!(
                "unknown connector connection status {other:?}"
            )),
        }
    }
}

/// One stored connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConnectorConnectionRow {
    /// The service's id for it.
    pub(crate) connection_id: String,
    /// The user holding it.
    pub(crate) user: MacroUserIdStr<'static>,
    /// The service's provider, e.g. `linear` or `notion-mcp`.
    pub(crate) provider_id: String,
    /// The connectors catalog's app it serves.
    pub(crate) app_slug: String,
    /// What the service shows for the account: an email, a workspace.
    pub(crate) account_label: String,
    /// Its status at the service.
    pub(crate) status: ConnectionStatus,
    /// Whether the user has it turned on.
    pub(crate) enabled: bool,
    /// The display name.
    pub(crate) name: String,
    /// When the user last connected it (column `created_at`): stored on
    /// insert, and moved only when the user connects it again
    /// ([`OnExisting::TurnOn`]), never by an event. Among one app's rows,
    /// the newest counts.
    pub(crate) connected_at: DateTime<Utc>,
}

/// What storing a connection the user already has does to their toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OnExisting {
    /// The user just connected it again: turn it on.
    TurnOn,
    /// An event restating it: keep the user's toggle as it is.
    KeepToggle,
}

/// One change the service's events make to the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum EventChange {
    /// A connection was made or remade: store it.
    Connected(ConnectorConnectionRow),
    /// A connection's status changed.
    StatusChanged {
        /// The user holding it.
        user: MacroUserIdStr<'static>,
        /// The service's id for it.
        connection_id: String,
        /// Its new status.
        status: ConnectionStatus,
    },
    /// A connection was removed at the service.
    Disconnected {
        /// The user holding it.
        user: MacroUserIdStr<'static>,
        /// The service's id for it.
        connection_id: String,
    },
}

impl EventChange {
    /// The service's id for the connection the event is about.
    fn connection_id(&self) -> &str {
        match self {
            Self::Connected(row) => &row.connection_id,
            Self::StatusChanged { connection_id, .. }
            | Self::Disconnected { connection_id, .. } => connection_id,
        }
    }
}

/// What applying one event did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Applied {
    /// A `Connected` event stored a connection Macro didn't hold yet (no
    /// confirmed flow stored it first).
    Inserted(ConnectorConnectionRow),
    /// The event changed a connection the user already held: as it is now.
    Updated(ConnectorConnectionRow),
    /// A `Disconnected` event removed this connection, as it was;
    /// `app_remains` says whether the user still holds another connection
    /// to its app, read in the same transaction.
    Removed {
        /// The connection as it was.
        row: ConnectorConnectionRow,
        /// Whether another connection to the app remains.
        app_remains: bool,
    },
    /// The event named no connection this user holds: nothing changed.
    Untouched,
    /// The event's id was applied before: nothing changed.
    Repeated,
    /// A later event of the same connection was applied first: this one
    /// changed nothing.
    Superseded,
}

/// `connector_connections` and the applied events beside it.
#[derive(Clone)]
pub(crate) struct ConnectorConnectionsRepo {
    pool: PgPool,
}

impl ConnectorConnectionsRepo {
    /// The table in `pool`.
    pub(crate) fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every connection the user holds, enabled or not, by app then id.
    #[tracing::instrument(skip_all, err)]
    pub(crate) async fn list(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectorConnectionRow>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT connection_id, user_id, provider_id, app_slug, account_label,
                   status, enabled, name, created_at
            FROM connector_connections
            WHERE user_id = $1
            ORDER BY app_slug, connection_id
            "#,
            user.as_ref(),
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Report::new)?;

        rows.into_iter()
            .map(|row| {
                Ok(ConnectorConnectionRow {
                    connection_id: row.connection_id,
                    user: parse_user(&row.user_id)?,
                    provider_id: row.provider_id,
                    app_slug: row.app_slug,
                    account_label: row.account_label,
                    status: ConnectionStatus::parse(&row.status)?,
                    enabled: row.enabled,
                    name: row.name,
                    connected_at: row.created_at,
                })
            })
            .collect()
    }

    /// Every user with an enabled connection under any of `slugs`.
    #[tracing::instrument(skip_all, err)]
    pub(crate) async fn holders(
        &self,
        slugs: &[&str],
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let users = sqlx::query_scalar!(
            r#"
            SELECT DISTINCT user_id
            FROM connector_connections
            WHERE app_slug = ANY($1) AND enabled
            ORDER BY user_id
            "#,
            &slugs,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(Report::new)?;

        // One malformed user id must not hide every other holder.
        Ok(users
            .iter()
            .filter_map(|user| {
                parse_user(user)
                    .inspect_err(
                        |error| tracing::warn!(error = ?error, "skipping a malformed user id"),
                    )
                    .ok()
            })
            .collect())
    }

    /// Store `row`: insert it as given, or update the user's existing row
    /// with that id to the service's provider, app, label and status. The
    /// name the user gave it is kept; `on_existing` says what happens to
    /// their toggle. Returns the row as stored, or `None` when the id is
    /// another user's (nothing changes).
    #[cfg(test)]
    pub(crate) async fn upsert(
        &self,
        row: &ConnectorConnectionRow,
        on_existing: OnExisting,
    ) -> Result<Option<ConnectorConnectionRow>, Report> {
        Ok(self
            .upsert_reporting_insert(row, on_existing)
            .await?
            .map(|(row, _inserted)| row))
    }

    /// [`upsert`](Self::upsert), also saying whether the row was inserted
    /// (rather than updated).
    #[tracing::instrument(skip_all, fields(connection_id = %row.connection_id, app = %row.app_slug), err)]
    pub(crate) async fn upsert_reporting_insert(
        &self,
        row: &ConnectorConnectionRow,
        on_existing: OnExisting,
    ) -> Result<Option<(ConnectorConnectionRow, bool)>, Report> {
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        let stored = upsert_in(&mut transaction, row, on_existing).await?;
        mark_gone_in(&mut transaction, &row.connection_id).await?;
        transaction.commit().await.map_err(Report::new)?;
        Ok(stored)
    }

    /// Turn the user's connections under `slugs` on or off. Returns how
    /// many rows changed.
    #[tracing::instrument(skip_all, err)]
    pub(crate) async fn set_enabled(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        enabled: bool,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE connector_connections
            SET enabled = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2)
            "#,
            user.as_ref(),
            &slugs,
            enabled,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Rename the user's connections under `slugs`. Returns how many rows
    /// changed.
    #[tracing::instrument(skip_all, err)]
    pub(crate) async fn rename(
        &self,
        user: &MacroUserIdStr<'static>,
        slugs: &[&str],
        name: &str,
    ) -> Result<u64, Report> {
        let slugs: Vec<String> = slugs.iter().map(|slug| (*slug).to_owned()).collect();
        let result = sqlx::query!(
            r#"
            UPDATE connector_connections
            SET name = $3, updated_at = NOW()
            WHERE user_id = $1 AND app_slug = ANY($2)
            "#,
            user.as_ref(),
            &slugs,
            name,
        )
        .execute(&self.pool)
        .await
        .map_err(Report::new)?;

        Ok(result.rows_affected())
    }

    /// Delete the user's connection `connection_id`. Returns whether a row
    /// went.
    #[tracing::instrument(skip_all, fields(connection_id = %connection_id), err)]
    pub(crate) async fn delete(
        &self,
        user: &MacroUserIdStr<'static>,
        connection_id: &str,
    ) -> Result<bool, Report> {
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;
        let result = sqlx::query!(
            r#"
            DELETE FROM connector_connections
            WHERE user_id = $1 AND connection_id = $2
            "#,
            user.as_ref(),
            connection_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?;
        mark_gone_in(&mut transaction, connection_id).await?;
        transaction.commit().await.map_err(Report::new)?;

        Ok(result.rows_affected() > 0)
    }

    /// Apply one of the service's events, once: a repeat of an event id
    /// already applied changes nothing, and nor does an event whose
    /// `sequence` is not above the last one applied to its connection. The
    /// change, the id and the sequence commit together, so a failure leaves
    /// the event to be retried. Each call also prunes a few event ids, and
    /// sequences of connections gone for over a week.
    #[tracing::instrument(skip_all, fields(event_id = %event_id, sequence = sequence), err)]
    pub(crate) async fn apply_event(
        &self,
        event_id: &str,
        sequence: u64,
        change: &EventChange,
    ) -> Result<Applied, Report> {
        let sequence = i64::try_from(sequence).map_err(Report::new)?;
        let mut transaction = self.pool.begin().await.map_err(Report::new)?;

        let first = sqlx::query!(
            r#"
            INSERT INTO connector_events_applied (event_id)
            VALUES ($1)
            ON CONFLICT (event_id) DO NOTHING
            "#,
            event_id,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?
        .rows_affected()
            > 0;
        if !first {
            return Ok(Applied::Repeated);
        }

        // Takes the connection's sequence row lock, so concurrent events of
        // one connection apply in turn, each against the last one's
        // sequence.
        let newest = sqlx::query!(
            r#"
            INSERT INTO connector_event_sequences (connection_id, last_sequence)
            VALUES ($1, $2)
            ON CONFLICT (connection_id) DO UPDATE
            SET last_sequence = EXCLUDED.last_sequence,
                applied_at = NOW()
            WHERE connector_event_sequences.last_sequence < EXCLUDED.last_sequence
            "#,
            change.connection_id(),
            sequence,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?
        .rows_affected()
            > 0;
        if !newest {
            transaction.commit().await.map_err(Report::new)?;
            return Ok(Applied::Superseded);
        }

        let applied = match change {
            EventChange::Connected(row) => {
                match upsert_in(&mut transaction, row, OnExisting::KeepToggle).await? {
                    Some((row, true)) => Applied::Inserted(row),
                    Some((row, false)) => Applied::Updated(row),
                    None => Applied::Untouched,
                }
            }
            EventChange::StatusChanged {
                user,
                connection_id,
                status,
            } => {
                let updated = sqlx::query!(
                    r#"
                    UPDATE connector_connections
                    SET status = $3, updated_at = NOW()
                    WHERE user_id = $1 AND connection_id = $2
                    RETURNING connection_id, user_id, provider_id, app_slug,
                              account_label, status, enabled, name, created_at
                    "#,
                    user.as_ref(),
                    connection_id,
                    status.as_str(),
                )
                .fetch_optional(&mut *transaction)
                .await
                .map_err(Report::new)?;
                match updated {
                    Some(row) => Applied::Updated(stored_row(
                        row.connection_id,
                        &row.user_id,
                        row.provider_id,
                        row.app_slug,
                        row.account_label,
                        &row.status,
                        row.enabled,
                        row.name,
                        row.created_at,
                    )?),
                    None => Applied::Untouched,
                }
            }
            EventChange::Disconnected {
                user,
                connection_id,
            } => {
                let deleted = sqlx::query!(
                    r#"
                    DELETE FROM connector_connections
                    WHERE user_id = $1 AND connection_id = $2
                    RETURNING connection_id, user_id, provider_id, app_slug,
                              account_label, status, enabled, name, created_at
                    "#,
                    user.as_ref(),
                    connection_id,
                )
                .fetch_optional(&mut *transaction)
                .await
                .map_err(Report::new)?;
                match deleted {
                    None => Applied::Untouched,
                    Some(row) => {
                        let row = stored_row(
                            row.connection_id,
                            &row.user_id,
                            row.provider_id,
                            row.app_slug,
                            row.account_label,
                            &row.status,
                            row.enabled,
                            row.name,
                            row.created_at,
                        )?;
                        // Read before the commit, so the removal and what
                        // it leaves are one answer: a retry is `Repeated`
                        // and could never ask again.
                        let slugs: Vec<String> =
                            connectors_core::models::ConnectorId::parse(&row.app_slug)
                                .map(|app| {
                                    connectors_core::catalog::slugs_of(&app)
                                        .into_iter()
                                        .map(str::to_owned)
                                        .collect()
                                })
                                .unwrap_or_else(|_| vec![row.app_slug.clone()]);
                        let app_remains = sqlx::query_scalar!(
                            r#"
                            SELECT EXISTS (
                                SELECT 1 FROM connector_connections
                                WHERE user_id = $1 AND app_slug = ANY($2)
                            ) AS "remains!"
                            "#,
                            user.as_ref(),
                            &slugs,
                        )
                        .fetch_one(&mut *transaction)
                        .await
                        .map_err(Report::new)?;
                        Applied::Removed { row, app_remains }
                    }
                }
            }
        };
        mark_gone_in(&mut transaction, change.connection_id()).await?;

        sqlx::query!(
            r#"
            DELETE FROM connector_events_applied
            WHERE event_id IN (
                SELECT event_id
                FROM connector_events_applied
                WHERE applied_at < NOW() - make_interval(days => $1)
                ORDER BY applied_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            "#,
            APPLIED_EVENTS_KEPT_DAYS,
            APPLIED_EVENTS_PRUNED_PER_EVENT,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?;

        // A live connection keeps its sequence (its `gone_at` is NULL): an
        // event of it is refused however late it comes. Reads only rows of
        // gone connections, through the partial `gone_at` index.
        sqlx::query!(
            r#"
            DELETE FROM connector_event_sequences
            WHERE connection_id IN (
                SELECT connection_id
                FROM connector_event_sequences
                WHERE gone_at < NOW() - make_interval(days => $1)
                ORDER BY gone_at
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            "#,
            APPLIED_EVENTS_KEPT_DAYS,
            APPLIED_EVENTS_PRUNED_PER_EVENT,
        )
        .execute(&mut *transaction)
        .await
        .map_err(Report::new)?;

        transaction.commit().await.map_err(Report::new)?;
        Ok(applied)
    }
}

/// Record on `connection_id`'s sequence row, if it has one, whether its
/// connection is gone: `gone_at` set when it first goes missing, cleared
/// when it is back. Writes only when that flips. Every writer that adds or
/// removes a connection calls it in its own transaction, so the prune in
/// [`ConnectorConnectionsRepo::apply_event`] reads `gone_at` alone.
async fn mark_gone_in(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    connection_id: &str,
) -> Result<(), Report> {
    sqlx::query!(
        r#"
        UPDATE connector_event_sequences sequences
        SET gone_at = CASE WHEN present.live THEN NULL ELSE NOW() END
        FROM (
            SELECT EXISTS (
                SELECT 1 FROM connector_connections
                WHERE connection_id = $1
            ) AS live
        ) present
        WHERE sequences.connection_id = $1
          AND (sequences.gone_at IS NOT NULL) = present.live
        "#,
        connection_id,
    )
    .execute(&mut **transaction)
    .await
    .map_err(Report::new)?;
    Ok(())
}

/// [`ConnectorConnectionsRepo::upsert`] inside `transaction`.
async fn upsert_in(
    transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    row: &ConnectorConnectionRow,
    on_existing: OnExisting,
) -> Result<Option<(ConnectorConnectionRow, bool)>, Report> {
    let turn_on = on_existing == OnExisting::TurnOn;
    let stored = sqlx::query!(
        r#"
        INSERT INTO connector_connections
            (connection_id, user_id, provider_id, app_slug, account_label,
             status, enabled, name, created_at)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $10)
        ON CONFLICT (connection_id) DO UPDATE
        SET provider_id = EXCLUDED.provider_id,
            app_slug = EXCLUDED.app_slug,
            account_label = EXCLUDED.account_label,
            status = EXCLUDED.status,
            enabled = connector_connections.enabled OR $9,
            created_at = CASE WHEN $9 THEN EXCLUDED.created_at
                              ELSE connector_connections.created_at END,
            updated_at = NOW()
        WHERE connector_connections.user_id = EXCLUDED.user_id
        RETURNING connection_id, user_id, provider_id, app_slug, account_label,
                  status, enabled, name, created_at, (xmax = 0) AS "inserted!"
        "#,
        row.connection_id,
        row.user.as_ref(),
        row.provider_id,
        row.app_slug,
        row.account_label,
        row.status.as_str(),
        row.enabled,
        row.name,
        turn_on,
        row.connected_at,
    )
    .fetch_optional(&mut **transaction)
    .await
    .map_err(Report::new)?;

    // `xmax = 0` holds for a row this statement inserted, not one it
    // updated on conflict.
    stored
        .map(|row| {
            stored_row(
                row.connection_id,
                &row.user_id,
                row.provider_id,
                row.app_slug,
                row.account_label,
                &row.status,
                row.enabled,
                row.name,
                row.created_at,
            )
            .map(|stored| (stored, row.inserted))
        })
        .transpose()
}

#[expect(
    clippy::too_many_arguments,
    reason = "one argument per column of a row sqlx returns as its own anonymous struct"
)]
fn stored_row(
    connection_id: String,
    user_id: &str,
    provider_id: String,
    app_slug: String,
    account_label: String,
    status: &str,
    enabled: bool,
    name: String,
    connected_at: DateTime<Utc>,
) -> Result<ConnectorConnectionRow, Report> {
    Ok(ConnectorConnectionRow {
        connection_id,
        user: parse_user(user_id)?,
        provider_id,
        app_slug,
        account_label,
        status: ConnectionStatus::parse(status)?,
        enabled,
        name,
        connected_at,
    })
}

fn parse_user(user: &str) -> Result<MacroUserIdStr<'static>, Report> {
    MacroUserIdStr::parse_from_str(user)
        .map(CowLike::into_owned)
        .map_err(|error| rootcause::report!("stored user id is malformed: {error}"))
}
