SET LOCAL lock_timeout = '1s';

-- One durable refresh/reindex cursor per label. Existing workers do not claim
-- this table, so it is safe to add before rolling out the new worker.
CREATE TABLE email_label_refresh_work (
    label_id UUID PRIMARY KEY REFERENCES email_labels(id) ON DELETE CASCADE,
    link_id UUID NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
    provider_label_id TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    traceparent TEXT,
    sync_generation BIGINT NOT NULL,
    grant_generation BIGINT NOT NULL,
    revision BIGINT NOT NULL DEFAULT 1,
    -- Failed turns in a row; each doubles the retry delay, up to an hour.
    attempts INT NOT NULL DEFAULT 0,
    refresh_catalog BOOLEAN NOT NULL DEFAULT true,
    after_message_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    next_run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    lease_id UUID,
    lease_until TIMESTAMPTZ
);
CREATE INDEX email_label_refresh_work_due ON email_label_refresh_work(next_run_at, label_id);
CREATE INDEX email_label_refresh_work_link ON email_label_refresh_work(link_id);
