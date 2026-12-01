-- A new, empty table; its foreign key briefly locks "Document" for writes.
SET LOCAL lock_timeout = '3s';

-- Immutable versions of an artifact document (a "Document" with file type
-- `artifact`). Each row is one published page: its files (path -> content
-- hash, size and type), its scenes, the runtime contract it pins and what it
-- declares. The served version is the highest number; restoring an old
-- version saves its files again as a new number, so rows are never updated.
-- Rows go with their document: permanent deletion cascades, and the delete
-- worker removes the version files under `artifacts/<document_id>/`.
CREATE TABLE artifact_versions (
    document_id text NOT NULL REFERENCES "Document"(id) ON DELETE CASCADE,
    number integer NOT NULL CHECK (number > 0),
    files jsonb NOT NULL,
    scenes jsonb NOT NULL,
    runtime text NOT NULL,
    declares jsonb NOT NULL,
    message text,
    user_id text NOT NULL,
    bot_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (document_id, number)
);
