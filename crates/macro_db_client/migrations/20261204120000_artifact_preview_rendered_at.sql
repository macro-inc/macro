-- artifacts is new in this release and small: the added column is nullable,
-- so it takes no rewrite.
SET LOCAL lock_timeout = '3s';

-- When the stored picture was last rendered, unlike `preview_checked_at`,
-- which a render that gave up also sets. A shared read withdrawn after it
-- means the picture shows rows nobody shares any more: it is not served,
-- and a new render is asked for.
ALTER TABLE artifacts ADD COLUMN preview_rendered_at timestamptz;
