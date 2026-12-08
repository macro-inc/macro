-- Distinct effective labels for the requested threads, visible to the reader.
--
-- Mirrors `email_effective_message_labels` while bounding every lookup by its
-- index key: each lateral subquery is fenced with `OFFSET 0` so Postgres cannot
-- flatten it into a hash join and sequentially scan `email_message_labels` on
-- wide thread lists, huge threads, or stale statistics. Probing
-- `email_pending_mailbox_state` once per message and resolving `email_labels`
-- and `email_mailbox_settings_work` after deduplicating `(thread_id, label_id)`
-- keeps per-message work minimal and preserves the `OFFSET 0` fence before the
-- reader's inbox check.
--
-- Any change to `email_effective_message_labels` must be mirrored here;
-- `test_labels_by_thread_ids_matches_effective_message_labels_view` pins
-- equivalence against the view.
SELECT
    l.id AS "id!",
    tl.thread_id AS "thread_id!",
    l.link_id AS "link_id!",
    l.provider_label_id AS "provider_label_id!",
    l.name AS "name!",
    l.created_at AS "created_at!",
    l.message_list_visibility AS "message_list_visibility!: _",
    l.label_list_visibility AS "label_list_visibility!: _",
    l.type AS "type_!: _"
FROM (
    SELECT DISTINCT m.thread_id, eff.label_id
    FROM (SELECT DISTINCT thread_id FROM UNNEST($1::uuid[]) AS ids(thread_id)) t
    CROSS JOIN LATERAL (
        SELECT m.id, m.thread_id, m.link_id
        FROM email_messages m
        WHERE m.thread_id = t.thread_id
        OFFSET 0
    ) m
    CROSS JOIN LATERAL (
        SELECT
            array_agg(p.attribute) FILTER (WHERE p.desired = 'true'::jsonb) AS added_attrs,
            array_agg(p.attribute) FILTER (WHERE p.desired IS DISTINCT FROM 'true'::jsonb) AS removed_attrs
        FROM email_pending_mailbox_state p
        WHERE p.message_id = m.id
          AND left(p.attribute, 4) = 'tag:'
        OFFSET 0
    ) pending
    CROSS JOIN LATERAL (
        SELECT ml.label_id
        FROM email_message_labels ml
        WHERE ml.message_id = m.id
          AND (
              pending.removed_attrs IS NULL
              OR NOT EXISTS (
                  SELECT 1
                  FROM email_labels l_obs
                  WHERE l_obs.id = ml.label_id
                    AND ('tag:' || l_obs.provider_label_id) = ANY(pending.removed_attrs)
              )
          )
        UNION ALL
        SELECT l_pend.id AS label_id
        FROM unnest(pending.added_attrs) AS added(attr)
        CROSS JOIN LATERAL (
            SELECT l_p.id
            FROM email_labels l_p
            WHERE l_p.link_id = m.link_id
              AND l_p.provider_label_id = substr(added.attr, 5)
            OFFSET 0
        ) l_pend
        OFFSET 0
    ) eff
    OFFSET 0
) tl
CROSS JOIN LATERAL (
    SELECT
        l.id,
        l.link_id,
        l.provider_label_id,
        l.name,
        l.created_at,
        l.message_list_visibility,
        l.label_list_visibility,
        l.type
    FROM email_labels l
    WHERE l.id = tl.label_id
    OFFSET 0
) l
LEFT JOIN LATERAL (
    SELECT 1 AS queued_delete
    FROM email_mailbox_settings_work w
    WHERE w.link_id = l.link_id
      AND w.kind = 'delete_label'
      AND w.resource_key = l.provider_label_id
      AND w.completed_revision < w.revision
    LIMIT 1
) del ON true
WHERE del.queued_delete IS NULL
  AND (
      l.type = 'System'
      OR (
          $2::text IS NOT NULL
          AND l.link_id = ANY(ARRAY(
              SELECT el.id FROM email_links el WHERE el.macro_id = $2::text
              UNION ALL
              SELECT mul.link_id FROM macro_user_links mul WHERE mul.primary_macro_id = $2::text
          ))
      )
  )
