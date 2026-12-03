-- The connected apps a person allowed an artifact's page to use as them. A
-- version that names another app asks again for that app before the page
-- calls it. A constant default adds the column without rewriting the table.
SET LOCAL lock_timeout = '3s';

ALTER TABLE artifact_viewer_consents
    ADD COLUMN apps text[] NOT NULL DEFAULT '{}';
