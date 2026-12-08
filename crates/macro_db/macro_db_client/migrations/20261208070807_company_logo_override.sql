-- Nullable and without a default: existing rows and writers keep automatic logos.
SET LOCAL lock_timeout = '5s';
SET LOCAL statement_timeout = '5s';
ALTER TABLE crm_companies ADD COLUMN custom_logo_file_id uuid;
