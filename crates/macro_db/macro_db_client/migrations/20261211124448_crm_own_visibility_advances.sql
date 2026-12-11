SET LOCAL lock_timeout = '5s';

ALTER TABLE team_user ADD COLUMN crm_own_visibility_advances bigint NOT NULL DEFAULT 0;
