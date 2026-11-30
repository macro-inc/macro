-- One row per artifact document: the database it keeps its own data in, where
-- it was remixed from, and whether its team's gallery lists it. Access to the
-- artifact's database follows the artifact as a form's database follows the
-- form (`crates/entity_access` database access queries).
-- The foreign keys briefly lock "Document" and databases against writes; keep this file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE artifacts (
    document_id text PRIMARY KEY REFERENCES "Document" (id) ON DELETE CASCADE,
    -- Null when the artifact keeps no data. Purging the database leaves the
    -- artifact without data rather than deleting it. UNIQUE: one artifact per
    -- database, and the index the database access queries join through.
    database_id uuid UNIQUE REFERENCES databases (id) ON DELETE SET NULL,
    -- The artifact and version this one was copied from. The origin may be
    -- deleted later; its version number stays as a record of the copy.
    remixed_from_document_id text REFERENCES "Document" (id) ON DELETE SET NULL,
    remixed_from_version integer,
    gallery boolean NOT NULL DEFAULT false,
    CONSTRAINT artifacts_remixed_from_version_positive CHECK (remixed_from_version > 0)
);

-- Deleting a document looks up the artifacts remixed from it.
CREATE INDEX artifacts_remixed_from_document_idx ON artifacts (remixed_from_document_id)
    WHERE remixed_from_document_id IS NOT NULL;
