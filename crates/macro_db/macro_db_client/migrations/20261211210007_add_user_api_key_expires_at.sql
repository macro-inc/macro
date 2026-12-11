-- Add optional expiration timestamp to user API keys.
-- NULL means the key never expires (backwards-compatible with all existing rows).
SET LOCAL lock_timeout = '5s';

ALTER TABLE "UserApiKey"
    ADD COLUMN expires_at TIMESTAMPTZ;
