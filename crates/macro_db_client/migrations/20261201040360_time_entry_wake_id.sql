-- The teammate wake a runtime entry measures; NULL on every other entry.
-- A nullable column without a default changes only the catalog.
SET LOCAL lock_timeout = '3s';

ALTER TABLE time_entry ADD COLUMN wake_id UUID;
