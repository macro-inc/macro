-- Active account manager access expires: at an absolute time set from the
-- approval (renewable by the managed account), and when unused for a while.
-- `expires_at` stays the window of a pending request or unclaimed approval, so
-- its CHECK is untouched. All columns are nullable without a default, so adding
-- them rewrites nothing.
SET LOCAL lock_timeout = '3s';

ALTER TABLE account_manager_grants
    ADD COLUMN approved_at timestamptz,
    ADD COLUMN access_expires_at timestamptz,
    ADD COLUMN renewed_at timestamptz;

-- Access granted before expiry existed keeps working: the default 30 days from
-- now, and its idle clock starts now. One active row per pair at most, so this
-- touches few rows.
UPDATE account_manager_grants
SET access_expires_at = now() + interval '30 days',
    renewed_at = now()
WHERE status = 'active'
  AND access_expires_at IS NULL;
