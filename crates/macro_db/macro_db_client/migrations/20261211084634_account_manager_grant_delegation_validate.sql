-- Validates the CHECK the previous migration added NOT VALID, holding only
-- SHARE UPDATE EXCLUSIVE while it scans.
SET LOCAL lock_timeout = '5s';

ALTER TABLE account_manager_grants
    VALIDATE CONSTRAINT account_manager_grants_key_hash_only_active;
