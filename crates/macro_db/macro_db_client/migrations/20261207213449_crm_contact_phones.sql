-- Phone values belong to a contact and disappear when that contact is deleted.
-- A shared line may belong to several people; only each person's values are unique.
SET LOCAL lock_timeout = '1s';
CREATE TABLE crm_contact_phones (
    contact_id UUID NOT NULL REFERENCES crm_contacts(id) ON DELETE CASCADE,
    phone TEXT NOT NULL CHECK (phone ~ '^[+][1-9][0-9]{6,14}$'),
    source TEXT NOT NULL CHECK (source IN ('manual', 'csv')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (contact_id, phone)
);
CREATE INDEX crm_contact_phones_phone_idx ON crm_contact_phones(phone);
