SET LOCAL lock_timeout = '1s';

-- A person's role at their company (Owner, Head of Sales), set by hand or by
-- an agent. The CRM service trims it and rejects blank or overlong text.
ALTER TABLE crm_contacts
    ADD COLUMN role text;
