-- Validation scans hosted_runtime under SHARE UPDATE EXCLUSIVE, which does
-- not block its readers or writers; every value is still NULL.
SET LOCAL lock_timeout = '3s';

ALTER TABLE hosted_runtime VALIDATE CONSTRAINT hosted_runtime_runtime_channel_fkey;
ALTER TABLE hosted_runtime VALIDATE CONSTRAINT hosted_runtime_runtime_version_check;
