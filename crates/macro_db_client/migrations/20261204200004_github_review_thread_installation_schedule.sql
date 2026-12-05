-- Both queue tables are introduced by this PR; no deployed queue is indexed in place.
SET LOCAL lock_timeout = '5s';
CREATE TABLE github_review_thread_schedule (
    installation_id bigint PRIMARY KEY CHECK (installation_id > 0),
    next_due_at timestamptz NOT NULL,
    retry_not_before timestamptz NOT NULL DEFAULT '-infinity'
);
CREATE INDEX idx_github_review_thread_schedule_due
    ON github_review_thread_schedule (GREATEST(next_due_at, retry_not_before), installation_id);
CREATE INDEX idx_github_review_thread_refresh_installation_due
    ON github_review_thread_refresh (installation_id, GREATEST(due_at, lease_until), repository_id, pull_number)
    WHERE requested_generation > applied_generation;

INSERT INTO github_review_thread_schedule (installation_id, next_due_at)
SELECT installation_id, min(GREATEST(due_at, lease_until))
FROM github_review_thread_refresh
WHERE requested_generation > applied_generation
GROUP BY installation_id;
