-- The commands the harness sends a teammate guest daemon, by envelope id, so
-- whichever replica holds the guest's socket when the outcome arrives records
-- it, and a waiter on any replica reads it. Never the command itself: it can
-- carry credentials or a presigned URL, and the sender rebuilds it to retry.
-- New and empty; its foreign key takes SHARE ROW EXCLUSIVE on `hosted_runtime`
-- briefly, so wait for it no longer than this rather than queue writers.
SET LOCAL lock_timeout = '3s';

-- `capability` is the command's protocol name (`runtimeUpdate`). A retry with
-- the same id renews `sent_at`, `deadline_ms` and `traceparent` until the
-- outcome lands; the first outcome is kept, a replayed one changes nothing.
-- `acked_at` is when the harness first acked it. Rows go with the computer.
CREATE TABLE hosted_runtime_guest_command (
    id UUID PRIMARY KEY,
    computer_id UUID NOT NULL REFERENCES hosted_runtime (id) ON DELETE CASCADE,
    capability TEXT NOT NULL,
    deadline_ms BIGINT NOT NULL CHECK (deadline_ms >= 0),
    traceparent TEXT,
    sent_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_progress_at TIMESTAMPTZ,
    outcome JSONB,
    outcome_at TIMESTAMPTZ,
    acked_at TIMESTAMPTZ,
    CHECK ((outcome IS NULL) = (outcome_at IS NULL))
);

-- A computer's commands still without an outcome (the settlement check), and
-- the foreign key's cascade from `hosted_runtime`.
CREATE INDEX hosted_runtime_guest_command_computer_idx
    ON hosted_runtime_guest_command (computer_id, outcome_at);
