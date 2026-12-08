SET LOCAL lock_timeout = '5s';

-- Nullable metadata avoids a rewrite. The trigger fills old and new writers;
-- existing rows are backfilled before this check is validated separately.
ALTER TABLE crm_contact_emails
    ADD COLUMN team_id UUID,
    ADD CONSTRAINT crm_contact_emails_team_id_not_null
        CHECK (team_id IS NOT NULL) NOT VALID;

CREATE FUNCTION crm_contact_emails_fill_team_id() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    -- Contact teams do not change in the deployed writers. Alias merges do
    -- change contact_id, so derive the scope again on every alias write.
    SELECT team_id INTO NEW.team_id FROM crm_contacts WHERE id = NEW.contact_id;
    RETURN NEW;
END $$;

CREATE TRIGGER crm_contact_emails_fill_team_id
    BEFORE INSERT OR UPDATE ON crm_contact_emails
    FOR EACH ROW EXECUTE FUNCTION crm_contact_emails_fill_team_id();

-- The separate, nontransactional CALL commits every page. A failed page leaves
-- earlier pages complete; retrying starts from the beginning and skips filled
-- rows. Scan all keys so a retry never scans an unbounded run of filled rows
-- while searching for the next NULL.
CREATE PROCEDURE crm_backfill_contact_email_teams()
LANGUAGE plpgsql AS $$
DECLARE
    cursor_contact UUID := '00000000-0000-0000-0000-000000000000';
    cursor_email TEXT := '';
    next_contact UUID;
    next_email TEXT;
BEGIN
    LOOP
        PERFORM set_config('lock_timeout', '2s', true);
        WITH page AS MATERIALIZED (
            SELECT ctid AS row_id, contact_id, email
            FROM crm_contact_emails
            WHERE (contact_id, email) > (cursor_contact, cursor_email)
            ORDER BY contact_id, email
            LIMIT 1000
        ), filled AS (
            UPDATE crm_contact_emails address
            SET team_id = contact.team_id
            FROM page
            CROSS JOIN LATERAL (
                SELECT team_id FROM crm_contacts
                WHERE id = page.contact_id
                OFFSET 0
            ) contact
            WHERE address.ctid = page.row_id AND address.team_id IS NULL
        )
        SELECT contact_id, email INTO next_contact, next_email
        FROM page ORDER BY contact_id DESC, email DESC LIMIT 1;

        IF NOT FOUND THEN
            EXIT;
        END IF;
        cursor_contact := next_contact;
        cursor_email := next_email;
        COMMIT;
    END LOOP;
END $$;
