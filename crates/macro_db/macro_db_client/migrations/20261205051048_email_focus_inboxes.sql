-- Focus: what the email focus worker has done for each inbox in the rollout,
-- so a restart picks up where it left off instead of filling and reading
-- every inbox again. One row per enrolled inbox (a few thousand at most),
-- written by the worker only. A row goes away when the worker finds its inbox
-- out of the rollout, and with its link.
-- The foreign key briefly locks email_links; fail rather than queue writes.
SET LOCAL lock_timeout = '5s';

CREATE TABLE email_focus_inboxes (
    link_id UUID PRIMARY KEY REFERENCES email_links (id) ON DELETE CASCADE,
    -- When the backfill finished the top of the Focus tab: its last few days.
    top_filled_at TIMESTAMPTZ,
    -- When the backfill finished the whole window; the sweep covers the inbox
    -- from then on.
    filled_at TIMESTAMPTZ,
    -- When the inbox's stale threads were last all read; due again a day on.
    full_read_at TIMESTAMPTZ,
    -- When the last read of the inbox's stale threads that got through began;
    -- the next sweep reads threads with mail since shortly before it.
    read_at TIMESTAMPTZ
);
