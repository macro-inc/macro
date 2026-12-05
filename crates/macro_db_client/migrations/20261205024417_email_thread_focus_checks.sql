-- Focus checks: one row per thread the email focus worker looked at without
-- storing a classification for that mail (ruled out by its stale read, not
-- signal, nothing to classify, or refused by the classifier). The stale read
-- skips a thread whose check still matches it: same latest mail, signal and
-- inbox bits, and rule version, until `recheck_at`. Rows go away with their
-- thread, and threads go away with their link.
-- The foreign key briefly locks email_threads; fail rather than queue writes.
SET LOCAL lock_timeout = '5s';

CREATE TABLE email_thread_focus_checks (
    thread_id UUID PRIMARY KEY REFERENCES email_threads (id) ON DELETE CASCADE,
    -- The thread's latest mail either way when checked.
    checked_latest_at TIMESTAMPTZ NOT NULL,
    rule_version SMALLINT NOT NULL,
    is_signal BOOLEAN NOT NULL,
    inbox_visible BOOLEAN NOT NULL,
    outcome TEXT NOT NULL CHECK (
        outcome IN ('ruled_out', 'not_signal', 'missing', 'up_to_date', 'rejected')
    ),
    checked_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- When the thread is checked again even without new mail.
    recheck_at TIMESTAMPTZ NOT NULL
);
