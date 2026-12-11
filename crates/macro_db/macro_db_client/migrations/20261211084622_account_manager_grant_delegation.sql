-- Account managers act by delegation: the agent's own API key plus the grant
-- id. Approval activates a grant with no key of its own, so an active grant no
-- longer needs `key_hash`. A legacy manager key (`key_hash` set) still exists
-- only on an active grant, until the legacy keys are retired.
--
-- The old CHECK was created unnamed; Postgres named it
-- account_manager_grants_check1 (the second table-level CHECK). Dropping it by
-- that name fails loudly if it ever differs, rather than leaving it in place.
-- The next migration validates the new CHECK without the exclusive lock.
SET LOCAL lock_timeout = '5s';

ALTER TABLE account_manager_grants
    DROP CONSTRAINT account_manager_grants_check1;

ALTER TABLE account_manager_grants
    ADD CONSTRAINT account_manager_grants_key_hash_only_active
    CHECK (key_hash IS NULL OR status = 'active') NOT VALID;
