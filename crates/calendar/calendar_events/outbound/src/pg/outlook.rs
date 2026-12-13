//! Outlook calendar leases are fenced by both mailbox custody and grant generation.
mod automatic_decline;
use super::*;
use calendar_events_core::models::{ProviderCalendarTarget, SYSTEM_CALENDAR_SYNC_INTERVAL};
use calendar_events_core::outlook::*;
use calendar_events_core::ports::{CalendarProviderError, CalendarProviderErrorKind};

/// How soon a calendar's next round starts after one finishes.
const OUTLOOK_ROUND_INTERVAL: chrono::Duration = chrono::Duration::seconds(120);

pub(super) async fn fence_binding(
    tx: &mut Transaction<'_, Postgres>,
    binding: CalendarGrantBinding,
) -> Result<(), Report> {
    let row=sqlx::query!(r#"SELECT l.id FROM email_links l JOIN email_link_microsoft_scopes s ON s.link_id=l.id AND s.grant_generation=l.grant_generation
        WHERE l.id=$1 AND l.provider='OUTLOOK' AND l.is_sync_active AND l.sync_generation=$2 AND l.grant_generation=$3
        AND s.calendar_disabled_at IS NULL AND s.granted_scopes @> ARRAY['Calendars.ReadWrite']::text[] FOR UPDATE OF l,s"#,
        binding.link_id,binding.sync_generation,binding.grant_generation).fetch_optional(&mut **tx).await.map_err(report)?;
    if row.is_none() {
        return Err(rootcause::report!(
            "Microsoft calendar binding is no longer active"
        ));
    }
    Ok(())
}

impl CalendarProjectionOutbox for PgCalendarRepository {
    async fn claim_projections(
        &self,
        lease_id: Uuid,
        limit: u16,
    ) -> Result<Vec<CalendarProjectionLease>, Report> {
        let rows=sqlx::query!(r#"WITH candidate AS(SELECT event_id FROM calendar_projection_outbox WHERE next_run_at<=now() AND(lease_until IS NULL OR lease_until<now())
            ORDER BY next_run_at LIMIT $2 FOR UPDATE SKIP LOCKED)
            UPDATE calendar_projection_outbox o SET lease_id=$1,lease_until=now()+interval '2 minutes' FROM candidate c WHERE o.event_id=c.event_id
            RETURNING o.event_id,o.owner_id,o.link_id,o.change_kind,o.revision,o.team_ooo_changed"#,lease_id,i64::from(limit)).fetch_all(&self.pool).await.map_err(report)?;
        rows.into_iter()
            .map(|r| {
                use calendar_events_core::events::{CalendarEventMetadata, CalendarTopicEvent};
                let metadata = CalendarEventMetadata {
                    event_id: r.event_id,
                    owner_id: r.owner_id,
                };
                let event = match r.change_kind.as_str() {
                    "created" => CalendarTopicEvent::Created(metadata),
                    "updated" => CalendarTopicEvent::Updated(metadata),
                    "deleted" => CalendarTopicEvent::Deleted(metadata),
                    _ => return Err(rootcause::report!("invalid calendar journal change")),
                };
                Ok(CalendarProjectionLease {
                    event_id: r.event_id,
                    revision: r.revision,
                    lease_id,
                    link_id: r.link_id,
                    team_ooo_changed: r.team_ooo_changed,
                    event,
                })
            })
            .collect()
    }
    async fn complete_projection(&self, lease: &CalendarProjectionLease) -> Result<(), Report> {
        let mut tx = self.pool.begin().await.map_err(report)?;
        sqlx::query!("DELETE FROM calendar_projection_outbox WHERE event_id=$1 AND lease_id=$2 AND revision=$3",lease.event_id,lease.lease_id,lease.revision).execute(&mut *tx).await.map_err(report)?;
        sqlx::query!("UPDATE calendar_projection_outbox SET lease_id=NULL,lease_until=NULL WHERE event_id=$1 AND lease_id=$2",lease.event_id,lease.lease_id).execute(&mut *tx).await.map_err(report)?;
        tx.commit().await.map_err(report)
    }
}

pub(super) async fn fence(
    tx: &mut Transaction<'_, Postgres>,
    lease: &OutlookCalendarLease,
) -> Result<(), Report> {
    fence_binding(tx, lease.binding).await?;
    let row=sqlx::query!(r#"SELECT w.id FROM calendar_outlook_work w JOIN calendar_accounts a ON a.id=w.account_id
        WHERE w.id=$1 AND w.lease_id=$2 AND w.lease_until>now() AND w.sync_generation=$3 AND w.grant_generation=$4 AND a.email_link_id=$5
        AND a.id=$6 AND a.sync_status NOT IN ('disabled','reauth_required') FOR UPDATE OF w"#,
        lease.id,lease.lease_id,lease.binding.sync_generation,lease.binding.grant_generation,lease.binding.link_id,lease.account_id).fetch_optional(&mut **tx).await.map_err(report)?;
    if row.is_none() {
        return Err(rootcause::report!(
            "Microsoft calendar lease is no longer active"
        ));
    }
    Ok(())
}

