-- Metadata-only defaults keep existing rows compatible with older workers.
SET LOCAL lock_timeout = '5s';
ALTER TABLE github_review_thread_refresh
    ADD COLUMN first_requested_at timestamptz NOT NULL DEFAULT CURRENT_TIMESTAMP,
    ADD COLUMN retry_not_before timestamptz NOT NULL DEFAULT '-infinity',
    ADD COLUMN attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN claimed_generation bigint,
    ADD COLUMN trace_id text;

ALTER TABLE github_pull_request
    ADD COLUMN review_threads_installation_id bigint,
    ADD COLUMN review_threads_publish_pending boolean NOT NULL DEFAULT false;
