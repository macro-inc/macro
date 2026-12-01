-- Draft reply: each person's choice of the models that write reply drafts,
-- the reply drafts Macro wrote, so the app can mark them and never write a
-- second one for the same message, and each write Macro started.
-- The foreign keys briefly lock "User" and email_messages; fail rather than
-- queue writes.
SET LOCAL lock_timeout = '5s';

-- A NULL model means the free model, recorded but never billed.
CREATE TABLE email_draft_reply_settings (
    user_id TEXT PRIMARY KEY REFERENCES "User" (id) ON DELETE CASCADE,
    click_model TEXT,
    ahead_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    ahead_model TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- One row per reply draft Macro wrote, gone with the draft. At most one per
-- replied-to message: a retried or redelivered request can't write a second.
-- A discarded draft's row is replaced by the next draft to that message.
CREATE TABLE email_draft_reply_origins (
    draft_id UUID PRIMARY KEY REFERENCES email_messages (id) ON DELETE CASCADE,
    replying_to_id UUID NOT NULL UNIQUE,
    link_id UUID NOT NULL,
    user_id TEXT NOT NULL,
    trigger TEXT NOT NULL CHECK (trigger IN ('click', 'ahead')),
    model TEXT NOT NULL,
    opened_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- One row per write Macro started, kept when its draft is discarded. While it
-- runs it claims the replied-to message, so a second request neither writes
-- nor bills again; the daily cap on drafts written ahead of time counts these.
-- Rows past two days are pruned as the person's next write starts.
CREATE TABLE email_draft_reply_writes (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    replying_to_id UUID NOT NULL,
    trigger TEXT NOT NULL CHECK (trigger IN ('click', 'ahead')),
    started_at TIMESTAMPTZ NOT NULL,
    finished_at TIMESTAMPTZ
);

-- The write running for a message.
CREATE INDEX email_draft_reply_writes_running_idx
    ON email_draft_reply_writes (replying_to_id)
    WHERE finished_at IS NULL;

-- One person's recent writes: the daily cap's count and the prune.
CREATE INDEX email_draft_reply_writes_user_idx
    ON email_draft_reply_writes (user_id, started_at);
