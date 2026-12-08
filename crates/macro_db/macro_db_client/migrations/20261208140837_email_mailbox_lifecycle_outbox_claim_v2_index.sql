-- no-transaction
-- Covers both legacy per-message gmail_history rows and batched gmail_history_batch
-- rows in the low-priority claim partition; keep email_mailbox_lifecycle_outbox_claim
-- until older builds are no longer deployed. If interrupted, drop the INVALID index
-- concurrently and re-run.
CREATE INDEX CONCURRENTLY email_mailbox_lifecycle_outbox_claim_v2
    ON email_mailbox_lifecycle_outbox (
        ((payload ->> 'kind') IN ('gmail_history', 'gmail_history_batch')),
        available_at,
        id
    );
