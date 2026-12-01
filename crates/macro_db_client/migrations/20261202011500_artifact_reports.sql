-- "Report this page" on an artifact's public link. Open reports wait for the
-- admins of the owner's team, who turn the link off or dismiss them. A report
-- names no reporter: visitors are anonymous.
-- The foreign keys briefly lock "Document" and team against writes; keep this
-- file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE artifact_reports (
    id uuid PRIMARY KEY,
    document_id text NOT NULL REFERENCES "Document" (id) ON DELETE CASCADE,
    -- The owner's team when the report was made, whose admins review it. A
    -- public link needs that team's switch, so a reported page has one.
    team_id uuid NOT NULL REFERENCES team (id) ON DELETE CASCADE,
    -- The version the visitor was shown.
    version integer NOT NULL CHECK (version > 0),
    reason text NOT NULL CHECK (char_length(reason) BETWEEN 1 AND 2000),
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Set when the link is turned off over it or it is dismissed.
    resolved_at timestamptz,
    resolved_by text
);

-- A team's queue, newest first. Resolved reports stay as the record and are
-- never read by it.
CREATE INDEX artifact_reports_open_by_team_idx ON artifact_reports (team_id, created_at DESC)
    WHERE resolved_at IS NULL;

-- An artifact's reports: its open ones are closed together, and deleting the
-- document cascades through this. Not partial, so the cascade uses it too.
CREATE INDEX artifact_reports_document_idx ON artifact_reports (document_id);

-- Deleting a team cascades through its reports, resolved ones too, which the
-- partial queue index above leaves out.
CREATE INDEX artifact_reports_team_idx ON artifact_reports (team_id);
