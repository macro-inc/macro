SET LOCAL lock_timeout = '1s';

-- A person's recording choices for the calls they own: channel calls they
-- start and meetings they organize. A missing row means the defaults:
-- recorded, and nobody asked to agree to it. `require_consent` asks everyone
-- else who joins to agree before their microphone, camera or screen is
-- published.
CREATE TABLE call_recording_settings (
    user_id text PRIMARY KEY REFERENCES "User"(id) ON DELETE CASCADE,
    recording_enabled boolean NOT NULL DEFAULT true,
    require_consent boolean NOT NULL DEFAULT false,
    updated_at timestamptz NOT NULL DEFAULT now()
);

-- The owner's choices when the call started. A change mid-call must not hide
-- a running recording from people who join later.
ALTER TABLE calls
    ADD COLUMN recording_enabled boolean NOT NULL DEFAULT true,
    ADD COLUMN require_consent boolean NOT NULL DEFAULT false;

-- Whether the archived call was recorded, so its record can say why it has
-- no recording, transcript or summary.
ALTER TABLE call_records
    ADD COLUMN recording_enabled boolean NOT NULL DEFAULT true;
