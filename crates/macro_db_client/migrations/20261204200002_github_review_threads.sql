-- Old writers omit these fields; existing PRs remain unknown until a complete fetch.
SET LOCAL lock_timeout = '5s';
ALTER TABLE github_pull_request
    ADD COLUMN review_threads jsonb,
    ADD COLUMN review_thread_comments jsonb,
    ADD COLUMN review_threads_observed_at timestamptz;

-- Delivery time is not provider event time. This durable queue coalesces invalidations.
CREATE TABLE github_review_thread_refresh (
    repository_id bigint NOT NULL,
    pull_number bigint NOT NULL,
    installation_id bigint NOT NULL,
    owner text NOT NULL,
    repo text NOT NULL,
    due_at timestamptz NOT NULL,
    requested_generation bigint NOT NULL DEFAULT 1,
    applied_generation bigint NOT NULL DEFAULT 0,
    event_count bigint NOT NULL DEFAULT 1,
    lease_token uuid,
    lease_until timestamptz,
    PRIMARY KEY (repository_id, pull_number),
    CHECK (repository_id > 0 AND pull_number > 0 AND installation_id > 0)
);
CREATE INDEX idx_github_review_thread_refresh_due
    ON github_review_thread_refresh (GREATEST(due_at, lease_until), repository_id, pull_number)
    WHERE requested_generation > applied_generation;
