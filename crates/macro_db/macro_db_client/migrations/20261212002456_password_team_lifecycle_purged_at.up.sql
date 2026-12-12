-- When a closed team's vault was erased and its metadata purged. A retried team
-- deletion finds the purge finished and needs nothing from the vault provider:
-- the closed-team fence alone cannot say whether erasure completed.
SET LOCAL lock_timeout = '5s';
ALTER TABLE password_team_lifecycle ADD COLUMN purged_at timestamptz;
