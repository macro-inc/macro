use email_core::models::RawEmailRecipientScore;
use sqlx::PgPool;
use uuid::Uuid;

/// Compute bounded sent-mail recipient frecency scores across authorized
/// inboxes (`link_ids`).
///
/// Each inbox reads at most `per_link_message_limit` recent sent non-draft
/// messages within the 2-year decay horizon via backward index-only scan on
/// `idx_email_messages_link_id_sent_date`, probes `email_message_recipients_pkey`
/// via `LATERAL` (capped at 50 recipients per message), aggregates per
/// `contact_id` with a single `NOW()` decay anchor (keeping the top 2,000
/// contacts before probing `email_contacts_pkey` via `LATERAL`), and merges
/// across links with a single `HashAggregate` (30-day half-life; `To` = 1.0,
/// `Cc`/`Bcc` = 0.5).
#[tracing::instrument(
    err,
    skip(pool, link_ids, excluded_emails),
    fields(
        link_count = link_ids.len() as i64,
        per_link_message_limit = per_link_message_limit as i64,
        limit = limit as i64
    )
)]
pub(super) async fn recipient_scores_for_links(
    pool: &PgPool,
    link_ids: &[Uuid],
    excluded_emails: &[String],
    per_link_message_limit: usize,
    limit: usize,
) -> Result<Vec<RawEmailRecipientScore>, sqlx::Error> {
    if link_ids.is_empty() || limit == 0 || per_link_message_limit == 0 {
        return Ok(Vec::new());
    }
    let per_link_limit = i64::try_from(per_link_message_limit).unwrap_or(i64::MAX);
    let result_limit = i64::try_from(limit).unwrap_or(i64::MAX);

    let mut tx = pool.begin().await?;
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *tx)
        .await?;

    let rows = sqlx::query!(
        r#"
        WITH clock AS (
            SELECT
                NOW() - INTERVAL '2 years' AS horizon,
                EXTRACT(EPOCH FROM NOW()) * 1000.0 AS ref_ms
        ),
        recent_sent AS (
            SELECT
                m.id,
                GREATEST(
                    1.0::float8,
                    LEAST(
                        EXTRACT(EPOCH FROM m.internal_date_ts) * 1000.0,
                        clk.ref_ms + 86400000.0
                    )
                ) AS ts_ms
            FROM unnest($1::uuid[]) AS links(link_id)
            CROSS JOIN clock clk
            CROSS JOIN LATERAL (
                SELECT em.id, em.internal_date_ts
                FROM email_messages em
                WHERE em.link_id = links.link_id
                  AND em.is_sent
                  AND NOT em.is_draft
                  AND em.internal_date_ts >= clk.horizon
                ORDER BY em.internal_date_ts DESC
                LIMIT $3
            ) m
        ),
        per_contact AS (
            SELECT
                mr.contact_id,
                MAX(rs.ts_ms) AS max_ts_ms,
                SUM(
                    mr.weight * EXP(-LN(2.0) * (clk.ref_ms - rs.ts_ms) / 2592000000.0)
                ) AS decayed_sum
            FROM recent_sent rs
            CROSS JOIN clock clk
            CROSS JOIN LATERAL (
                SELECT
                    r.contact_id,
                    MAX(
                        CASE
                            WHEN r.recipient_type = 'TO' THEN 1.0::float8
                            ELSE 0.5::float8
                        END
                    ) AS weight
                FROM (
                    SELECT r0.contact_id, r0.recipient_type
                    FROM email_message_recipients r0
                    WHERE r0.message_id = rs.id
                    ORDER BY r0.contact_id, r0.recipient_type
                    LIMIT 50
                ) r
                GROUP BY r.contact_id
            ) mr
            GROUP BY mr.contact_id
            ORDER BY decayed_sum DESC
            LIMIT 2000
        )
        SELECT
            c.email AS "email!",
            GREATEST(
                1::bigint,
                ROUND(
                    clk.ref_ms + (2592000000.0 / LN(2.0)) * LN(SUM(pc.decayed_sum))
                )::bigint
            ) AS "frecency_ms!",
            ROUND(MAX(pc.max_ts_ms))::bigint AS "last_sent_ms!"
        FROM per_contact pc
        CROSS JOIN clock clk
        CROSS JOIN LATERAL (
            SELECT LOWER(ec.email_address) AS email
            FROM email_contacts ec
            WHERE ec.id = pc.contact_id
            LIMIT 1
        ) c
        WHERE c.email <> ALL($2::text[])
        GROUP BY c.email, clk.ref_ms
        HAVING SUM(pc.decayed_sum) > 0.0
        ORDER BY 2 DESC, 1 ASC
        LIMIT $4
        "#,
        link_ids,
        excluded_emails,
        per_link_limit,
        result_limit
    )
    .fetch_all(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(rows
        .into_iter()
        .map(|row| RawEmailRecipientScore {
            email: row.email,
            frecency_ms: row.frecency_ms,
            last_sent_ms: row.last_sent_ms,
        })
        .collect())
}
