SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5s';

-- Mailbox work this binary could not decode, left untouched for a binary that
-- can. One row per work item while it stays undecodable; a successful claim
-- removes it. Identity and counters only, never provider or user data.
CREATE TABLE email_mailbox_work_decode_deferrals (
    work TEXT NOT NULL CHECK (work IN ('commands', 'drafts', 'projection')),
    work_id UUID NOT NULL,
    link_id UUID NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
    deferrals INTEGER NOT NULL DEFAULT 1 CHECK (deferrals > 0),
    first_deferred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_deferred_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (work, work_id)
);
CREATE INDEX email_mailbox_work_decode_deferrals_link
    ON email_mailbox_work_decode_deferrals (link_id);
