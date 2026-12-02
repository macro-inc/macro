-- Adding nullable and constant-default columns only rewrites the catalog, but
-- it takes an exclusive lock; don't queue behind a long transaction.
SET LOCAL lock_timeout = '5s';

-- When the mailbox index was last refreshed from the provider's listing, for
-- the team admins' view of an agent's mail: at most once a minute per agent,
-- claimed by a conditional update so replicas never refresh together. Null
-- until the first refresh.
ALTER TABLE agent_mailboxes ADD COLUMN index_refreshed_at TIMESTAMPTZ;

-- Whether a refresh has read every page the provider lists, so later ones
-- read only the newest page.
ALTER TABLE agent_mailboxes ADD COLUMN index_walked BOOLEAN NOT NULL DEFAULT FALSE;
