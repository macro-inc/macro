-- Schema first: archive-derived rows are populated only after every service
-- reads/writes provenance. Older writers must never see sourced rows.
SET LOCAL lock_timeout = '5s';
ALTER TABLE crm_blocked_domains ADD COLUMN archive_company_id UUID;
-- Fast constant default; no table rewrite. Old archives retain legacy restore.
ALTER TABLE crm_companies ADD COLUMN archive_preserves_email BOOLEAN NOT NULL DEFAULT FALSE;
