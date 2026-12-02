-- artifacts is new in this release and small: the added columns are nullable
-- or carry a constant default, so they take no rewrite, and the partial index
-- builds over the few rows waiting for a render.
SET LOCAL lock_timeout = '3s';

-- An artifact's preview: a picture of its current page, rendered on the
-- server, that the Artifacts page shows on its card. The image lives at
-- `artifacts/<document_id>/previews/<version>.webp` in the document bucket.
-- `preview_version` is the newest version rendered; null before the first.
ALTER TABLE artifacts ADD COLUMN preview_version integer;
-- When the last render finished, or the last one that gave up; a card asks
-- again once this is a day old.
ALTER TABLE artifacts ADD COLUMN preview_checked_at timestamptz;
-- When a render is due; null when none is. A renderer claims a due row by
-- pushing this out by its lease, so a render that dies is retried.
ALTER TABLE artifacts ADD COLUMN preview_due_at timestamptz;
-- Renders claimed since the last success or new request; the renderer gives
-- up at a few.
ALTER TABLE artifacts ADD COLUMN preview_attempts smallint NOT NULL DEFAULT 0;
ALTER TABLE artifacts
    ADD CONSTRAINT artifacts_preview_version_positive CHECK (preview_version > 0);
ALTER TABLE artifacts
    ADD CONSTRAINT artifacts_preview_attempts_not_negative CHECK (preview_attempts >= 0);

-- The renderer's queue: the rows with a render due, earliest first.
CREATE INDEX artifacts_preview_due_idx ON artifacts (preview_due_at)
    WHERE preview_due_at IS NOT NULL;
