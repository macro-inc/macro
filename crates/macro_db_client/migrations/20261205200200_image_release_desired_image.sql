-- Published guest images and the image each family of Macro computers
-- should run (owned by crates/hosted_runtimes, domain::image_admin). CI
-- publishes a release once its files are uploaded and sets it desired
-- through the teammates control plane; the harness's image convergence pass
-- upgrades every running computer of the family onto it. New tables only.

SET LOCAL lock_timeout = '5s';

-- An immutable image version (`macro-box-agent/2026-12-04a`), the commit it
-- is built from, and its files (name, SHA-256, size) in the image bucket.
-- Releases are never deleted: a desired image references one.
CREATE TABLE image_release (
    version TEXT PRIMARY KEY,
    source_sha TEXT NOT NULL CHECK (source_sha ~ '^[0-9a-f]{40}$'),
    files JSONB NOT NULL,
    published_by TEXT NOT NULL,
    published_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX image_release_published_at_idx ON image_release (published_at DESC);

-- Agent teammates' computers, or everyone else's.
CREATE TYPE image_family AS ENUM ('regular', 'agent');

-- At most one desired image per family; none until one is set.
CREATE TABLE desired_image (
    family image_family PRIMARY KEY,
    version TEXT NOT NULL REFERENCES image_release (version),
    set_by TEXT NOT NULL,
    set_at TIMESTAMPTZ NOT NULL
);
