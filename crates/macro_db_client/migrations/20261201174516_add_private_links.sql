-- Private links: `/app/l/<token>` opens `path` for a viewer who can see the
-- entity through Macro's own permissions. The row grants nothing; access is
-- checked on every open. Entities are polymorphic, so there is no foreign
-- key: a link to a deleted entity fails its access check and opens nothing,
-- and a link outlives its creator for the same reason.
CREATE TABLE private_links (
    token TEXT PRIMARY KEY,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    path TEXT NOT NULL CHECK (char_length(path) <= 2048),
    created_by TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    -- One link per entity and path, so copying the same link again returns it.
    CONSTRAINT private_links_target UNIQUE (entity_type, entity_id, path)
);