async fn retire_sources(
    tx: &mut Transaction<'_, Postgres>,
    log: &mut ChangeLogBatch,
    calendar_id: Uuid,
    observed: &[String],
) -> Result<(), Report> {
    let ids=sqlx::query_scalar!(r#"WITH removed AS(DELETE FROM calendar_event_sources WHERE source_kind='outlook' AND calendar_id=$1 AND NOT(provider_event_id=ANY($2::text[])) RETURNING event_id)
        SELECT DISTINCT event_id AS "event_id!" FROM removed"#,calendar_id,observed).fetch_all(&mut **tx).await.map_err(report)?;
    for id in ids {
        restore_best_source_or_delete(tx, log, id).await?;
    }
    Ok(())
}

impl OutlookCalendarRepository for PgCalendarRepository {
    async fn checkpoint_outlook_calendar(
        &self,
        lease: &OutlookCalendarLease,
        progress: OutlookCalendarProgress,
    ) -> Result<OutlookCheckpoint, Report> {
        let target = lease
            .target
            .as_ref()
            .ok_or_else(|| rootcause::report!("calendar checkpoint requires an event stream"))?;
        let mut tx = self.pool.begin().await.map_err(report)?;
        let mut log = ChangeLogBatch::default();
        fence(&mut tx, lease).await?;
        let state = sqlx::query!(
            r#"SELECT w.scan_id,w.full_scan,w.page_loaded,w.page_cursor,w.next_page,w.terminal_cursor,
                      w.pending_ids,w.visited_pages,c.last_sync_error_kind,c.consecutive_sync_failures
               FROM calendar_outlook_work w JOIN calendars c ON c.id=w.calendar_id
               WHERE w.id=$1"#,
            lease.id
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(report)?;
        // A full scan can take hours. Clear a retry as soon as its step
        // succeeds, in the same transaction as the progress it made.
        let retry = state.last_sync_error_kind.as_deref() == Some("transient");
        let cleared_sync_error =
            retry && state.consecutive_sync_failures >= CALENDAR_SYNC_FAILURE_BADGE_THRESHOLD;
        // Until the step's next claim: none inside a round.
        let mut wait = chrono::Duration::zero();
        let mut checkpoint = OutlookCheckpoint::Step { cleared_sync_error };
        match progress {
            OutlookCalendarProgress::Reset => reset_cursor(&mut tx, lease.id).await?,
            OutlookCalendarProgress::Page(page) => {
                if state.page_loaded || !state.pending_ids.is_empty() {
                    return Err(rootcause::report!(
                        "calendar page still has unacknowledged work"
                    ));
                }
                if page.next.as_ref().is_some_and(|next| {
                    state.visited_pages.contains(next) || state.page_cursor.as_ref() == Some(next)
                }) {
                    return Err(rootcause::report!("Microsoft calendar pagination loop"));
                }
                let removed = sqlx::query!(
                    r#"SELECT DISTINCT requested.id AS "requested!",m.master_id AS "master_id?"
                    FROM unnest($2::text[]) requested(id) LEFT JOIN calendar_outlook_members m
                    ON m.work_id=$1 AND(m.provider_id=requested.id OR m.master_id=requested.id)"#,
                    lease.id,
                    &page.removed
                )
                .fetch_all(&mut *tx)
                .await
                .map_err(report)?;
                if !state.full_scan && removed.iter().any(|m| m.master_id.is_none()) {
                    // A tombstone without an observed occurrence/master binding
                    // cannot safely identify what to retire. Reconcile the view.
                    reset_cursor(&mut tx, lease.id).await?;
                } else {
                    let mut pending = if lease.near_window {
                        nearest_first(&page.members, chrono::Utc::now())
                    } else {
                        vec![]
                    };
                    let (ids, masters): (Vec<_>, Vec<_>) = page
                        .members
                        .into_iter()
                        .map(|member| (member.provider_id, member.master_id))
                        .collect::<std::collections::BTreeMap<_, _>>()
                        .into_iter()
                        .unzip();
                    sqlx::query!(r#"INSERT INTO calendar_outlook_members(work_id,provider_id,master_id,scan_id)
                        SELECT $1,rows.id,rows.master,$4 FROM unnest($2::text[],$3::text[]) rows(id,master)
                        ON CONFLICT(work_id,provider_id) DO UPDATE SET master_id=EXCLUDED.master_id,scan_id=EXCLUDED.scan_id"#,
                        lease.id,&ids,&masters,state.scan_id).execute(&mut *tx).await.map_err(report)?;
                    sqlx::query!("DELETE FROM calendar_outlook_members WHERE work_id=$1 AND(provider_id=ANY($2::text[]) OR master_id=ANY($2::text[]))",lease.id,&page.removed).execute(&mut *tx).await.map_err(report)?;
                    // A full scan reads every listed event anyway. A delta
                    // round lists only changes, so it also reads the events
                    // an older reader skipped, once per reader revision. One
                    // with a stored copy was read, so it is stamped instead
                    // and later pages do not check it again.
                    let skipped_before = if state.full_scan {
                        vec![]
                    } else {
                        sqlx::query_scalar!(
                            r#"WITH unchecked AS(SELECT m.provider_id,m.master_id,EXISTS(SELECT 1 FROM calendar_event_sources s
                                WHERE s.source_kind='outlook' AND s.account_id=$3 AND s.calendar_id=$4 AND s.provider_event_id=m.master_id) AS stored
                                FROM calendar_outlook_members m WHERE m.work_id=$1 AND(m.reader_revision IS NULL OR m.reader_revision<$2)),
                            stamped AS(UPDATE calendar_outlook_members m SET reader_revision=$2 FROM unchecked u
                                WHERE m.work_id=$1 AND m.provider_id=u.provider_id AND u.stored)
                            SELECT DISTINCT master_id AS "master_id!" FROM unchecked WHERE NOT stored"#,
                            lease.id,
                            lease.reader_revision,
                            lease.account_id,
                            target.calendar_id
                        )
                        .fetch_all(&mut *tx)
                        .await
                        .map_err(report)?
                    };
                    let ordered: std::collections::BTreeSet<_> = pending.iter().cloned().collect();
                    pending.extend(
                        masters
                            .into_iter()
                            .chain(removed.into_iter().filter_map(|r| r.master_id))
                            .chain(skipped_before)
                            .collect::<std::collections::BTreeSet<_>>()
                            .into_iter()
                            .filter(|id| !ordered.contains(id)),
                    );
                    sqlx::query!(r#"UPDATE calendar_outlook_work SET page_loaded=true,pending_ids=$2,next_page=$3,terminal_cursor=$4,
                        visited_pages=array_append(visited_pages,COALESCE(page_cursor,'initial')) WHERE id=$1"#,lease.id,&pending,page.next,page.delta).execute(&mut *tx).await.map_err(report)?;
                }
            }
            OutlookCalendarProgress::Event { id, exists } => {
                acknowledge_event(&state.pending_ids, state.page_loaded, &id)?;
                if exists {
                    stamp_reader(&mut tx, lease, &id).await?;
                } else {
                    retire_provider_event(&mut tx, &mut log, target.calendar_id, &id).await?;
                    sqlx::query!(
                        "DELETE FROM calendar_outlook_members WHERE work_id=$1 AND master_id=$2",
                        lease.id,
                        &id
                    )
                    .execute(&mut *tx)
                    .await
                    .map_err(report)?;
                }
                remove_pending(&mut tx, lease.id, &id).await?;
            }
            OutlookCalendarProgress::Unreadable { id } => {
                acknowledge_event(&state.pending_ids, state.page_loaded, &id)?;
                stamp_reader(&mut tx, lease, &id).await?;
                retire_provider_event(&mut tx, &mut log, target.calendar_id, &id).await?;
                remove_pending(&mut tx, lease.id, &id).await?;
            }
            OutlookCalendarProgress::Finish => {
                if !state.pending_ids.is_empty() || !state.page_loaded {
                    return Err(rootcause::report!(
                        "calendar round still has unacknowledged work"
                    ));
                }
                if let Some(next) = state.next_page {
                    sqlx::query!("UPDATE calendar_outlook_work SET page_cursor=$2,next_page=NULL,page_loaded=false WHERE id=$1",lease.id,next).execute(&mut *tx).await.map_err(report)?;
                } else if lease.near_window {
                    // This month and next are imported. The whole window is
                    // listed next in a scan of its own, so an event deleted
                    // since its near-window read is retired at the end. The
                    // calendar stays unsynced, and its account syncing, until
                    // that scan finishes.
                    sqlx::query!("UPDATE calendar_outlook_work SET page_cursor=NULL,next_page=NULL,terminal_cursor=NULL,page_loaded=false,visited_pages='{}',scan_id=$2,whole_window_scan_id=$2 WHERE id=$1",
                        lease.id,Uuid::now_v7()).execute(&mut *tx).await.map_err(report)?;
                    checkpoint = OutlookCheckpoint::NearWindowImported { cleared_sync_error };
                } else {
                    if lease.is_primary && state.terminal_cursor.is_none() {
                        return Err(rootcause::report!(
                            "primary calendar round is missing its terminal delta cursor"
                        ));
                    }
                    if state.full_scan {
                        let observed=sqlx::query_scalar!("SELECT DISTINCT master_id FROM calendar_outlook_members WHERE work_id=$1 AND scan_id=$2",lease.id,state.scan_id).fetch_all(&mut *tx).await.map_err(report)?;
                        retire_sources(&mut tx, &mut log, target.calendar_id, &observed).await?;
                        sqlx::query!(
                            "DELETE FROM calendar_outlook_members WHERE work_id=$1 AND scan_id<>$2",
                            lease.id,
                            state.scan_id
                        )
                        .execute(&mut *tx)
                        .await
                        .map_err(report)?;
                    }
                    sqlx::query!(r#"UPDATE calendar_outlook_work SET cursor=$2,page_cursor=$2,terminal_cursor=NULL,page_loaded=false,full_scan=$3,scan_id=gen_random_uuid(),visited_pages='{}'
                        WHERE id=$1"#,lease.id,if lease.is_primary{state.terminal_cursor}else{None},!lease.is_primary).execute(&mut *tx).await.map_err(report)?;
                    let cleared_sync_error =
                        visible_calendar_sync_error_tx(&mut tx, target.calendar_id)
                            .await?
                            .is_some();
                    if cleared_sync_error {
                        log.record(
                            lease.binding.link_id,
                            CalendarChangeOp::UpsertCalendar(target.calendar_id),
                        );
                    }
                    let first_sync = sqlx::query_scalar!(
                        r#"SELECT synced_at IS NULL AS "first_sync!" FROM calendars WHERE id=$1"#,
                        target.calendar_id
                    )
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(report)?;
                    let previously_verified = source_access::snapshot_is_verified(
                        &mut tx,
                        lease.account_id,
                        target.calendar_id,
                        source_access::OUTLOOK_SNAPSHOT_NORMALIZATION_VERSION,
                    )
                    .await?;
                    let stale_role = holds_stale_role(&mut tx, target.calendar_id).await?;
                    sqlx::query!(r#"UPDATE calendars SET synced_at=now(),last_sync_error=NULL,last_sync_error_at=NULL,last_sync_error_kind=NULL,consecutive_sync_failures=0,
                        last_sync_http_status=NULL,last_sync_graph_error_code=NULL,
                        materialized_starts_at=$2,materialized_ends_at=$3,materialized_start_date=$4,materialized_end_date=$5 WHERE id=$1"#,
                        target.calendar_id,target.range.starts_at,target.range.ends_at,target.range.start_date,target.range.end_date).execute(&mut *tx).await.map_err(report)?;
                    // The update above withdrew the certificate (the
                    // database trigger). As on Google, a full scan earns it
                    // and a delta round keeps one the calendar had, but never
                    // while an event the scan listed is missing because Macro
                    // could not read it: Google fails such a calendar's sync,
                    // and team availability would read the gap as free time.
                    if (previously_verified || state.full_scan)
                        && !has_unreadable_events(
                            &mut tx,
                            lease.id,
                            lease.account_id,
                            target.calendar_id,
                        )
                        .await?
                    {
                        source_access::verify_calendar_snapshot(
                            &mut tx,
                            lease.account_id,
                            target.calendar_id,
                            source_access::OUTLOOK_SNAPSHOT_NORMALIZATION_VERSION,
                        )
                        .await?;
                    }
                    if stale_role {
                        reset_cursor(&mut tx, lease.id).await?;
                    }
                    sqlx::query!(r#"UPDATE calendar_accounts a SET sync_status=CASE WHEN EXISTS(SELECT 1 FROM calendars c WHERE c.account_id=a.id AND NOT c.is_deleted AND c.synced_at IS NULL) THEN 'syncing' ELSE 'ready' END,
                        last_synced_at=now(),last_sync_error=NULL WHERE a.id=$1"#,lease.account_id).execute(&mut *tx).await.map_err(report)?;
                    wait = if lease.system_calendar {
                        SYSTEM_CALENDAR_SYNC_INTERVAL
                    } else {
                        OUTLOOK_ROUND_INTERVAL
                    };
                    checkpoint = OutlookCheckpoint::RoundFinished {
                        first_sync,
                        cleared_sync_error,
                    };
                }
            }
        }
        if retry && !matches!(checkpoint, OutlookCheckpoint::RoundFinished { .. }) {
            sqlx::query!(
                r#"UPDATE calendars SET last_sync_error=NULL,last_sync_error_at=NULL,
                   last_sync_error_kind=NULL,consecutive_sync_failures=0,
                   last_sync_http_status=NULL,last_sync_graph_error_code=NULL
                   WHERE id=$1 AND last_sync_error_kind='transient'"#,
                target.calendar_id
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?;
            if cleared_sync_error {
                log.record(
                    lease.binding.link_id,
                    CalendarChangeOp::UpsertCalendar(target.calendar_id),
                );
            }
        }
        sqlx::query!("UPDATE calendar_outlook_work SET lease_id=NULL,lease_until=NULL,next_run_at=now()+make_interval(secs=>$2),last_error=NULL,attempts=0 WHERE id=$1",lease.id,wait.num_seconds() as f64).execute(&mut *tx).await.map_err(report)?;
        log.commit(tx).await?;
        Ok(checkpoint)
    }
    async fn claim_outlook_calendar(
        &self,
        lease_id: Uuid,
        range: OccurrenceRange,
        reader_revision: i16,
    ) -> Result<Option<OutlookCalendarLease>, Report> {
        let mut tx = self.pool.begin().await.map_err(report)?;
        let mut log = ChangeLogBatch::default();
        // Capability discovery is idempotent. Mail and authentication own the
        // grants; calendar consumes only their non-secret current projection.
        let disabled=sqlx::query!(r#"SELECT a.email_link_id FROM calendar_accounts a JOIN email_links l ON l.id=a.email_link_id
            WHERE a.provider='outlook' AND a.sync_status<>'disabled' AND NOT EXISTS(
                SELECT 1 FROM email_link_microsoft_scopes s WHERE s.link_id=l.id AND s.grant_generation=l.grant_generation AND l.is_sync_active
                    AND s.calendar_disabled_at IS NULL AND s.granted_scopes @> ARRAY['Calendars.ReadWrite']::text[])
            FOR UPDATE OF l SKIP LOCKED"#).fetch_all(&mut *tx).await.map_err(report)?;
        for row in disabled {
            disable_calendar_capability_tx(&mut tx, &mut log, row.email_link_id).await?;
        }
        sqlx::query!(r#"INSERT INTO calendar_accounts(id,owner_id,email_link_id,provider,provider_account_id)
            SELECT gen_random_uuid(),l.macro_id,l.id,'outlook',l.email_address::text FROM email_links l
            JOIN email_link_microsoft_scopes s ON s.link_id=l.id AND s.grant_generation=l.grant_generation
            WHERE l.provider='OUTLOOK' AND l.is_sync_active AND s.calendar_disabled_at IS NULL AND s.granted_scopes @> ARRAY['Calendars.ReadWrite']::text[]
              AND NOT EXISTS(SELECT 1 FROM calendar_accounts x WHERE x.email_link_id=l.id AND x.owner_id=l.macro_id AND x.sync_status<>'disabled')
            ON CONFLICT(email_link_id) DO UPDATE SET owner_id=EXCLUDED.owner_id,
                sync_status=CASE WHEN calendar_accounts.sync_status='disabled' THEN 'pending' ELSE calendar_accounts.sync_status END
            WHERE calendar_accounts.owner_id<>EXCLUDED.owner_id OR calendar_accounts.sync_status='disabled'"#).execute(&mut *tx).await.map_err(report)?;
        sqlx::query!(r#"INSERT INTO calendar_outlook_work(id,account_id,sync_generation,grant_generation,starts_at,ends_at)
            SELECT gen_random_uuid(),a.id,l.sync_generation,l.grant_generation,$1,$2 FROM calendar_accounts a JOIN email_links l ON l.id=a.email_link_id
            WHERE a.provider='outlook' AND a.sync_status<>'disabled' AND l.is_sync_active
              AND NOT EXISTS(SELECT 1 FROM calendar_outlook_work x WHERE x.account_id=a.id AND x.calendar_id IS NULL)
            ON CONFLICT(account_id) WHERE calendar_id IS NULL DO NOTHING"#,range.starts_at,range.ends_at).execute(&mut *tx).await.map_err(report)?;
        // Maintenance runs on every claim, so it must cost index probes while
        // nothing needs it. A generation differs when it sorts either below or
        // above the link's, and each side is a range of
        // calendar_outlook_work_account_generation.
        // A replacement grant is the only automatic exit from reauthorization.
        sqlx::query!(r#"UPDATE calendar_accounts a SET sync_status='pending',last_sync_error=NULL
            FROM email_links l WHERE l.id=a.email_link_id AND a.provider='outlook' AND a.sync_status='reauth_required'
            AND l.is_sync_active AND(EXISTS(SELECT 1 FROM calendar_outlook_work w WHERE w.account_id=a.id
                AND(w.account_id,w.sync_generation,w.grant_generation)<(a.id,l.sync_generation,l.grant_generation))
              OR EXISTS(SELECT 1 FROM calendar_outlook_work w WHERE w.account_id=a.id
                AND(w.account_id,w.sync_generation,w.grant_generation)>(a.id,l.sync_generation,l.grant_generation)))"#)
            .execute(&mut *tx).await.map_err(report)?;
        // Replacement credentials invalidate every old lease and cursor. Sliding
        // windows only advance on month boundaries, never on each poll. The
        // final predicate repeats the ranges for rows changed under a concurrent
        // claim.
        sqlx::query!(r#"UPDATE calendar_outlook_work w SET sync_generation=l.sync_generation,grant_generation=l.grant_generation,
            cursor=NULL,page_cursor=NULL,next_page=NULL,terminal_cursor=NULL,pending_ids='{}',visited_pages='{}',scan_id=gen_random_uuid(),full_scan=true,page_loaded=false,starts_at=$1,ends_at=$2,lease_id=NULL,lease_until=NULL,next_run_at=now(),attempts=0
            FROM calendar_accounts a JOIN email_links l ON l.id=a.email_link_id CROSS JOIN LATERAL(
                SELECT x.id FROM calendar_outlook_work x WHERE x.account_id=a.id
                    AND(x.account_id,x.sync_generation,x.grant_generation,x.ends_at)<(a.id,l.sync_generation,l.grant_generation,$2)
                UNION ALL SELECT x.id FROM calendar_outlook_work x WHERE x.account_id=a.id
                    AND(x.account_id,x.sync_generation,x.grant_generation)>(a.id,l.sync_generation,l.grant_generation)) stale
            WHERE w.id=stale.id AND a.id=w.account_id AND l.is_sync_active AND a.provider='outlook' AND a.sync_status<>'disabled'
            AND(w.sync_generation<>l.sync_generation OR w.grant_generation<>l.grant_generation OR w.ends_at<$2)"#,range.starts_at,range.ends_at).execute(&mut *tx).await.map_err(report)?;
        // Work of unclaimable accounts stays due, so the claim takes each
        // claimable account's first due row from calendar_outlook_work_account_due
        // instead of walking the global due order past them. An account with a
        // live lease gives no second row, so concurrent loops hold at most one
        // of each mailbox's Graph slots, as Google's one job per account does.
        // Two claims racing for an account both pick its first due row, which
        // SKIP LOCKED and the re-checked lease give to one of them.
        let row=sqlx::query!(r#"WITH candidate AS(SELECT w.id FROM(SELECT due.id,due.next_run_at,due.calendar_id FROM calendar_accounts a JOIN email_links l ON l.id=a.email_link_id
            JOIN email_link_microsoft_scopes s ON s.link_id=l.id AND s.grant_generation=l.grant_generation
            CROSS JOIN LATERAL(SELECT x.id,x.next_run_at,x.calendar_id FROM calendar_outlook_work x LEFT JOIN calendars c ON c.id=x.calendar_id
                WHERE x.account_id=a.id AND x.next_run_at<=now() AND(x.lease_until IS NULL OR x.lease_until<now()) AND(x.calendar_id IS NULL OR NOT c.is_deleted)
                ORDER BY x.next_run_at,x.calendar_id NULLS FIRST LIMIT 1) due
            WHERE l.is_sync_active AND a.provider='outlook' AND a.sync_status NOT IN ('disabled','reauth_required') AND s.calendar_disabled_at IS NULL AND s.granted_scopes @> ARRAY['Calendars.ReadWrite']::text[]
              AND NOT EXISTS(SELECT 1 FROM calendar_outlook_work y WHERE y.account_id=a.id AND y.lease_until>=now())
            ORDER BY due.next_run_at,due.calendar_id NULLS FIRST) due JOIN calendar_outlook_work w ON w.id=due.id
            WHERE w.next_run_at<=now() AND(w.lease_until IS NULL OR w.lease_until<now())
            ORDER BY due.next_run_at,due.calendar_id NULLS FIRST LIMIT 1 FOR UPDATE OF w SKIP LOCKED)
            UPDATE calendar_outlook_work w SET lease_id=$1,lease_until=now()+interval '3 minutes'
            FROM candidate,calendar_accounts a,email_links l WHERE w.id=candidate.id AND a.id=w.account_id AND l.id=a.email_link_id
            RETURNING w.id,w.account_id,w.calendar_id,w.sync_generation,w.grant_generation,w.cursor,w.starts_at,w.ends_at,w.pending_ids,w.page_loaded,w.page_cursor,
                w.full_scan AND w.whole_window_scan_id IS DISTINCT FROM w.scan_id AS "near_window_pending!",a.owner_id,l.id AS link_id,l.email_address::text AS "email_address!",l.fusionauth_user_id"#,lease_id).fetch_optional(&mut *tx).await.map_err(report)?;
        let Some(row) = row else {
            log.commit(tx).await?;
            return Ok(None);
        };
        let binding = CalendarGrantBinding {
            link_id: row.link_id,
            sync_generation: row.sync_generation,
            grant_generation: row.grant_generation,
        };
        let token_identity = CalendarLinkTokenIdentity {
            binding: Some(binding),
            fusionauth_user_id: row.fusionauth_user_id,
            email_address: row.email_address,
            provider: CalendarProvider::Outlook,
        };
        let (target, is_primary, near_window, system, size) = if let Some(id) = row.calendar_id {
            let c = sqlx::query!(
                r#"SELECT c.provider_calendar_id,c.access_role,c.is_primary,c.system_calendar,
                          c.synced_at IS NULL AS "unsynced!",w.view_page_size
                   FROM calendars c JOIN calendar_outlook_work w ON w.calendar_id=c.id
                   WHERE c.id=$1 AND w.id=$2"#,
                id,
                row.id
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(report)?;
            (
                Some(ProviderCalendarTarget {
                    binding: Some(binding),
                    provider: CalendarProvider::Outlook,
                    owner_id: row.owner_id.clone(),
                    email_link_id: row.link_id,
                    account_id: row.account_id,
                    calendar_id: id,
                    provider_calendar_id: c.provider_calendar_id,
                    is_read_only: !matches!(c.access_role.as_deref(), Some("writer" | "owner")),
                    observed_access_role: c.access_role,
                    range: OccurrenceRange {
                        starts_at: row.starts_at,
                        ends_at: row.ends_at,
                        start_date: row.starts_at.date_naive(),
                        end_date: row.ends_at.date_naive(),
                    },
                }),
                c.is_primary,
                // A first import lists this month and next before the whole
                // window: a calendar never synced, in a scan from scratch
                // that has not listed them yet.
                c.unsynced && row.near_window_pending,
                c.system_calendar,
                c.view_page_size,
            )
        } else {
            (None, false, false, false, 1000)
        };
        // Writes only when the status changes: every claim runs it, and eight
        // loops claim several times a second.
        sqlx::query!("UPDATE calendar_accounts SET sync_status='syncing' WHERE id=$1 AND sync_status<>'syncing' AND(last_synced_at IS NULL OR sync_status='reauth_required')",row.account_id).execute(&mut *tx).await.map_err(report)?;
        log.commit(tx).await?;
        Ok(Some(OutlookCalendarLease {
            id: row.id,
            lease_id,
            binding,
            account_id: row.account_id,
            owner_id: row.owner_id,
            token_identity,
            target,
            is_primary,
            cursor: row.cursor,
            pending_ids: row.pending_ids,
            page_loaded: row.page_loaded,
            page_cursor: row.page_cursor,
            view_page_size: size,
            near_window,
            reader_revision,
            system_calendar: system,
        }))
    }
    async fn renew_outlook_calendar(&self, lease: &OutlookCalendarLease) -> Result<(), Report> {
        let mut tx = self.pool.begin().await.map_err(report)?;
        fence(&mut tx, lease).await?;
        sqlx::query!(
            "UPDATE calendar_outlook_work SET lease_until=now()+interval '3 minutes' WHERE id=$1",
            lease.id
        )
        .execute(&mut *tx)
        .await
        .map_err(report)?;
        tx.commit().await.map_err(report)
    }
    async fn commit_outlook_calendars(
        &self,
        lease: &OutlookCalendarLease,
        calendars: Vec<OutlookCalendar>,
    ) -> Result<OutlookCalendarsChange, Report> {
        if lease.target.is_some() {
            return Err(rootcause::report!(
                "calendar discovery requires an account lease"
            ));
        }
        let mut tx = self.pool.begin().await.map_err(report)?;
        let mut log = ChangeLogBatch::default();
        fence(&mut tx, lease).await?;
        let mut observed = vec![];
        let mut change = OutlookCalendarsChange::default();
        let range = OccurrenceRange::maintenance_horizon(Utc::now());
        for calendar in calendars {
            observed.push(calendar.calendar.provider_calendar_id.clone());
            let system_calendar = calendar.is_system(&lease.token_identity.email_address);
            let web_subscription = calendar.is_web_subscription();
            let upserted = upsert_calendar_tx(
                &mut tx,
                &mut log,
                lease.binding.link_id,
                lease.account_id,
                calendar.calendar,
                Some(CalendarProvider::Outlook),
            )
            .await?;
            let c = upserted.row;
            let calendar_changed = upserted.team_ooo_changed;
            change.team_ooo_changed |= calendar_changed;
            // Which meetings a calendar can add changes what its viewers can
            // do, but no out-of-office row.
            let providers_changed = sqlx::query!(
                "UPDATE calendars SET online_meeting_providers=$2 WHERE id=$1 AND online_meeting_providers IS DISTINCT FROM $2",
                c.id,
                &calendar.online_meeting_providers
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?
            .rows_affected()
                > 0;
            // Calendar caches refetch a calendar only when the log names it.
            if providers_changed {
                log.record(
                    lease.binding.link_id,
                    CalendarChangeOp::UpsertCalendar(c.id),
                );
            }
            change.changed |= calendar_changed || providers_changed;
            // Only the sync's schedule and sync health read it, so no viewer
            // refreshes.
            sqlx::query!(
                "UPDATE calendars SET system_calendar=$2 WHERE id=$1 AND system_calendar<>$2",
                c.id,
                system_calendar
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?;
            // Viewers show it as a subscription, and their calendar caches
            // refetch a calendar only when the log names it.
            let subscription_changed = sqlx::query!(
                "UPDATE calendars SET web_subscription=$2 WHERE id=$1 AND web_subscription<>$2",
                c.id,
                web_subscription
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?
            .rows_affected()
                > 0;
            if subscription_changed {
                log.record(
                    lease.binding.link_id,
                    CalendarChangeOp::UpsertCalendar(c.id),
                );
            }
            change.changed |= subscription_changed;
            sqlx::query!(r#"INSERT INTO calendar_outlook_work(id,account_id,calendar_id,sync_generation,grant_generation,starts_at,ends_at)
                VALUES($1,$2,$3,$4,$5,$6,$7) ON CONFLICT(account_id,calendar_id) WHERE calendar_id IS NOT NULL DO NOTHING"#,
                Uuid::now_v7(),lease.account_id,c.id,lease.binding.sync_generation,lease.binding.grant_generation,range.starts_at,range.ends_at).execute(&mut *tx).await.map_err(report)?;
            if upserted.role_changed || upserted.needs_verification {
                rescan_for_verification(&mut tx, lease.account_id, c.id, upserted.role_changed)
                    .await?;
            }
        }
        // A removed calendar's sources go, so its coverage and certificate go
        // with them, as Google's do, and its scan starts over: one listed again
        // later is a first import, not a resumed delta missing those events.
        let removed=sqlx::query!(r#"UPDATE calendars SET is_deleted=true,synced_at=NULL,materialized_starts_at=NULL,materialized_ends_at=NULL,materialized_start_date=NULL,materialized_end_date=NULL
            WHERE account_id=$1 AND NOT(provider_calendar_id=ANY($2::text[])) AND NOT is_deleted RETURNING id"#,lease.account_id,&observed).fetch_all(&mut *tx).await.map_err(report)?;
        change.changed |= !removed.is_empty();
        for c in removed {
            tracing::info!(
                account_id = %lease.account_id,
                calendar_id = %c.id,
                "an Outlook calendar left its mailbox"
            );
            log.record(
                lease.binding.link_id,
                CalendarChangeOp::DeleteCalendar(c.id),
            );
            retire_sources(&mut tx, &mut log, c.id, &[]).await?;
            rescan_for_verification(&mut tx, lease.account_id, c.id, true).await?;
        }
        sqlx::query!("UPDATE calendar_outlook_work SET lease_id=NULL,lease_until=NULL,next_run_at=now()+interval '5 minutes',attempts=0,last_error=NULL WHERE id=$1",lease.id).execute(&mut *tx).await.map_err(report)?;
        if observed.is_empty() {
            sqlx::query!("UPDATE calendar_accounts SET sync_status='ready',last_synced_at=now(),last_sync_error=NULL WHERE id=$1",lease.account_id).execute(&mut *tx).await.map_err(report)?;
        }
        log.commit(tx).await?;
        Ok(change)
    }
    #[tracing::instrument(
        name = "calendar.outlook_sync_failure",
        skip_all,
        fields(
            work_id = %lease.id,
            calendar_id = lease.target.as_ref().map(|target| tracing::field::display(target.calendar_id)),
            error_kind = ?error.kind(),
            http.response.status_code = error.http_status().map(i64::from),
            graph.error_code = error.graph_error_code(),
            attempts = tracing::field::Empty,
            timeout = error.is_timeout(),
            retry_view_page_size = tracing::field::Empty,
        ),
    )]
    async fn fail_outlook_calendar(
        &self,
        lease: &OutlookCalendarLease,
        error: &CalendarProviderError,
    ) -> Result<bool, Report> {
        let kind = error.kind();
        let message = match kind {
            CalendarProviderErrorKind::ReauthRequired => "Reconnect Microsoft calendar",
            CalendarProviderErrorKind::Permanent => "Microsoft could not synchronize this calendar",
            _ => "Microsoft calendar synchronization will retry",
        };
        let mut tx = self.pool.begin().await.map_err(report)?;
        let mut log = ChangeLogBatch::default();
        // An old worker must not alter the replacement grant's health.
        if fence(&mut tx, lease).await.is_err() {
            return Ok(false);
        }
        let attempts = sqlx::query_scalar!(
            r#"UPDATE calendar_outlook_work SET lease_id=NULL,lease_until=NULL,last_error=$2,attempts=attempts+1,
               next_run_at=now()+make_interval(secs=>LEAST(900,30*power(2,LEAST(attempts,5)))::int)
               WHERE id=$1 RETURNING attempts"#,
            lease.id,
            message
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(report)?;
        tracing::Span::current().record("attempts", i64::from(attempts));
        if let Some(size) = lease.retry_view_page_size(error) {
            // A continuation belongs to the original request. Restart this
            // view under a fresh membership scan, keeping the near/whole
            // phase. Only a completed whole scan may retire absent events.
            let scan_id = Uuid::now_v7();
            sqlx::query!(
                r#"UPDATE calendar_outlook_work SET view_page_size=$2,scan_id=$3,
                   whole_window_scan_id=$4,page_cursor=NULL,visited_pages='{}',
                   next_page=NULL,terminal_cursor=NULL
                   WHERE id=$1"#,
                lease.id,
                size,
                scan_id,
                (!lease.near_window).then_some(scan_id),
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?;
            tracing::Span::current().record("retry_view_page_size", i64::from(size));
        }
        let mut badge_changed = false;
        if let Some(target) = &lease.target {
            let shown_before = visible_calendar_sync_error_tx(&mut tx, target.calendar_id).await?;
            let failures = sqlx::query_scalar!(
                r#"UPDATE calendars SET last_sync_error=$2,last_sync_error_kind=$3,last_sync_error_at=now(),
                   consecutive_sync_failures=consecutive_sync_failures+1,
                   last_sync_http_status=$4,last_sync_graph_error_code=$5
                   WHERE id=$1 RETURNING consecutive_sync_failures"#,
                target.calendar_id,
                message,
                super::sync_health::stored_sync_failure(kind.into()),
                error.http_status().map(i16::try_from).transpose().map_err(report)?,
                error.graph_error_code(),
            )
            .fetch_optional(&mut *tx)
            .await
            .map_err(report)?;
            badge_changed = failures.is_some_and(|failures| {
                failure_changes_sync_error_badge(shown_before.as_deref(), failures, message)
            });
            if badge_changed {
                log.record(
                    lease.binding.link_id,
                    CalendarChangeOp::UpsertCalendar(target.calendar_id),
                );
            }
        }
        if kind != CalendarProviderErrorKind::Transient {
            sqlx::query!(
                "UPDATE calendar_accounts SET sync_status=$2,last_sync_error=$3 WHERE id=$1",
                lease.account_id,
                if kind == CalendarProviderErrorKind::ReauthRequired {
                    "reauth_required"
                } else {
                    "error"
                },
                message
            )
            .execute(&mut *tx)
            .await
            .map_err(report)?;
        }
        log.commit(tx).await?;
        Ok(badge_changed)
    }
    async fn defer_outlook_calendar(
        &self,
        lease: &OutlookCalendarLease,
        delay: std::time::Duration,
    ) -> Result<(), Report> {
        let mut tx = self.pool.begin().await.map_err(report)?;
        if fence(&mut tx, lease).await.is_err() {
            return Ok(());
        }
        sqlx::query!(
            "UPDATE calendar_outlook_work SET lease_id=NULL,lease_until=NULL,next_run_at=now()+make_interval(secs=>$2) WHERE id=$1",
            lease.id,
            delay.as_secs_f64()
        )
        .execute(&mut *tx)
        .await
        .map_err(report)?;
        tx.commit().await.map_err(report)
    }
    async fn outlook_queue_depth(&self) -> Result<OutlookQueueDepth, Report> {
        // The rows a claim could take now, ignoring only the one-per-account
        // rule: those wait behind their account's lease, not for a loop.
        let depth = sqlx::query!(
            r#"SELECT count(*) AS "due_items!",
                floor(extract(epoch FROM now()-min(x.next_run_at)))::bigint AS oldest_due_seconds
            FROM calendar_accounts a JOIN email_links l ON l.id=a.email_link_id
            JOIN email_link_microsoft_scopes s ON s.link_id=l.id AND s.grant_generation=l.grant_generation
            JOIN calendar_outlook_work x ON x.account_id=a.id LEFT JOIN calendars c ON c.id=x.calendar_id
            WHERE l.is_sync_active AND a.provider='outlook' AND a.sync_status NOT IN ('disabled','reauth_required') AND s.calendar_disabled_at IS NULL AND s.granted_scopes @> ARRAY['Calendars.ReadWrite']::text[]
              AND x.next_run_at<=now() AND(x.lease_until IS NULL OR x.lease_until<now()) AND(x.calendar_id IS NULL OR NOT c.is_deleted)"#
        )
        .fetch_one(&self.pool)
        .await
        .map_err(report)?;
        Ok(OutlookQueueDepth {
            due_items: depth.due_items,
            oldest_due_seconds: depth.oldest_due_seconds,
        })
    }
}

#[cfg(test)]
impl PgCalendarRepository {
    /// Whole-snapshot fixture helper; production uses staged checkpoints.
    pub(crate) async fn commit_outlook_calendar(
        &self,
        lease: &OutlookCalendarLease,
        observed: Option<Vec<String>>,
        cursor: Option<String>,
    ) -> Result<(), Report> {
        let target = lease
            .target
            .as_ref()
            .ok_or_else(|| rootcause::report!("event synchronization requires a calendar"))?;
        let mut tx = self.pool.begin().await.map_err(report)?;
        let mut log = ChangeLogBatch::default();
        fence(&mut tx, lease).await?;
        if let Some(observed) = observed {
            retire_sources(&mut tx, &mut log, target.calendar_id, &observed).await?;
        }
        sqlx::query!("UPDATE calendar_outlook_work SET cursor=$2,lease_id=NULL,lease_until=NULL,next_run_at=now()+interval '2 minutes',last_error=NULL,attempts=0 WHERE id=$1",lease.id,cursor).execute(&mut *tx).await.map_err(report)?;
        sqlx::query!(r#"UPDATE calendars SET synced_at=now(),last_sync_error=NULL,last_sync_error_at=NULL,last_sync_error_kind=NULL,consecutive_sync_failures=0,
                        last_sync_http_status=NULL,last_sync_graph_error_code=NULL,
            materialized_starts_at=$2,materialized_ends_at=$3,materialized_start_date=$4,materialized_end_date=$5 WHERE id=$1"#,
            target.calendar_id,target.range.starts_at,target.range.ends_at,target.range.start_date,target.range.end_date).execute(&mut *tx).await.map_err(report)?;
        sqlx::query!(r#"UPDATE calendar_accounts a SET sync_status=CASE WHEN EXISTS(SELECT 1 FROM calendars c WHERE c.account_id=a.id AND NOT c.is_deleted AND c.synced_at IS NULL) THEN 'syncing' ELSE 'ready' END,
            last_synced_at=now(),last_sync_error=NULL WHERE a.id=$1"#,lease.account_id).execute(&mut *tx).await.map_err(report)?;
        log.commit(tx).await
    }
}

fn acknowledge_event(pending_ids: &[String], page_loaded: bool, id: &str) -> Result<(), Report> {
    if pending_ids.first().map(String::as_str) != Some(id) || !page_loaded {
        return Err(rootcause::report!(
            "calendar event acknowledgment does not match pending work"
        ));
    }
    Ok(())
}

async fn retire_provider_event(
    tx: &mut Transaction<'_, Postgres>,
    log: &mut ChangeLogBatch,
    calendar_id: Uuid,
    id: &str,
) -> Result<(), Report> {
    let ids=sqlx::query_scalar!("DELETE FROM calendar_event_sources WHERE source_kind='outlook' AND calendar_id=$1 AND provider_event_id=$2 RETURNING event_id",calendar_id,id).fetch_all(&mut **tx).await.map_err(report)?;
    for id in ids {
        restore_best_source_or_delete(tx, log, id).await?;
    }
    Ok(())
}

async fn stamp_reader(
    tx: &mut Transaction<'_, Postgres>,
    lease: &OutlookCalendarLease,
    id: &str,
) -> Result<(), Report> {
    sqlx::query!(
        "UPDATE calendar_outlook_members SET reader_revision=$3 WHERE work_id=$1 AND master_id=$2 AND reader_revision IS DISTINCT FROM $3",
        lease.id,
        id,
        lease.reader_revision
    )
    .execute(&mut **tx)
    .await
    .map_err(report)?;
    Ok(())
}

async fn remove_pending(
    tx: &mut Transaction<'_, Postgres>,
    work_id: Uuid,
    id: &str,
) -> Result<(), Report> {
    sqlx::query!(
        "UPDATE calendar_outlook_work SET pending_ids=array_remove(pending_ids,$2) WHERE id=$1",
        work_id,
        id
    )
    .execute(&mut **tx)
    .await
    .map_err(report)?;
    Ok(())
}

/// Whether an event the calendar's listing holds has no stored copy, which
/// after its read means Macro could not read it
/// (`OutlookCalendarProgress::Unreadable`): gone events leave the listing.
async fn has_unreadable_events(
    tx: &mut Transaction<'_, Postgres>,
    work_id: Uuid,
    account_id: Uuid,
    calendar_id: Uuid,
) -> Result<bool, Report> {
    // The read costs one probe of the source key per listed event: about
    // 40 ms for 20,000 events. `OFFSET 0` keeps the probe a per-event
    // subplan, since the planner underestimates one calendar's sources and,
    // given an anti join, compares every member with every source instead.
    // The timeout lasts for the rest of the transaction, whose other
    // statements each touch one calendar's rows at most.
    sqlx::query!("SET LOCAL statement_timeout = '60s'")
        .execute(&mut **tx)
        .await
        .map_err(report)?;
    sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM (SELECT DISTINCT m.master_id FROM calendar_outlook_members m WHERE m.work_id=$1) listed
            WHERE NOT EXISTS(SELECT 1 FROM calendar_event_sources s
                WHERE s.account_id=$2 AND s.calendar_id=$3 AND s.provider_event_id=listed.master_id AND s.source_kind='outlook' OFFSET 0)) AS "unreadable!""#,
        work_id,
        account_id,
        calendar_id
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(report)
}

/// Whether a copy written since the calendar's last committed sync holds a
/// role other than the calendar's, as an edit's echo does when it observed
/// the role before a change. Discovery finds such a copy only until a round
/// moves `synced_at` past it, so the round that would hide it schedules the
/// full scan that verifies it instead. A copy stored under no role is left
/// out: reading it again cannot verify it.
async fn holds_stale_role(
    tx: &mut Transaction<'_, Postgres>,
    calendar_id: Uuid,
) -> Result<bool, Report> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS(SELECT 1 FROM calendar_event_sources source JOIN calendars calendar ON calendar.id=source.calendar_id
            WHERE source.calendar_id=$1 AND source.provider_access_role<>calendar.access_role
              AND source.last_seen_at>=COALESCE(calendar.synced_at,'-infinity')) AS "stale!""#,
        calendar_id
    )
    .fetch_one(&mut **tx)
    .await
    .map_err(report)
}

/// Schedules the full scan that certifies a calendar for team reads: every
/// event read again under the calendar's current role. `restart` (a role
/// change, whose earlier reads carry the old role, or the calendar's removal)
/// discards a scan in progress. Otherwise a scan already in progress
/// certifies the calendar when it finishes, and a calendar holding an event
/// Macro cannot read gets none, since no scan would certify it and its
/// discovery would start one every few minutes.
async fn rescan_for_verification(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
    calendar_id: Uuid,
    restart: bool,
) -> Result<(), Report> {
    let work = sqlx::query!(
        "SELECT id,full_scan FROM calendar_outlook_work WHERE account_id=$1 AND calendar_id=$2",
        account_id,
        calendar_id
    )
    .fetch_optional(&mut **tx)
    .await
    .map_err(report)?;
    let Some(work) = work else {
        return Ok(());
    };

    let rescan = restart
        || (!work.full_scan
            && !has_unreadable_events(tx, work.id, account_id, calendar_id).await?);
    if rescan {
        reset_cursor(tx, work.id).await?;
    }
    Ok(())
}

async fn reset_cursor(tx: &mut Transaction<'_, Postgres>, id: Uuid) -> Result<(), Report> {
    sqlx::query!("UPDATE calendar_outlook_work SET cursor=NULL,page_cursor=NULL,next_page=NULL,terminal_cursor=NULL,pending_ids='{}',visited_pages='{}',page_loaded=false,full_scan=true,scan_id=gen_random_uuid() WHERE id=$1",id).execute(&mut **tx).await.map_err(report)?;
    Ok(())
}
