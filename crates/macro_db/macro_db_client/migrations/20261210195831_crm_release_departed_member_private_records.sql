-- Creating the triggers briefly blocks writes to team_user and "User".
SET LOCAL lock_timeout = '5s';

-- Workers take source events in id order, and the application writes UUIDv7
-- ids; uuidv7() needs PostgreSQL 18.
CREATE FUNCTION crm_email_policy_event_id() RETURNS UUID LANGUAGE SQL VOLATILE AS $$
    SELECT encode(set_byte(set_byte(bytes, 6, (get_byte(bytes, 6) & 15) | 112),
        8, (get_byte(bytes, 8) & 63) | 128), 'hex')::uuid
    FROM (SELECT overlay(gen_random_bytes(16) placing
        decode(lpad(to_hex((extract(epoch FROM clock_timestamp()) * 1000)::bigint), 12, '0'), 'hex')
        FROM 1 FOR 6) AS bytes) random;
$$;

-- One coarse team event for a bulk change: the team's sharing-rule previews go
-- stale, and when any rule names a record, every consent owner's rules are
-- checked again. The Rust writers and the trigger below share this statement.
CREATE FUNCTION crm_email_policy_reconcile_team(crm_team UUID, trace TEXT)
RETURNS BOOLEAN LANGUAGE SQL VOLATILE AS $$
    WITH invalidated AS (
        UPDATE crm_email_policy_previews SET status = 'stale' WHERE team_id = crm_team
          AND request_hash IS NOT NULL AND status IN ('pending', 'running', 'complete', 'partial')
    ), recorded AS (
        INSERT INTO crm_email_policy_source_events (event_id, team_id, source_kind, source_id, traceparent)
        SELECT crm_email_policy_event_id(), crm_team, 'team', crm_team, trace
        WHERE COALESCE((SELECT TRUE FROM crm_email_rule_contacts WHERE team_id = crm_team
                ORDER BY user_id, revision, contact_id LIMIT 1), FALSE)
           OR COALESCE((SELECT TRUE FROM crm_email_rule_companies WHERE team_id = crm_team
                ORDER BY user_id, revision, company_id LIMIT 1), FALSE)
        RETURNING 1
    )
    SELECT EXISTS (SELECT 1 FROM recorded)
$$;

-- A member's private companies and people become Team when their membership
-- ends, in the transaction that ends it. Removal, leaving, account deletion
-- and the profile's cascade all delete the team_user row, and nothing after
-- that delete is transactional; a private record left with a former member
-- would be visible to no one and would block deleting their account. A team
-- being deleted takes its CRM with it, so its rows are left alone.
--
-- It runs before the row goes, so it takes the records (in id order,
-- companies first) and then the team's previews before the delete cascades
-- into the member's own previews: the order every CRM writer takes them in,
-- after its team_user row. Writers take their advisory locks before that
-- row, which this delete already holds, so the trigger takes none.
CREATE FUNCTION crm_release_departed_member_records() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
DECLARE
    released BOOLEAN;
BEGIN
    IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
        RETURN OLD;
    END IF;
    PERFORM 1 FROM crm_companies
    WHERE team_id = OLD.team_id AND visibility = 'private' AND user_id = OLD.user_id
    ORDER BY id FOR UPDATE;
    UPDATE crm_companies SET visibility = 'team', user_id = NULL
    WHERE team_id = OLD.team_id AND visibility = 'private' AND user_id = OLD.user_id;
    released := FOUND;
    PERFORM 1 FROM crm_contacts
    WHERE team_id = OLD.team_id AND visibility = 'private' AND user_id = OLD.user_id
    ORDER BY id FOR UPDATE;
    UPDATE crm_contacts SET visibility = 'team', user_id = NULL
    WHERE team_id = OLD.team_id AND visibility = 'private' AND user_id = OLD.user_id;
    IF released OR FOUND THEN
        PERFORM crm_email_policy_reconcile_team(OLD.team_id, NULL);
    END IF;
    RETURN OLD;
END;
$$;

CREATE TRIGGER team_user_release_private_crm_records
BEFORE DELETE ON team_user
FOR EACH ROW EXECUTE FUNCTION crm_release_departed_member_records();

-- Deleting an account ends its memberships first, through the trigger above.
-- Postgres runs the "User" foreign-key actions in trigger-name order, which
-- follows constraint OIDs, so the owner columns' check could otherwise run
-- before the team_user cascade has released the records.
CREATE FUNCTION crm_release_deleted_account_records() RETURNS TRIGGER
LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM team_user WHERE user_id = OLD.id;
    RETURN OLD;
END;
$$;

CREATE TRIGGER user_release_private_crm_records
BEFORE DELETE ON "User"
FOR EACH ROW EXECUTE FUNCTION crm_release_deleted_account_records();
