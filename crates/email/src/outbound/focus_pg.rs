//! Postgres storage for Focus classifications and the thread reads behind them.

use std::{collections::HashMap, str::FromStr};

use chrono::{DateTime, Duration, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    domain::focus::{
        CalendarPart, FOCUS_RULE_VERSION, FocusAnswers, FocusCategory, FocusCheck, FocusDates,
        FocusInbox, FocusInboxOwner, FocusInboxProgress, FocusMail, FocusMessage, FocusRecord,
        FocusStore, ImportanceTrend, OwnerRecipients, PagedThread, RECENT_CONTACT_DAYS, SentNote,
        StaleCursor, StalePage, StalePhase, StaleQuery, StaleThread, StoredClassification,
        ThreadFocus, change_subject_pattern, importance_at,
    },
    outbound::invitation_pg,
};

/// Most recent messages read per thread.
const THREAD_MESSAGES: i64 = 200;
/// The thread's newest messages of any kind read for those `THREAD_MESSAGES`,
/// before drafts and trash are left out: a long run of drafts can't make the
/// read walk the whole thread.
const THREAD_READ_LIMIT: i64 = 1_000;
/// Characters of each message body read.
const BODY_CHARS: i32 = 6_000;
/// The owner's sent messages read when judging the relationship.
const SENT_NOTES: i64 = 100;
/// Characters of each sent message read.
const SENT_NOTE_CHARS: i32 = 2_000;
/// How many messages may name a sender as a recipient before `stale_threads`
/// stops looking them up one message at a time and reads the owner's recent
/// sent mail once instead: a mailing list is on every message through it.
const ADDRESSED_PROBE_LIMIT: i64 = 200;
/// The messages, of any kind and in no order, `stale_threads` reads of one
/// thread to rule it out. A thread with more is judged from its latest message
/// as the service reads it, and its senders, instead.
const THREAD_PROBE_LIMIT: i64 = 100;
/// The senders of a thread with more than `THREAD_PROBE_LIMIT` messages that
/// `stale_threads` reads one by one; a thread with more is looked up from the
/// owner's recent recipients instead.
const OVERFLOW_SENDERS: i64 = 200;
/// Sender-index lookups one stale page may spend on threads with more than
/// `OVERFLOW_SENDERS` senders past its first, one per thread and recent
/// recipient; the page ends before a thread it can't afford.
const WIDE_PROBES: i64 = 20_000;
/// How long a check holds without new mail, before up to as long again of
/// jitter: the senders' history can change the decision with no new mail.
const CHECK_LASTS: Duration = Duration::days(7);
/// The messages read per sender when the owner writes to them.
const RECHECK_SENDER_MESSAGES: i64 = 500;

/// The phase as the stale read's SQL numbers it.
fn phase_number(phase: StalePhase) -> i16 {
    match phase {
        StalePhase::Received => 0,
        StalePhase::Sent => 1,
        StalePhase::Signal => 2,
    }
}

/// Focus storage on the Macro database.
#[derive(Clone)]
pub struct FocusPgRepository(pub PgPool);

impl FocusPgRepository {
    async fn messages(&self, thread_id: Uuid) -> Result<Vec<FocusMessage>, Report> {
        let mut tx = self.0.begin().await?;
        // Its cost grows with the thread's newest messages and their labels.
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        // Planned for this thread: a plan cached while an inbox had few labels
        // can go on reading a label's messages after an import adds many.
        sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *tx)
            .await?;
        let rows = sqlx::query!(
            r#"
            SELECT
                m.id,
                COALESCE(m.internal_date_ts, m.created_at) AS "at!",
                m.is_sent,
                m.has_attachments,
                m.subject,
                m.snippet,
                LEFT(m.body_text, $2) AS body,
                c.email_address AS "from_email?",
                COALESCE(m.from_name, c.name) AS from_name,
                COALESCE((
                    SELECT array_agg(rc.email_address ORDER BY rc.email_address)
                    FROM email_message_recipients r
                    JOIN email_contacts rc ON rc.id = r.contact_id
                    WHERE r.message_id = m.id AND r.recipient_type = 'TO'
                ), '{}') AS "to_emails!",
                COALESCE((
                    SELECT array_agg(rc.email_address ORDER BY rc.email_address)
                    FROM email_message_recipients r
                    JOIN email_contacts rc ON rc.id = r.contact_id
                    WHERE r.message_id = m.id AND r.recipient_type = 'CC'
                ), '{}') AS "cc_emails!",
                EXISTS (
                    SELECT 1
                    FROM jsonb_array_elements(
                        CASE WHEN jsonb_typeof(m.headers_jsonb) = 'array'
                             THEN m.headers_jsonb ELSE '[]'::jsonb END
                    ) h
                    WHERE LOWER(h->>'name') IN (
                            'list-unsubscribe', 'list-id', 'feedback-id', 'x-sg-eid',
                            'x-ses-outgoing', 'x-mailgun-tag', 'x-campaign'
                        )
                       OR (LOWER(h->>'name') = 'precedence'
                           AND LOWER(h->>'value') IN ('bulk', 'list', 'junk'))
                ) AS "bulk!",
                EXISTS (
                    SELECT 1 FROM email_message_calendar_invites i
                    WHERE i.message_id = m.id
                ) OR EXISTS (
                    SELECT 1 FROM email_attachments a
                    WHERE a.message_id = m.id
                      AND (a.filename ILIKE '%.ics'
                           OR a.mime_type IN ('text/calendar', 'application/ics'))
                ) AS "has_calendar!",
                (
                    SELECT h->>'value'
                    FROM jsonb_array_elements(
                        CASE WHEN jsonb_typeof(m.headers_jsonb) = 'array'
                             THEN m.headers_jsonb ELSE '[]'::jsonb END
                    ) h
                    WHERE LOWER(h->>'name') = 'date'
                    LIMIT 1
                ) AS date_header
            FROM (
                SELECT m.id, m.internal_date_ts, m.created_at, m.is_sent, m.is_draft,
                       m.has_attachments, m.subject, m.snippet, m.body_text,
                       m.from_contact_id, m.from_name, m.headers_jsonb
                FROM email_messages m
                WHERE m.thread_id = $1
                -- The id breaks a tie across the cutoff as the outer order
                -- does: a tie is read whole, and is at most the thread.
                ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
                LIMIT $4
            ) m
            LEFT JOIN email_contacts c ON c.id = m.from_contact_id
            WHERE NOT m.is_draft
              -- The inbox's trash labels are read once, and each message is
              -- looked up by both columns of the label key, one message at a
              -- time: a subquery here is never turned into a join, so no plan
              -- reads every message with a trash label.
              AND (
                  SELECT true FROM email_message_labels ml
                  WHERE ml.message_id = m.id
                    AND ml.label_id = ANY(ARRAY(
                        SELECT l.id FROM email_labels l
                        WHERE l.link_id = (SELECT t.link_id FROM email_threads t WHERE t.id = $1)
                          AND l.name = 'TRASH'
                    ))
                  LIMIT 1
              ) IS NULL
            ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
            LIMIT $3
            "#,
            thread_id,
            BODY_CHARS,
            THREAD_MESSAGES,
            THREAD_READ_LIMIT,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let with_calendar = rows
            .iter()
            .filter(|row| row.has_calendar)
            .map(|row| row.id)
            .collect::<Vec<_>>();
        let invites = if with_calendar.is_empty() {
            HashMap::new()
        } else {
            invitation_pg::load(&self.0, &with_calendar).await?
        };
        let mut messages = rows
            .into_iter()
            .map(|row| {
                // A calendar file or snapshot nothing could read still is one.
                let calendar_part = row.has_calendar.then(|| {
                    invites
                        .get(&row.id)
                        .and_then(|invites| CalendarPart::from_saved(invites, row.at))
                        .unwrap_or(CalendarPart::Unparsed)
                });
                FocusMessage {
                    id: row.id,
                    at: row.at,
                    is_sent: row.is_sent,
                    from_email: row.from_email,
                    from_name: row.from_name,
                    to: row.to_emails,
                    cc: row.cc_emails,
                    subject: row.subject,
                    has_attachments: row.has_attachments,
                    bulk: row.bulk,
                    calendar_part,
                    body: row.body,
                    snippet: row.snippet,
                    date_header: row.date_header,
                }
            })
            .collect::<Vec<_>>();
        messages.reverse();
        Ok(messages)
    }

