-- Draft reply: each person's choice of the models that write reply drafts,
-- and the reply drafts Macro wrote, so the app can mark them and never write a
-- second one for the same message.
-- The foreign key briefly locks email_messages; fail rather than queue writes.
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

-- The daily cap on drafts written ahead of time counts one person's recent rows.
CREATE INDEX email_draft_reply_origins_ahead_idx
    ON email_draft_reply_origins (user_id, created_at)
    WHERE trigger = 'ahead';
