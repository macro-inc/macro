SET LOCAL lock_timeout = '5s';

ALTER TABLE team_crm_settings
    ADD COLUMN default_currency TEXT NOT NULL DEFAULT 'USD';

