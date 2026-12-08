SET LOCAL lock_timeout = '5s';

-- Nullable metadata avoids a table rewrite. The trigger fills old and new
-- writers; existing rows are backfilled in committed 1,000-row keyset pages
-- before this check is validated separately.
ALTER TABLE crm_contact_sources
    ADD COLUMN team_id UUID,
    ADD CONSTRAINT crm_contact_sources_team_id_not_null
        CHECK (team_id IS NOT NULL) NOT VALID;

CREATE FUNCTION crm_contact_sources_fill_team_id() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    -- Contact teams do not change in deployed writers. Contact merges reassign
    -- contact_id, so derive the team scope again on every write.
    SELECT team_id INTO NEW.team_id FROM crm_contacts WHERE id = NEW.contact_id;
    RETURN NEW;
END $$;

CREATE TRIGGER crm_contact_sources_fill_team_id
    BEFORE INSERT OR UPDATE ON crm_contact_sources
    FOR EACH ROW EXECUTE FUNCTION crm_contact_sources_fill_team_id();

-- The separate, nontransactional CALL commits every page. A failed page leaves
-- earlier pages complete; retrying starts from the beginning and skips filled
-- rows. Scan all keys so a retry never scans an unbounded run of filled rows
-- while searching for the next NULL.
CREATE PROCEDURE crm_backfill_contact_source_teams()
LANGUAGE plpgsql AS $$
DECLARE
    cursor_contact UUID := '00000000-0000-0000-0000-000000000000';
    cursor_link UUID := '00000000-0000-0000-0000-000000000000';
    has_cursor BOOLEAN := FALSE;
    next_contact UUID;
    next_link UUID;
BEGIN
    LOOP
        PERFORM set_config('lock_timeout', '2s', true);
        WITH page AS MATERIALIZED (
            SELECT ctid AS row_id, contact_id, link_id
            FROM crm_contact_sources
            WHERE (contact_id, link_id) >= (cursor_contact, cursor_link)
              AND (NOT has_cursor OR (contact_id, link_id) > (cursor_contact, cursor_link))
            ORDER BY contact_id, link_id
            LIMIT 1000
        ), filled AS (
            UPDATE crm_contact_sources src
            SET team_id = contact.team_id
            FROM page
            CROSS JOIN LATERAL (
                SELECT team_id FROM crm_contacts
                WHERE id = page.contact_id
                OFFSET 0
            ) contact
            WHERE src.ctid = page.row_id AND src.team_id IS NULL
        )
        SELECT contact_id, link_id INTO next_contact, next_link
        FROM page ORDER BY contact_id DESC, link_id DESC LIMIT 1;

        IF NOT FOUND THEN
            EXIT;
        END IF;
        cursor_contact := next_contact;
        cursor_link := next_link;
        has_cursor := TRUE;
        COMMIT;
    END LOOP;
END $$;
