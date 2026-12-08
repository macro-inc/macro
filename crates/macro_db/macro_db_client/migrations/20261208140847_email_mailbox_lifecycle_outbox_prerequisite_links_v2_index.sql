-- no-transaction
-- Excludes both gmail_history and gmail_history_batch from prerequisite lookups so
-- batched history bursts never enter this index; keep the v1 prerequisite index until
-- older builds are no longer deployed. If interrupted, drop the INVALID index
-- concurrently and re-run.
CREATE INDEX CONCURRENTLY email_mailbox_lifecycle_outbox_prerequisite_links_v2
    ON email_mailbox_lifecycle_outbox (link_id)
    WHERE ((payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')) IS FALSE
      AND (payload ->> 'kind') NOT IN ('delete_mailbox', 'gmail_backfill', 'access_removed');
