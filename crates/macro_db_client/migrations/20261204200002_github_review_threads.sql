-- Existing PRs remain unknown until a complete inline fetch succeeds.
SET LOCAL lock_timeout = '5s';
ALTER TABLE github_pull_request
    ADD COLUMN review_threads jsonb,
    ADD COLUMN review_thread_comments jsonb,
    ADD COLUMN review_threads_fetched_at timestamptz,
    ADD COLUMN review_threads_installation_id bigint;
