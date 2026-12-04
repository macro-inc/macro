-- What a person said about artifact pages: whether a page may act as them,
-- and which artifacts they pinned to the app's sidebar rail.
-- The foreign keys briefly lock "Document" and "User" against writes; keep this file short.
SET LOCAL lock_timeout = '3s';

-- A person's one-time consent to an artifact's page acting as them in Macro.
-- Asked once per artifact, not per version. Revoking keeps the row as the
-- record and a new grant adds another, as `agent_session_tool_standing_approval`
-- keeps approvals.
CREATE TABLE artifact_viewer_consents (
    -- A UUIDv7 made by the app.
    id uuid PRIMARY KEY,
    document_id text NOT NULL REFERENCES "Document" (id) ON DELETE CASCADE,
    -- The person who agreed. Their consents go with their account.
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    granted_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz,
    CONSTRAINT artifact_viewer_consents_revoked_after_granted
        CHECK (revoked_at IS NULL OR revoked_at >= granted_at)
);

-- At most one live consent per person and artifact, and the frame's lookup.
CREATE UNIQUE INDEX artifact_viewer_consents_live
    ON artifact_viewer_consents (document_id, user_id)
    WHERE revoked_at IS NULL;

-- Deleting a document or a person finds every consent row, revoked ones included.
CREATE INDEX artifact_viewer_consents_document_idx ON artifact_viewer_consents (document_id);
CREATE INDEX artifact_viewer_consents_user_idx ON artifact_viewer_consents (user_id);

-- Artifacts a person pinned to the outer rail, to open full screen like an
-- app. Kept on the server so they follow the person across devices.
CREATE TABLE artifact_rail_pins (
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    document_id text NOT NULL REFERENCES "Document" (id) ON DELETE CASCADE,
    pinned_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, document_id)
);

-- Deleting a document finds its pins.
CREATE INDEX artifact_rail_pins_document_idx ON artifact_rail_pins (document_id);
