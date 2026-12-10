-- A signature for one send-as alias of a connected inbox. The inbox's own
-- address keeps its signature in email_settings.signature; an alias without a
-- row here sends that inbox signature.
--
-- `email_address` is the alias's address in lower case, so a lookup by the
-- sender of an outgoing email matches however the provider capitalizes it.
--
-- The table is new and nothing here touches an existing table: the foreign key
-- to email_links comes in the next migration (NOT VALID) and is validated in
-- the one after, so this file locks nothing anyone uses.
CREATE TABLE email_alias_signatures (
    link_id uuid NOT NULL,
    email_address text NOT NULL CHECK (email_address = lower(email_address)),
    signature text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (link_id, email_address)
);