    async fn sent_notes(
        &self,
        link_id: Uuid,
        recipients: &[String],
    ) -> Result<Vec<SentNote>, Report> {
        if recipients.is_empty() {
            return Ok(Vec::new());
        }
        // Pick the newest messages first and read bodies only for those: a
        // close correspondent can have thousands of messages.
        let rows = sqlx::query!(
            r#"
            SELECT newest.recipient AS "recipient!",
                   COALESCE(newest.internal_date_ts, m.created_at) AS "at!",
                   LEFT(m.body_text, $3) AS body
            FROM (
                SELECT LOWER(rc.email_address) AS recipient, m.id, m.internal_date_ts
                FROM email_contacts rc
                JOIN email_message_recipients r ON r.contact_id = rc.id
                JOIN email_messages m ON m.id = r.message_id
                WHERE rc.link_id = $1
                  AND LOWER(rc.email_address) = ANY($2)
                  AND m.is_sent
                  AND NOT m.is_draft
                ORDER BY m.internal_date_ts DESC NULLS LAST
                LIMIT $4
            ) newest
            JOIN email_messages m ON m.id = newest.id
            ORDER BY newest.internal_date_ts DESC NULLS LAST
            "#,
            link_id,
            recipients,
            SENT_NOTE_CHARS,
            SENT_NOTES,
        )
        .fetch_all(&self.0)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| SentNote {
                recipient: row.recipient,
                at: row.at,
                body: row.body,
            })
            .collect())
    }
}

impl FocusStore for FocusPgRepository {
    #[tracing::instrument(skip(self), err)]
    async fn thread_inbox(&self, thread_id: Uuid) -> Result<Option<FocusInbox>, Report> {
        let Some(row) = sqlx::query!(
            r#"
            SELECT t.id, t.link_id, t.is_signal, t.inbox_visible, el.macro_id, el.email_address,
                   GREATEST(t.latest_inbound_message_ts, t.latest_outbound_message_ts)
                       AS latest_at,
                   clock_timestamp() AS "read_at!",
                   -- The other users whose Focus tab lists the inbox, as
                   -- focus_thread_ids reads it for them: an index probe on
                   -- macro_user_links_link_idx, sorted and deduplicated in
                   -- `delegates` rather than once per inbox here.
                   -- inbox_progress and syncing_inboxes restate it;
                   -- change all three.
                   ARRAY(
                       SELECT mul.primary_macro_id
                       FROM macro_user_links mul
                       WHERE mul.link_id = t.link_id AND mul.primary_macro_id <> el.macro_id
                   ) AS "delegates!",
                   f.classified_message_id AS "classified_message_id?",
                   f.rule_version AS "rule_version?",
                   f.scores AS "scores?",
                   f.model AS "model?",
                   f.due_on AS "due_on?",
                   -- The dates count only with the write that stored them: a writer
                   -- from before them sets classified_at and leaves them behind.
                   -- focus_thread_ids and focus_for_threads restate it.
                   CASE WHEN f.dates_classified_at = f.classified_at THEN f.due_at END
                       AS "due_at?",
                   CASE WHEN f.dates_classified_at = f.classified_at THEN f.event_over_at END
                       AS "event_over_at?"
            FROM email_threads t
            JOIN email_links el ON el.id = t.link_id
            LEFT JOIN email_thread_focus f ON f.thread_id = t.id
            WHERE t.id = $1
            "#,
            thread_id,
        )
        .fetch_optional(&self.0)
        .await?
        else {
            return Ok(None);
        };
        let classified = match (
            row.classified_message_id,
            row.rule_version,
            row.scores,
            row.model,
        ) {
            (Some(message_id), Some(rule_version), Some(scores), Some(model)) => {
                // Answers that no longer decode just go back to the classifier.
                let answers = serde_json::from_value::<FocusAnswers>(scores)
                    .inspect_err(|_| {
                        tracing::warn!(thread_id = %row.id, "undecodable focus answers stored");
                    })
                    .ok();
                Some(StoredClassification {
                    message_id,
                    rule_version,
                    answers,
                    model,
                    dates: FocusDates {
                        due_on: row.due_on,
                        due_at: row.due_at,
                        event_over_at: row.event_over_at,
                    },
                })
            }
            _ => None,
        };
        Ok(Some(FocusInbox {
            thread_id: row.id,
            link_id: row.link_id,
            owner: MacroUserIdStr::try_from(row.macro_id)?,
            delegates: delegates(row.link_id, row.delegates),
            owner_email: row.email_address.to_lowercase(),
            is_signal: row.is_signal,
            inbox_visible: row.inbox_visible,
            latest_at: row.latest_at,
            read_at: row.read_at,
            classified,
        }))
    }

    #[tracing::instrument(skip(self, inbox), fields(thread_id = %inbox.thread_id), err)]
    async fn thread_mail(&self, inbox: &FocusInbox) -> Result<FocusMail, Report> {
        let messages = self.messages(inbox.thread_id).await?;
        let mut senders = messages
            .iter()
            .filter(|message| !message.is_sent)
            .filter_map(|message| message.from_email.as_deref())
            .map(str::to_lowercase)
            .filter(|sender| *sender != inbox.owner_email)
            .collect::<Vec<_>>();
        senders.sort_unstable();
        senders.dedup();
        let sent_notes = self.sent_notes(inbox.link_id, &senders).await?;
        Ok(FocusMail {
            messages,
            sent_notes,
        })
    }

