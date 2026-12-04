-- The items a person shows live on their own Home, as widgets: a document of
-- any kind (an artifact among them) or a database. Personal: only the person
-- adds, changes or removes their own. Replaces `artifact_home_widgets`, whose
-- rows are copied here; that table stays until no deployed code reads it. A
-- new table; the foreign keys briefly lock "Document", "User" and
-- database_entities against writes, so keep this file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE home_widgets (
    -- The person whose Home shows it. Their widgets go with their account.
    user_id text NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    -- Exactly one of these names the item; a widget goes with its item.
    document_id text REFERENCES "Document" (id) ON DELETE CASCADE,
    database_id uuid REFERENCES database_entities (database_id) ON DELETE CASCADE,
    -- The item's id whichever kind it is, so a person's widgets are keyed,
    -- reordered and removed by it.
    item_id text NOT NULL GENERATED ALWAYS AS (COALESCE(document_id, database_id::text)) STORED,
    -- Order on Home, lowest first; ties go to the one added first.
    position integer NOT NULL,
    -- An artifact's scene, as a document embed keeps it; NULL is the main
    -- page, and always NULL for any other item.
    scene text,
    -- An artifact's props, name to string, number or boolean, for the page's
    -- `macro.props`; empty for any other item.
    props jsonb NOT NULL DEFAULT '{}'::jsonb,
    -- The widget's last measured height in pixels, so Home reserves its slot
    -- while it loads; NULL until measured.
    height integer,
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, item_id),
    CONSTRAINT home_widgets_one_item CHECK (num_nonnulls(document_id, database_id) = 1),
    CONSTRAINT home_widgets_props_object CHECK (jsonb_typeof(props) = 'object'),
    CONSTRAINT home_widgets_height_positive CHECK (height IS NULL OR height > 0)
);

-- Deleting a document or a database finds its widgets.
CREATE INDEX home_widgets_document_idx ON home_widgets (document_id);
CREATE INDEX home_widgets_database_idx ON home_widgets (database_id);

INSERT INTO home_widgets (user_id, document_id, position, scene, props, height, added_at)
SELECT user_id, document_id, position, scene, props, height, added_at
FROM artifact_home_widgets
ON CONFLICT DO NOTHING;
