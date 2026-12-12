-- An archived option keeps its row, so values that hold it still read its
-- name, group and color, but it is no longer offered for new values. Status
-- catalogs archive their options instead of deleting them. Adding a nullable
-- column without a default only touches the catalog.
SET LOCAL lock_timeout = '5s';

ALTER TABLE property_options ADD COLUMN archived_at TIMESTAMPTZ;