    #[tracing::instrument(skip(self, record), fields(thread_id = %record.thread_id), err)]
    async fn save(&self, record: &FocusRecord) -> Result<bool, Report> {
        let scores = serde_json::to_value(record.answers)?;
        // A slower classification of an older message never replaces a newer one,
        // in the order the worker picks the latest message and the reads compare it.
        let result = sqlx::query!(
            r#"
            INSERT INTO email_thread_focus (
                thread_id, link_id, classified_message_id, classified_message_ts, is_focus,
                category, importance, needs_reply, needs_follow_up, scores, model, classified_at,
                rule_version, pinned, awaiting_reply, calendar_hold_until, importance_rate, due_on,
                due_at, event_over_at, dates_classified_at
            )
            VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
                $19, $20, $12
            )
            ON CONFLICT (thread_id) DO UPDATE SET
                link_id = EXCLUDED.link_id,
                classified_message_id = EXCLUDED.classified_message_id,
                classified_message_ts = EXCLUDED.classified_message_ts,
                is_focus = EXCLUDED.is_focus,
                category = EXCLUDED.category,
                importance = EXCLUDED.importance,
                needs_reply = EXCLUDED.needs_reply,
                needs_follow_up = EXCLUDED.needs_follow_up,
                scores = EXCLUDED.scores,
                model = EXCLUDED.model,
                classified_at = EXCLUDED.classified_at,
                rule_version = EXCLUDED.rule_version,
                pinned = EXCLUDED.pinned,
                awaiting_reply = EXCLUDED.awaiting_reply,
                calendar_hold_until = EXCLUDED.calendar_hold_until,
                importance_rate = EXCLUDED.importance_rate,
                due_on = EXCLUDED.due_on,
                due_at = EXCLUDED.due_at,
                event_over_at = EXCLUDED.event_over_at,
                dates_classified_at = EXCLUDED.dates_classified_at
            WHERE (email_thread_focus.classified_message_ts, email_thread_focus.classified_message_id)
                <= (EXCLUDED.classified_message_ts, EXCLUDED.classified_message_id)
            "#,
            record.thread_id,
            record.link_id,
            record.classified_message_id,
            record.classified_message_ts,
            record.verdict.is_focus,
            record.verdict.category.to_string(),
            i16::from(record.verdict.importance),
            record.verdict.needs_reply,
            record.verdict.needs_follow_up,
            scores,
            record.model,
            record.classified_at,
            FOCUS_RULE_VERSION,
            record.verdict.pinned,
            record.verdict.awaiting_reply,
            record.verdict.calendar_hold_until,
            i16::from(record.verdict.importance_rate),
            record.dates.due_on,
            record.dates.due_at,
            record.dates.event_over_at,
        )
        .execute(&self.0)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(
        skip(self, query),
        fields(
            link_id = %query.link_id,
            phase = ?query.phase,
            scanned = tracing::field::Empty,
            stale = tracing::field::Empty,
            ruled_out = tracing::field::Empty,
            read_recipients = tracing::field::Empty,
            deferred = tracing::field::Empty,
        ),
        err
    )]
    async fn stale_threads(&self, query: &StaleQuery) -> Result<StalePage, Report> {
        let since = query.since;
        // The phase's lower bound: threads with mail from then on are read by
        // the first two phases, and the signal phase reads the older ones.
        let recent = query.mail_since.unwrap_or(since).max(since);
        // Its cost grows with a page's mail, so bound it.
        let mut tx = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        // Planned for each page's own cursor: a generic plan can't tell a
        // page inside a long timestamp tie, and may walk an index without
        // the id tiebreak and sort the whole tie.
        sqlx::query!("SET LOCAL plan_cache_mode = force_custom_plan")
            .execute(&mut *tx)
            .await?;
        // With statistics that lag a tie, the planner can still prefer the
        // inbox-view index without the id and an incremental sort of the
        // tie. The page's other sorts hold at most a page.
        sqlx::query!("SET LOCAL enable_incremental_sort = off")
            .execute(&mut *tx)
            .await?;
        // `page` takes the phase's next `limit` threads through its index, in
        // its order, whatever their state: what bounds the read. Each phase
        // walks an index ending in id (Received
        // `idx_email_threads_inbox_view_link_ts_id`), so a page inside a
        // timestamp tie seeks to its cursor and stops at the limit.
        // A later phase leaves out the threads an earlier one read.
        //
        // `stale` drops the threads classified at their latest mail under the
        // current rule, and those whose check still holds: checked at the
        // same latest mail, signal and inbox state and rule, and not yet due.
        // `kept` marks the threads the thread row alone keeps.
        //
        // The others are kept by their received mail, read once in `inbound`
        // for both checks: a calendar change, and a sender the owner has
        // written to lately. A thread with more mail than `THREAD_PROBE_LIMIT`
        // is judged by the message the service would judge a calendar change
        // by, and by its distinct senders; with more than `OVERFLOW_SENDERS`
        // of those, by whether one of the owner's recent recipients wrote in
        // it, which a page that can't afford for all of them judges for the
        // first ones and ends before the rest. Whether a sender is someone the
        // owner wrote to is decided once per distinct sender, not once per
        // thread. A sender named on few messages is looked up through them
        // (`ADDRESSED_PROBE_LIMIT`), stopping at the first the owner sent in
        // the look-back. A sender named on more, such as a mailing list,
        // which is both the sender and a recipient of all its mail, is looked
        // up in the owner's recipients of the look-back instead: read from
        // `idx_email_messages_link_id_sent_date` by the first page that needs
        // them, returned once in `learned_recipients` with the time read, and
        // passed back by the walk's later pages as $13 and $14.
        //
        // The threads ruled out are recorded as checked in the same
        // statement; the rest come back for the service to check.
        let rows = sqlx::query!(
            r#"
            WITH page AS MATERIALIZED (
                (
                    SELECT w.id, w.latest_inbound_message_ts AS key, w.is_signal,
                           w.inbox_visible, w.latest_inbound_message_ts AS latest_in,
                           w.latest_outbound_message_ts AS latest_out
                    FROM email_threads w
                    WHERE $2::int2 = 0
                      AND w.link_id = $1
                      AND w.inbox_visible
                      AND w.latest_inbound_message_ts IS NOT NULL
                      AND w.latest_inbound_message_ts >= $4
                      AND (w.latest_inbound_message_ts, w.id)
                          < (COALESCE($5, 'infinity'::timestamptz),
                             COALESCE($6, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
                    ORDER BY w.latest_inbound_message_ts DESC, w.id DESC
                    LIMIT $7
                )
                UNION ALL
                (
                    SELECT w.id, w.latest_outbound_message_ts, w.is_signal, w.inbox_visible,
                           w.latest_inbound_message_ts, w.latest_outbound_message_ts
                    FROM email_threads w
                    WHERE $2::int2 = 1
                      AND w.link_id = $1
                      AND w.latest_outbound_message_ts IS NOT NULL
                      AND w.latest_outbound_message_ts >= $4
                      AND (w.latest_outbound_message_ts, w.id)
                          < (COALESCE($5, 'infinity'::timestamptz),
                             COALESCE($6, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
                    ORDER BY w.latest_outbound_message_ts DESC, w.id DESC
                    LIMIT $7
                )
                UNION ALL
                (
                    SELECT w.id, w.latest_inbound_message_ts, w.is_signal, w.inbox_visible,
                           w.latest_inbound_message_ts, w.latest_outbound_message_ts
                    FROM email_threads w
                    WHERE $2::int2 = 2
                      AND w.link_id = $1
                      AND w.inbox_visible
                      AND w.is_signal
                      AND w.latest_inbound_message_ts IS NOT NULL
                      AND w.latest_inbound_message_ts >= $3
                      AND w.latest_inbound_message_ts < $4
                      AND (w.latest_inbound_message_ts, w.id)
                          < (COALESCE($5, 'infinity'::timestamptz),
                             COALESCE($6, 'ffffffff-ffff-ffff-ffff-ffffffffffff'::uuid))
                    ORDER BY w.latest_inbound_message_ts DESC, w.id DESC
                    LIMIT $7
                )
            ),
            stale AS MATERIALIZED (
                SELECT p.id, p.key, GREATEST(p.latest_in, p.latest_out) AS latest_at,
                       p.is_signal, p.inbox_visible,
                       COALESCE(
                           p.is_signal OR p.latest_out > p.latest_in OR f.rule_version < $8,
                           false
                       ) AS kept
                FROM page p
                -- One primary-key lookup per thread each: the fences keep the
                -- planner from hashing the whole tables instead.
                LEFT JOIN LATERAL (
                    SELECT f.rule_version, f.classified_message_ts
                    FROM email_thread_focus f
                    WHERE f.thread_id = p.id
                    OFFSET 0
                ) f ON true
                LEFT JOIN LATERAL (
                    SELECT c.checked_latest_at, c.rule_version, c.is_signal, c.inbox_visible,
                           c.recheck_at
                    FROM email_thread_focus_checks c
                    WHERE c.thread_id = p.id
                    OFFSET 0
                ) c ON true
                WHERE p.inbox_visible
                  AND p.latest_in IS NOT NULL
                  AND CASE $2::int2
                      WHEN 1 THEN p.latest_in < $4
                      WHEN 2 THEN p.latest_out IS NULL OR p.latest_out < $4
                      ELSE true
                  END
                  AND (
                      f.classified_message_ts IS NULL
                      OR f.rule_version < $8
                      OR f.classified_message_ts < GREATEST(p.latest_in, p.latest_out)
                  )
                  AND (
                      c.checked_latest_at IS NULL
                      OR c.rule_version < $8
                      -- Either way: removed mail moves the latest back.
                      OR c.checked_latest_at <> GREATEST(p.latest_in, p.latest_out)
                      OR c.is_signal <> p.is_signal
                      OR c.inbox_visible <> p.inbox_visible
                      OR c.recheck_at <= now()
                  )
            ),
            probe AS MATERIALIZED (
                -- At most `THREAD_PROBE_LIMIT` + 1 messages a thread, of any
                -- kind and in no order, limited before filtering, so a long
                -- run of drafts or sent mail can't make this walk the whole
                -- thread.
                SELECT s.id AS thread_id, m.id AS message_id, m.from_contact_id,
                       m.subject, NOT m.is_sent AND NOT m.is_draft AS received
                FROM stale s
                CROSS JOIN LATERAL (
                    SELECT m.id, m.from_contact_id, m.subject, m.is_sent, m.is_draft
                    FROM email_messages m
                    WHERE m.thread_id = s.id
                    LIMIT $15::bigint + 1
                ) m
                WHERE NOT s.kept
            ),
            overflow AS MATERIALIZED (
                SELECT thread_id
                FROM probe
                GROUP BY thread_id
                HAVING count(*) > $15::bigint
            ),
            overflow_latest AS MATERIALIZED (
                -- A thread with more mail than the probe read: the service
                -- judges a calendar change by the latest of its newest
                -- `THREAD_READ_LIMIT` messages, by time and then id, that is
                -- neither a draft nor trash, as `messages` reads them. No
                -- index orders a thread by id within a time, so the time is
                -- found first, walking at most `THREAD_READ_LIMIT` messages.
                SELECT o.thread_id, pick.id AS message_id, pick.from_contact_id,
                       pick.subject, pick.is_sent,
                       COALESCE(tie.straddles, false) AS undecided
                FROM overflow o
                LEFT JOIN LATERAL (
                    SELECT w.at
                    FROM (
                        SELECT m.id, m.is_draft,
                               COALESCE(m.internal_date_ts, m.created_at) AS at
                        FROM email_messages m
                        WHERE m.thread_id = o.thread_id
                        ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                        LIMIT $17
                    ) w
                    WHERE NOT w.is_draft
                      AND (
                          SELECT true FROM email_message_labels ml
                          WHERE ml.message_id = w.id
                            AND ml.label_id = ANY(ARRAY(
                                SELECT l.id FROM email_labels l
                                WHERE l.link_id = $1 AND l.name = 'TRASH'
                            ))
                          LIMIT 1
                      ) IS NULL
                    ORDER BY w.at DESC
                    LIMIT 1
                ) latest ON true
                -- With none found in a full walk: the time of its last
                -- message, where its order by id may differ from the walk's.
                LEFT JOIN LATERAL (
                    SELECT min(w.at) AS at
                    FROM (
                        SELECT COALESCE(m.internal_date_ts, m.created_at) AS at
                        FROM email_messages m
                        WHERE m.thread_id = o.thread_id
                          AND latest.at IS NULL
                        ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC
                        LIMIT $17
                    ) w
                    HAVING count(*) >= $17
                ) edge ON true
                -- Whether the messages from that time on overrun the cutoff:
                -- then the ones `messages` reads at that time depend on
                -- their ids, so the service judges the thread itself.
                LEFT JOIN LATERAL (
                    SELECT count(*) > $17 AS straddles
                    FROM (
                        SELECT 1
                        FROM email_messages m
                        WHERE m.thread_id = o.thread_id
                          AND COALESCE(latest.at, edge.at) IS NOT NULL
                          AND COALESCE(m.internal_date_ts, m.created_at)
                              >= COALESCE(latest.at, edge.at)
                        LIMIT $17::bigint + 1
                    ) n
                ) tie ON true
                -- Otherwise every message at the latest's time is in the
                -- cutoff: the latest is the one with the highest id.
                LEFT JOIN LATERAL (
                    SELECT m.id, m.from_contact_id, m.subject, m.is_sent
                    FROM email_messages m
                    WHERE m.thread_id = o.thread_id
                      AND latest.at IS NOT NULL
                      AND NOT tie.straddles
                      AND COALESCE(m.internal_date_ts, m.created_at) = latest.at
                      AND NOT m.is_draft
                      AND (
                          SELECT true FROM email_message_labels ml
                          WHERE ml.message_id = m.id
                            AND ml.label_id = ANY(ARRAY(
                                SELECT l.id FROM email_labels l
                                WHERE l.link_id = $1 AND l.name = 'TRASH'
                            ))
                          LIMIT 1
                      ) IS NULL
                    ORDER BY m.id DESC
                    LIMIT 1
                ) pick ON true
            ),
            overflow_sender AS MATERIALIZED (
                -- And each of its senders, one step through the thread's
                -- sender index each, up to `OVERFLOW_SENDERS` + 1: drafts and
                -- sent mail add only the owner, left out below.
                SELECT o.thread_id, s.contact_id, s.n
                FROM overflow o
                CROSS JOIN LATERAL (
                    WITH RECURSIVE senders (contact_id, n) AS (
                        SELECT (
                            SELECT m.from_contact_id
                            FROM email_messages m
                            WHERE m.thread_id = o.thread_id
                              AND m.from_contact_id IS NOT NULL
                            ORDER BY m.from_contact_id
                            LIMIT 1
                        ), 1::bigint
                        UNION ALL
                        SELECT (
                            SELECT m.from_contact_id
                            FROM email_messages m
                            WHERE m.thread_id = o.thread_id
                              AND m.from_contact_id > senders.contact_id
                            ORDER BY m.from_contact_id
                            LIMIT 1
                        ), senders.n + 1
                        FROM senders
                        WHERE senders.contact_id IS NOT NULL
                          AND senders.n <= $16::bigint
                    )
                    SELECT senders.contact_id, senders.n
                    FROM senders
                    WHERE senders.contact_id IS NOT NULL
                ) s
            ),
            inbound AS MATERIALIZED (
                SELECT p.thread_id, p.from_contact_id,
                       -- A calendar change. The service judges whether it is
                       -- the latest message and its event isn't over; a new
                       -- invite or an RSVP never gets this far.
                       LOWER(p.subject) ~ $10
                       OR EXISTS (
                           SELECT 1 FROM email_message_calendar_invites i
                           WHERE i.message_id = p.message_id
                             AND (
                                 i.snapshot->>'method' IN ('cancel', 'counter')
                                 OR (
                                     i.snapshot->>'method' = 'request'
                                     AND i.snapshot->'sequence' > '0'::jsonb
                                 )
                             )
                       ) AS is_change
                FROM (
                    SELECT thread_id, message_id, from_contact_id, subject
                    FROM probe
                    WHERE received
                    UNION
                    SELECT thread_id, message_id, from_contact_id, subject
                    FROM overflow_latest
                    WHERE message_id IS NOT NULL AND NOT is_sent
                ) p
                UNION ALL
                SELECT s.thread_id, s.contact_id, false
                FROM overflow_sender s
                -- By primary key each, as scalars no plan can hash a table for.
                WHERE (
                    SELECT LOWER(c.email_address) FROM email_contacts c WHERE c.id = s.contact_id
                ) IS DISTINCT FROM (
                    SELECT LOWER(l.email_address) FROM email_links l WHERE l.id = $1
                )
            ),
            sent_recipient AS MATERIALIZED (
                -- Each sent message's recipients by its primary key, fenced:
                -- as a join, a misestimate could hash every recipient row.
                SELECT DISTINCT r.contact_id
                FROM (
                    SELECT sent.id
                    FROM email_messages sent
                    WHERE sent.link_id = $1
                      AND sent.is_sent
                      AND NOT sent.is_draft
                      AND sent.internal_date_ts >= $9
                    OFFSET 0
                ) sent
                CROSS JOIN LATERAL (
                    SELECT r.contact_id
                    FROM email_message_recipients r
                    WHERE r.message_id = sent.id
                    OFFSET 0
                ) r
            ),
            sender AS MATERIALIZED (
                SELECT c.contact_id,
                       (
                           SELECT count(*)
                           FROM (
                               SELECT 1 FROM email_message_recipients r
                               WHERE r.contact_id = c.contact_id
                               LIMIT $11::bigint + 1
                           ) addressed
                       ) > $11::bigint AS heavy
                FROM (
                    SELECT DISTINCT from_contact_id AS contact_id
                    FROM inbound
                    WHERE from_contact_id IS NOT NULL
                ) c
            ),
            recent_contact AS MATERIALIZED (
                SELECT s.contact_id
                FROM sender s
                WHERE CASE
                    -- Through the sender's few messages, each by its primary
                    -- key: a scalar per message, which no plan can turn into a
                    -- read of sent mail. As a join or an EXISTS, plans started
                    -- from the inbox's or everyone's sent mail instead.
                    WHEN NOT s.heavy
                    THEN COALESCE((
                        SELECT true
                        FROM (
                            SELECT r.message_id FROM email_message_recipients r
                            WHERE r.contact_id = s.contact_id
                            LIMIT $11::bigint
                        ) addressed
                        WHERE (
                            SELECT sent.is_sent
                                   AND NOT sent.is_draft
                                   AND sent.internal_date_ts >= $9
                            FROM email_messages sent
                            WHERE sent.id = addressed.message_id
                        )
                        LIMIT 1
                    ), false)
                    WHEN $13::uuid[] IS NOT NULL THEN s.contact_id = ANY($13::uuid[])
                    ELSE s.contact_id IN (SELECT contact_id FROM sent_recipient)
                END
            ),
            wide_recipient AS MATERIALIZED (
                -- The owner's recent recipients for threads with more senders
                -- than that, the owner, who may be among them, left out: their
                -- own mail in a long thread can be most of it. Read only when
                -- a page has such a thread.
                SELECT r.contact_id
                FROM unnest(COALESCE(
                    $13::uuid[],
                    ARRAY(SELECT contact_id FROM sent_recipient)
                )) r(contact_id)
                WHERE EXISTS (SELECT 1 FROM overflow_sender o WHERE o.n > $16::bigint)
                  AND r.contact_id <> ALL(ARRAY(
                      SELECT c.id
                      FROM email_contacts c
                      WHERE c.link_id = $1
                        AND LOWER(c.email_address) = (
                            SELECT LOWER(l.email_address) FROM email_links l WHERE l.id = $1
                        )
                  ))
            ),
            near AS MATERIALIZED (
                -- What keeps a thread short of the lookups below. Each `IN`
                -- sits under an `OR`, so it stays one hashed set: as a join, a
                -- generic plan rescanned `inbound` once per recent contact.
                SELECT s.id, s.key,
                       s.kept
                       OR s.id IN (
                           SELECT i.thread_id
                           FROM inbound i
                           WHERE i.is_change
                              OR i.from_contact_id IN (SELECT contact_id FROM recent_contact)
                       )
                       OR s.id IN (SELECT thread_id FROM overflow_latest WHERE undecided)
                           AS eligible
                FROM stale s
            ),
            wide_thread AS MATERIALIZED (
                -- The threads with more senders than that, nothing else
                -- keeping them, in the page's order. Each costs a lookup per
                -- recipient, so a page spends at most `WIDE_PROBES`, always
                -- on its first, and defers the rest: the page ends before the
                -- first deferred, and the next starts at it.
                SELECT w.thread_id,
                       (w.rn - 1) * (SELECT count(*) FROM wide_recipient) >= $18::bigint
                           AS deferred
                FROM (
                    SELECT n.id AS thread_id,
                           row_number() OVER (ORDER BY n.key DESC, n.id DESC) AS rn
                    FROM near n
                    WHERE NOT n.eligible
                      AND n.id IN (SELECT thread_id FROM overflow_sender WHERE n > $16::bigint)
                ) w
            ),
            wide_contact AS MATERIALIZED (
                -- Such a thread is kept when one of those recipients wrote in
                -- it: one lookup of the thread's sender index per recipient,
                -- by both keys, as a scalar, so no plan reads the thread and
                -- tests each message against the recipients. A lookup reads
                -- at most `THREAD_PROBE_LIMIT` + 1 of the recipient's
                -- messages there, none for most; one that finds only drafts
                -- and sent mail in all of those keeps the thread rather than
                -- read on.
                SELECT w.thread_id
                FROM wide_thread w
                WHERE NOT w.deferred
                  AND EXISTS (
                      SELECT 1
                      FROM wide_recipient r
                      WHERE (
                          SELECT bool_or(NOT m.is_sent AND NOT m.is_draft)
                                 OR count(*) > $15::bigint
                          FROM (
                              SELECT m.is_sent, m.is_draft
                              FROM email_messages m
                              WHERE m.thread_id = w.thread_id
                                AND m.from_contact_id = r.contact_id
                              LIMIT $15::bigint + 1
                          ) m
                      )
                  )
            ),
            learned AS MATERIALIZED (
                SELECT CASE
                    WHEN $13::uuid[] IS NULL
                         AND (
                             EXISTS (SELECT 1 FROM sender WHERE heavy)
                             OR EXISTS (SELECT 1 FROM overflow_sender WHERE n > $16::bigint)
                         )
                    THEN (SELECT COALESCE(array_agg(contact_id), '{}') FROM sent_recipient)
                END AS contact_ids
            ),
            judged AS MATERIALIZED (
                SELECT n.id, s.latest_at, s.is_signal, s.inbox_visible,
                       n.eligible OR n.id IN (SELECT thread_id FROM wide_contact) AS eligible,
                       n.id IN (SELECT thread_id FROM wide_thread WHERE deferred) AS deferred
                FROM near n
                JOIN stale s ON s.id = n.id
            ),
            ruled_out AS (
                INSERT INTO email_thread_focus_checks (
                    thread_id, checked_latest_at, rule_version, is_signal, inbox_visible,
                    outcome, recheck_at
                )
                SELECT j.id, j.latest_at, $8, j.is_signal, j.inbox_visible, 'ruled_out',
                       now() + make_interval(secs => $12 * (1 + random()))
                FROM judged j
                WHERE NOT j.eligible AND NOT j.deferred
                -- One lock order for writers racing on the same threads.
                ORDER BY j.id
                ON CONFLICT (thread_id) DO UPDATE SET
                    checked_latest_at = EXCLUDED.checked_latest_at,
                    rule_version = EXCLUDED.rule_version,
                    is_signal = EXCLUDED.is_signal,
                    inbox_visible = EXCLUDED.inbox_visible,
                    outcome = EXCLUDED.outcome,
                    checked_at = EXCLUDED.checked_at,
                    recheck_at = EXCLUDED.recheck_at
                -- Not a check made due after this read began, or after the
                -- recipients it used were read. A check of an older latest
                -- mail than the thread's is merely stale, so it may land.
                WHERE email_thread_focus_checks.checked_at
                    <= LEAST(now(), COALESCE($14::timestamptz, now()))
            )
            SELECT p.id AS "id!", p.key AS "key!",
                   GREATEST(p.latest_in, p.latest_out) AS "latest_at!",
                   -- NULL for a thread that needs nothing.
                   j.eligible AS "eligible?",
                   COALESCE(j.deferred, false) AS "deferred!",
                   CASE WHEN row_number() OVER (ORDER BY p.key DESC, p.id DESC) = 1
                        THEN (SELECT contact_ids FROM learned)
                   END AS "learned_recipients?",
                   now() AS "read_at!"
            FROM page p
            LEFT JOIN judged j ON j.id = p.id
            ORDER BY p.key DESC, p.id DESC
            "#,
            query.link_id,
            phase_number(query.phase),
            since,
            recent,
            query.after.map(|after| after.at),
            query.after.map(|after| after.thread_id),
            query.limit,
            FOCUS_RULE_VERSION,
            since - Duration::days(RECENT_CONTACT_DAYS),
            change_subject_pattern(),
            ADDRESSED_PROBE_LIMIT,
            CHECK_LASTS.as_seconds_f64(),
            query
                .recipients
                .as_ref()
                .map(|recipients| recipients.contact_ids.as_slice()),
            query
                .recipients
                .as_ref()
                .map(|recipients| recipients.read_at),
            THREAD_PROBE_LIMIT,
            OVERFLOW_SENDERS,
            THREAD_READ_LIMIT,
            WIDE_PROBES,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;

        // A page that deferred a thread ends before it, so the next page
        // judges it first; never at its first row, which it always judges.
        let cut = rows
            .iter()
            .position(|row| row.deferred)
            .filter(|&at| at > 0);
        let full = cut.is_some() || i64::try_from(rows.len()).is_ok_and(|len| len >= query.limit);
        let kept = cut.unwrap_or(rows.len());
        let next = rows
            .get(..kept)
            .and_then(<[_]>::last)
            .filter(|_| full)
            .map(|row| StaleCursor {
                at: row.key,
                thread_id: row.id,
            });
        let mut page = StalePage {
            scanned: kept,
            next,
            ..StalePage::default()
        };
        for (at, row) in rows.into_iter().enumerate() {
            if let Some(contact_ids) = row.learned_recipients {
                page.recipients = Some(OwnerRecipients {
                    contact_ids,
                    read_at: row.read_at,
                });
            }
            match row.eligible {
                // Past the cut, the next page returns it.
                Some(true) if at < kept && !row.deferred => page.threads.push(PagedThread {
                    thread: StaleThread {
                        thread_id: row.id,
                        latest_at: row.latest_at,
                    },
                    at: row.key,
                }),
                // Recorded as checked wherever it is.
                Some(false) if !row.deferred => page.ruled_out += 1,
                _ => {}
            }
        }
        let span = tracing::Span::current();
        span.record("scanned", page.scanned);
        span.record("stale", page.threads.len());
        span.record("ruled_out", page.ruled_out);
        span.record("read_recipients", page.recipients.is_some());
        span.record("deferred", cut.is_some());
        Ok(page)
    }

    #[tracing::instrument(skip(self, check), fields(thread_id = %check.thread_id), err)]
    async fn record_check(&self, check: &FocusCheck) -> Result<(), Report> {
        let outcome: &'static str = check.outcome.into();
        // One row, but a sweep or an owner's write can hold it: wait briefly.
        let mut tx = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            r#"
            INSERT INTO email_thread_focus_checks (
                thread_id, checked_latest_at, rule_version, is_signal, inbox_visible, outcome,
                recheck_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(secs => $7 * (1 + random())))
            ON CONFLICT (thread_id) DO UPDATE SET
                checked_latest_at = EXCLUDED.checked_latest_at,
                rule_version = EXCLUDED.rule_version,
                is_signal = EXCLUDED.is_signal,
                inbox_visible = EXCLUDED.inbox_visible,
                outcome = EXCLUDED.outcome,
                checked_at = EXCLUDED.checked_at,
                recheck_at = EXCLUDED.recheck_at
            -- Not a check made due by the owner writing since the read. A
            -- late write of older mail only leaves the thread stale.
            WHERE email_thread_focus_checks.checked_at <= $8
            "#,
            check.thread_id,
            check.latest_at,
            FOCUS_RULE_VERSION,
            check.is_signal,
            check.inbox_visible,
            outcome,
            CHECK_LASTS.as_seconds_f64(),
            check.read_at,
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(
        skip(self, senders),
        fields(senders = senders.len(), threads = tracing::field::Empty),
        err
    )]
    async fn recheck_senders(
        &self,
        link_id: Uuid,
        senders: &[String],
        since: DateTime<Utc>,
    ) -> Result<Vec<StaleThread>, Report> {
        let mut tx = self.0.begin().await?;
        sqlx::query!("SET LOCAL statement_timeout = '15s'")
            .execute(&mut *tx)
            .await?;
        // A bitmap of a list's every message would be read before the limit.
        sqlx::query!("SET LOCAL enable_bitmapscan = off")
            .execute(&mut *tx)
            .await?;
        // The senders' contacts through `idx_email_contacts_link_id_lower_email`,
        // a bounded number of each one's messages through
        // `idx_email_messages_from_contact_id`, then each thread's check by
        // its primary key, locked in thread order like the stale read's
        // writes. The checks are made due rather than deleted, and stamped
        // even when already due, so a stale read or classification that read
        // the thread before this write leaves them due.
        let rows = sqlx::query!(
            r#"
            WITH due AS MATERIALIZED (
                SELECT c.thread_id
                FROM email_thread_focus_checks c
                WHERE c.thread_id = ANY(ARRAY(
                    SELECT DISTINCT m.thread_id
                    FROM email_contacts ct
                    CROSS JOIN LATERAL (
                        SELECT m.thread_id
                        FROM email_messages m
                        WHERE m.from_contact_id = ct.id
                        LIMIT $3
                    ) m
                    WHERE ct.link_id = $1
                      AND LOWER(ct.email_address) = ANY($2::text[])
                      -- The owner's own mail says nothing about a sender.
                      AND LOWER(ct.email_address) <> (
                          SELECT LOWER(el.email_address) FROM email_links el WHERE el.id = $1
                      )
                ))
                  AND c.outcome IN ('ruled_out', 'not_signal')
                  AND c.checked_latest_at >= $4
                ORDER BY c.thread_id
                FOR UPDATE
            ),
            rechecked AS (
                UPDATE email_thread_focus_checks c
                SET recheck_at = LEAST(c.recheck_at, now()), checked_at = clock_timestamp()
                WHERE c.thread_id = ANY(ARRAY(SELECT thread_id FROM due))
                RETURNING c.thread_id, c.checked_latest_at
            )
            SELECT thread_id, checked_latest_at
            FROM rechecked
            ORDER BY checked_latest_at DESC, thread_id DESC
            "#,
            link_id,
            senders,
            RECHECK_SENDER_MESSAGES,
            since,
        )
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::Span::current().record("threads", rows.len());
        Ok(rows
            .into_iter()
            .map(|row| StaleThread {
                thread_id: row.thread_id,
                latest_at: row.checked_latest_at,
            })
            .collect())
    }

    #[tracing::instrument(skip(self), fields(inboxes = tracing::field::Empty), err)]
    async fn inbox_progress(&self) -> Result<Vec<FocusInboxProgress>, Report> {
        // One row per enrolled inbox: a small table, read whole, with an
        // index probe each for its link and the users it is linked to.
        let rows = sqlx::query!(
            r#"
            SELECT p.link_id, el.macro_id,
                   ARRAY(
                       SELECT mul.primary_macro_id
                       FROM macro_user_links mul
                       WHERE mul.link_id = el.id AND mul.primary_macro_id <> el.macro_id
                   ) AS "delegates!",
                   p.top_filled_at, p.filled_at, p.full_read_at, p.read_at
            FROM email_focus_inboxes p
            JOIN email_links el ON el.id = p.link_id
            "#,
        )
        .fetch_all(&self.0)
        .await?;
        tracing::Span::current().record("inboxes", rows.len());
        rows.into_iter()
            .map(|row| {
                Ok(FocusInboxProgress {
                    inbox: FocusInboxOwner {
                        link_id: row.link_id,
                        owner: MacroUserIdStr::try_from(row.macro_id)?,
                        delegates: delegates(row.link_id, row.delegates),
                    },
                    top_filled_at: row.top_filled_at,
                    filled_at: row.filled_at,
                    full_read_at: row.full_read_at,
                    read_at: row.read_at,
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self), err)]
    async fn inbox_top_filled(&self, link_id: Uuid, at: DateTime<Utc>) -> Result<(), Report> {
        sqlx::query!(
            r#"
            INSERT INTO email_focus_inboxes (link_id, top_filled_at)
            VALUES ($1, $2)
            ON CONFLICT (link_id) DO UPDATE SET top_filled_at = EXCLUDED.top_filled_at
            "#,
            link_id,
            at,
        )
        .execute(&self.0)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn inbox_filled(
        &self,
        link_id: Uuid,
        at: DateTime<Utc>,
        full_read_at: Option<DateTime<Utc>>,
    ) -> Result<(), Report> {
        // The whole window was read, the top of the tab with it.
        sqlx::query!(
            r#"
            INSERT INTO email_focus_inboxes
                (link_id, top_filled_at, filled_at, full_read_at, read_at)
            VALUES ($1, $2, $2, $3, $2)
            ON CONFLICT (link_id) DO UPDATE SET
                top_filled_at = COALESCE(email_focus_inboxes.top_filled_at, EXCLUDED.top_filled_at),
                filled_at = EXCLUDED.filled_at,
                full_read_at = EXCLUDED.full_read_at,
                read_at = EXCLUDED.read_at
            "#,
            link_id,
            at,
            full_read_at,
        )
        .execute(&self.0)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn inbox_read(
        &self,
        link_id: Uuid,
        read_at: DateTime<Utc>,
        full_read_at: Option<DateTime<Utc>>,
    ) -> Result<(), Report> {
        // An update only: a read racing the inbox's leaving never brings its
        // row back.
        sqlx::query!(
            r#"
            UPDATE email_focus_inboxes
            SET read_at = $2, full_read_at = COALESCE($3, full_read_at)
            WHERE link_id = $1
            "#,
            link_id,
            read_at,
            full_read_at,
        )
        .execute(&self.0)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self, link_ids), fields(inboxes = link_ids.len()), err)]
    async fn forget_inboxes(&self, link_ids: &[Uuid]) -> Result<(), Report> {
        sqlx::query!(
            "DELETE FROM email_focus_inboxes WHERE link_id = ANY($1)",
            link_ids,
        )
        .execute(&self.0)
        .await?;
        Ok(())
    }

    #[tracing::instrument(skip(self), fields(inboxes = tracing::field::Empty), err)]
    async fn syncing_inboxes(&self) -> Result<Vec<FocusInboxOwner>, Report> {
        // One row per connected mailbox: a small table, read whole, with an
        // index probe each for the users it is linked to.
        let rows = sqlx::query!(
            r#"
            SELECT el.id, el.macro_id,
                   ARRAY(
                       SELECT mul.primary_macro_id
                       FROM macro_user_links mul
                       WHERE mul.link_id = el.id AND mul.primary_macro_id <> el.macro_id
                   ) AS "delegates!"
            FROM email_links el
            WHERE el.is_sync_active
            "#,
        )
        .fetch_all(&self.0)
        .await?;
        tracing::Span::current().record("inboxes", rows.len());
        rows.into_iter()
            .map(|row| {
                Ok(FocusInboxOwner {
                    link_id: row.id,
                    owner: MacroUserIdStr::try_from(row.macro_id)?,
                    delegates: delegates(row.id, row.delegates),
                })
            })
            .collect()
    }

    #[tracing::instrument(skip(self, owner), fields(threads = tracing::field::Empty), err)]
    async fn focus_thread_ids(
        &self,
        owner: &MacroUserIdStr<'static>,
        since: DateTime<Utc>,
        waiting_before: DateTime<Utc>,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<Uuid>, Report> {
        // Who wrote last, the wait, the due day, the calendar hold and the event
        // being over restate `focus_for_threads`; change both together.
        let thread_ids = sqlx::query_scalar!(
            r#"
            SELECT f.thread_id
            FROM email_thread_focus f
            JOIN email_threads t ON t.id = f.thread_id AND t.link_id = f.link_id
            -- Who wrote last comes from the mail itself: editing a draft moves
            -- the thread's own timestamps. An indexed per-thread top-one probe.
            CROSS JOIN LATERAL (
                SELECT COALESCE(m.internal_date_ts, m.created_at) AS at, m.id, m.is_sent
                FROM email_messages m
                WHERE m.thread_id = t.id
                  AND NOT m.is_draft
                  AND EXISTS (
                      SELECT 1 FROM email_message_mailbox_facts facts
                      WHERE facts.id = m.id AND facts.is_present AND NOT facts.in_trash
                  )
                ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
                LIMIT 1
            ) latest
            CROSS JOIN LATERAL (
                -- No mail since the classified message, in the order above, so a
                -- message at the same instant counts as newer when it sorts first.
                SELECT (latest.at, latest.id) <= (f.classified_message_ts, f.classified_message_id)
                           AS untouched,
                       -- Dates count only with the write that stored them, as
                       -- thread_inbox reads them.
                       CASE WHEN f.dates_classified_at = f.classified_at THEN f.due_at END
                           AS due_at,
                       CASE WHEN f.dates_classified_at = f.classified_at THEN f.event_over_at END
                           AS event_over_at
            ) seen
            WHERE f.link_id IN (
                    -- The owner's inboxes, as Soup lists them: their own and linked ones.
                    SELECT el.id FROM email_links el WHERE el.macro_id = $1
                    UNION
                    SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = $1
                )
              -- Every way in, indexed by email_thread_focus_list_idx and
              -- email_thread_focus_read_time_idx.
              AND (f.is_focus OR f.awaiting_reply OR f.calendar_hold_until IS NOT NULL)
              AND t.inbox_visible
              -- Never earlier than the latest mail, so this spares most probes.
              AND GREATEST(t.latest_inbound_message_ts, t.latest_outbound_message_ts) >= $2
              AND latest.at >= $2
              AND (
                  -- The owner's own reply takes a thread out until it needs
                  -- following up.
                  (f.is_focus AND (t.is_signal OR f.pinned) AND NOT latest.is_sent)
                  OR (
                      -- Nothing reclassifies a thread as it ages, so the wait is
                      -- measured here, and a newer reply ends it before the worker
                      -- gets to the thread. Its due day brings it back sooner,
                      -- until the owner writes again and the worker reads anew.
                      f.awaiting_reply
                      AND latest.is_sent
                      AND (latest.at <= $3 OR (seen.untouched AND seen.due_at <= $4))
                  )
                  -- A calendar change holds a thread until its event is over, and
                  -- a newer message ends that before the worker gets to the thread.
                  OR (f.calendar_hold_until > $4 AND seen.untouched)
              )
              -- Once the event the classified mail is about is over, nothing
              -- keeps the thread; newer mail is the worker's to judge.
              AND NOT COALESCE(
                  seen.untouched AND COALESCE(f.calendar_hold_until, seen.event_over_at) <= $4,
                  false
              )
            -- Newest first, so the limit keeps the newest threads.
            ORDER BY latest.at DESC, f.thread_id
            LIMIT $5
            "#,
            owner.as_ref(),
            since,
            waiting_before,
            now,
            limit,
        )
        .fetch_all(&self.0)
        .await?;
        tracing::Span::current().record("threads", thread_ids.len());
        Ok(thread_ids)
    }

    #[tracing::instrument(
        skip(self, owner, thread_ids),
        fields(
            threads = thread_ids.len(),
            waiting = tracing::field::Empty,
            due_back = tracing::field::Empty,
            calendar_held = tracing::field::Empty,
            event_over = tracing::field::Empty,
            trending = tracing::field::Empty,
        ),
        err
    )]
    async fn focus_for_threads(
        &self,
        owner: &MacroUserIdStr<'static>,
        thread_ids: &[Uuid],
        waiting_before: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> Result<HashMap<Uuid, ThreadFocus>, Report> {
        // The labels are settled here rather than trusted from the row: who
        // wrote last can move before the worker reaches the thread, rows from an
        // older rule can carry a follow-up on someone else's message, which reads
        // as a reply needed, a due day can come, and the event a thread is about
        // can end. The tests restate `focus_thread_ids`; change both together.
        let rows = sqlx::query!(
            r#"
            SELECT f.thread_id, f.category, f.importance, f.classified_at, f.due_on,
                   (now_state.earned OR now_state.waited OR now_state.due_back
                       OR now_state.calendar_held)
                       AND NOT now_state.event_over
                       AS "is_focus!",
                   (now_state.earned OR now_state.calendar_held)
                       AND (f.needs_reply OR f.needs_follow_up)
                       AND NOT seen.owner_latest
                       AND NOT now_state.event_over
                       AS "needs_reply!",
                   (now_state.waited OR now_state.due_back) AND NOT now_state.event_over
                       AS "needs_follow_up!",
                   now_state.waited AS "waited!",
                   now_state.due_back AS "due_back!",
                   now_state.calendar_held AS "calendar_held!",
                   now_state.event_over AS "event_over!",
                   f.classified_message_ts,
                   f.importance_rate,
                   seen.untouched AS "untouched!"
            FROM email_thread_focus f
            JOIN email_threads t ON t.id = f.thread_id AND t.link_id = f.link_id
            LEFT JOIN LATERAL (
                SELECT COALESCE(m.internal_date_ts, m.created_at) AS at, m.id, m.is_sent
                FROM email_messages m
                WHERE m.thread_id = t.id
                  AND NOT m.is_draft
                  AND EXISTS (
                      SELECT 1 FROM email_message_mailbox_facts facts
                      WHERE facts.id = m.id AND facts.is_present AND NOT facts.in_trash
                  )
                ORDER BY COALESCE(m.internal_date_ts, m.created_at) DESC, m.id DESC
                LIMIT 1
            ) latest ON TRUE
            CROSS JOIN LATERAL (
                SELECT COALESCE(latest.is_sent, false) AS owner_latest,
                       COALESCE(
                           (latest.at, latest.id)
                               <= (f.classified_message_ts, f.classified_message_id),
                           false
                       ) AS untouched,
                       -- Dates count only with the write that stored them.
                       CASE WHEN f.dates_classified_at = f.classified_at THEN f.due_at END
                           AS due_at,
                       CASE WHEN f.dates_classified_at = f.classified_at THEN f.event_over_at END
                           AS event_over_at
            ) seen
            CROSS JOIN LATERAL (
                SELECT f.is_focus AND (t.is_signal OR f.pinned) AND NOT seen.owner_latest
                           AS earned,
                       f.awaiting_reply
                           AND t.inbox_visible
                           AND seen.owner_latest
                           AND COALESCE(latest.at <= $3, false) AS waited,
                       f.awaiting_reply
                           AND t.inbox_visible
                           AND seen.owner_latest
                           AND seen.untouched
                           AND COALESCE(seen.due_at <= $4, false) AS due_back,
                       t.inbox_visible
                           AND seen.untouched
                           AND COALESCE(f.calendar_hold_until > $4, false) AS calendar_held,
                       seen.untouched
                           AND COALESCE(COALESCE(f.calendar_hold_until, seen.event_over_at) <= $4, false)
                           AS event_over
            ) now_state
            WHERE f.thread_id = ANY($1)
              AND f.link_id IN (
                  SELECT el.id FROM email_links el WHERE el.macro_id = $2
                  UNION
                  SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = $2
              )
            "#,
            thread_ids,
            owner.as_ref(),
            waiting_before,
            now,
        )
        .fetch_all(&self.0)
        .await?;
        let span = tracing::Span::current();
        span.record("waiting", rows.iter().filter(|row| row.waited).count());
        span.record("due_back", rows.iter().filter(|row| row.due_back).count());
        span.record(
            "calendar_held",
            rows.iter().filter(|row| row.calendar_held).count(),
        );
        span.record(
            "event_over",
            rows.iter().filter(|row| row.event_over).count(),
        );
        span.record(
            "trending",
            rows.iter()
                .filter(|row| row.untouched && row.importance_rate != 0)
                .count(),
        );
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                // Calendar in Focus only ever means a change still ahead of its event.
                let category = if row.calendar_held {
                    FocusCategory::Calendar
                } else {
                    FocusCategory::from_str(&row.category)
                        .inspect_err(|_| {
                            tracing::warn!(thread_id = %row.thread_id, "unknown focus category stored");
                        })
                        .ok()?
                };
                // The rate judged the classified message, so newer mail stops it
                // before the worker gets to the thread.
                let rate = if row.untouched {
                    i8::try_from(row.importance_rate).unwrap_or(0)
                } else {
                    0
                };
                let importance = importance_at(
                    u8::try_from(row.importance.clamp(0, 100)).unwrap_or(0),
                    rate,
                    row.classified_message_ts,
                    now,
                );
                Some((
                    row.thread_id,
                    ThreadFocus {
                        is_focus: row.is_focus,
                        category,
                        importance,
                        needs_reply: row.needs_reply,
                        needs_follow_up: row.needs_follow_up,
                        classified_at: row.classified_at,
                        importance_trend: ImportanceTrend::of(rate, importance),
                        due_on: row.due_on,
                    },
                ))
            })
            .collect())
    }
}

/// The users other than its owner inbox `link_id` is linked to, sorted, each
/// once: a user can reach an inbox through more than one account. A malformed id
/// is left out, so one bad row never fails a read of many inboxes, and is never
/// quoted: a Macro user id holds an address.
fn delegates(link_id: Uuid, mut ids: Vec<String>) -> Vec<MacroUserIdStr<'static>> {
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| {
            MacroUserIdStr::try_from(id)
                .inspect_err(
                    |_| tracing::warn!(%link_id, "focus left out a malformed linked user id"),
                )
                .ok()
        })
        .collect()
}

#[cfg(test)]
mod test;
