-- A table view's display settings (pinned and hidden columns, row height,
-- stripes, footer calculations), apart from `layout` so a client that
-- rebuilds the layout keeps them. NULL means the defaults; no backfill.
-- A nullable column without a default changes only the catalog, so the
-- table is not rewritten.
SET LOCAL lock_timeout = '5s';

ALTER TABLE database_views ADD COLUMN display JSONB;
