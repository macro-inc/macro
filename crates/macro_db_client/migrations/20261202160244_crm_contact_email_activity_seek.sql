-- no-transaction
CREATE INDEX CONCURRENTLY crm_contact_emails_activity_email_id_idx
    ON crm_contact_emails (email, contact_id);
