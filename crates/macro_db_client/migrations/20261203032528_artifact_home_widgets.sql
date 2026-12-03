-- Artifacts a person shows live on their own Home, as widgets. Personal: only
-- the person adds, changes or removes their own, and nobody sets them for
-- anyone else. A new, empty table; the foreign keys briefly lock "Document"
-- and "User" against writes, so keep this file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE artifact_home_widgets (
    -- The person whose Home shows it. Their widgets go with their account.
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    document_id text NOT NULL REFERENCES "Document" (id) ON DELETE CASCADE,
    -- Order on Home, lowest first; ties go to the one added first.
    position integer NOT NULL,
    -- The scene shown, as a document embed keeps it; NULL is the main page.
    scene text,
    -- Name to string, number or boolean, for the page's `macro.props`.
    props jsonb NOT NULL DEFAULT '{}'::jsonb,
    -- The page's last measured height in pixels, so Home reserves its slot
    -- while it loads; NULL until measured.
    height integer,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, document_id),
    CONSTRAINT artifact_home_widgets_props_object CHECK (jsonb_typeof(props) = 'object'),
    CONSTRAINT artifact_home_widgets_height_positive CHECK (height IS NULL OR height > 0)
);

-- Deleting a document finds its widgets.
CREATE INDEX artifact_home_widgets_document_idx ON artifact_home_widgets (document_id);
