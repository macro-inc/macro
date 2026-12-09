SET LOCAL lock_timeout = '1s';

-- A person's LinkedIn profile, set by hand or by an agent. The CRM service
-- stores it as https://www.linkedin.com/in/<slug> and rejects anything else.
ALTER TABLE crm_contacts
    ADD COLUMN linkedin_url text;
