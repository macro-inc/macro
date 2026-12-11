-- Who alone may see a private copy in the CRM Trash: the private record's
-- owner, or for a person under a private company, that company's. NULL for a
-- Team copy. Nullable without a default, so adding it rewrites nothing.
SET LOCAL lock_timeout = '5s';

ALTER TABLE crm_removed_records ADD COLUMN user_id TEXT;
