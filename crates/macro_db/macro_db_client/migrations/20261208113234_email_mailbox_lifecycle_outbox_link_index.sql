-- no-transaction

-- Covers every lifecycle prerequisite, including kinds older workers do not know.
CREATE INDEX CONCURRENTLY email_mailbox_lifecycle_outbox_link
    ON email_mailbox_lifecycle_outbox (link_id);
