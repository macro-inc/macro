-- no-transaction
CREATE INDEX CONCURRENTLY crm_contacts_private_owner_idx
    ON crm_contacts (user_id) WHERE user_id IS NOT NULL;
