-- New, empty tables; the foreign key to "Document" briefly locks it for writes.
SET LOCAL lock_timeout = '3s';

-- An artifact owner's approvals. A shared read is one saved query whose
-- answer everyone who can open the artifact sees, run with the approver's
-- access. A changed or withdrawn approval revokes its row and, for a change,
-- adds a new one: revoked rows stay as the audit trail, and at most one row
-- per artifact and name is live. Channel sharing reads the live rows to keep
-- an artifact that shares data passed on by its owner alone.
CREATE TABLE artifact_grants (
    id uuid PRIMARY KEY,
    document_id text NOT NULL REFERENCES "Document"(id) ON DELETE CASCADE,
    -- The key the page asks for.
    name text NOT NULL,
    kind text NOT NULL,
    -- The saved query, for a shared read. No foreign key: saved queries are
    -- immutable, and a grant outlives nothing it needs.
    target_id uuid,
    -- The database the saved query reads, fixed with it; the refresh consumer
    -- and the database's share dialog find grants by it.
    database_id uuid,
    -- Fixed parameters and whether the result is frozen.
    config jsonb NOT NULL,
    -- The recorded owner who approved; a shared read runs with their access.
    approved_by text NOT NULL,
    -- The approver's team at approval; the read stops when they leave it.
    team_id uuid,
    approved_at timestamptz NOT NULL,
    revoked_at timestamptz,
    -- Why it stopped: revoked, replaced, access_lost, left_team or database_deleted.
    revoked_reason text,
    CONSTRAINT artifact_grants_kind_check CHECK (kind IN ('shared_read')),
    CONSTRAINT artifact_grants_shared_read_target CHECK (
        kind <> 'shared_read' OR (target_id IS NOT NULL AND database_id IS NOT NULL)
    ),
    CONSTRAINT artifact_grants_revoked_pair CHECK ((revoked_at IS NULL) = (revoked_reason IS NULL))
);

CREATE UNIQUE INDEX artifact_grants_live_name ON artifact_grants (document_id, name)
    WHERE revoked_at IS NULL;
-- Deleting a document checks its grants, revoked ones included.
CREATE INDEX artifact_grants_document ON artifact_grants (document_id);
-- The refresh consumer, a deleted database and the database's share dialog
-- find live grants by the database they read.
CREATE INDEX artifact_grants_live_database ON artifact_grants (database_id)
    WHERE revoked_at IS NULL;

-- The stored answer of each live shared read, the only thing served: a page
-- never runs a query per viewer. A frozen read is due only for its approver's
-- access check and never re-run. A revoked grant's result is deleted with the
-- revocation.
CREATE TABLE artifact_shared_results (
    grant_id uuid PRIMARY KEY REFERENCES artifact_grants(id) ON DELETE CASCADE,
    result jsonb NOT NULL,
    row_count integer NOT NULL CHECK (row_count >= 0),
    refreshed_at timestamptz NOT NULL,
    -- When the next refresh (or, for a frozen read, access check) is due: on
    -- the schedule, or now after its database changed.
    refresh_due_at timestamptz,
    -- A refresher's lease, so replicas never run one read twice at once.
    claimed_until timestamptz
);

CREATE INDEX artifact_shared_results_due ON artifact_shared_results (refresh_due_at)
    WHERE refresh_due_at IS NOT NULL;
