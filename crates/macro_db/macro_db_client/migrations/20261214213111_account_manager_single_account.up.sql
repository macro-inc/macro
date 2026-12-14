-- Single-account managers. An agent teammate manages at most one account, and
-- its own account can't be managed, unless its owner or a team admin turns on
-- multiple account management for it, which allows both. A single-account
-- manager may manage a multi-account manager's account.
--
-- A grant is open while it is active (lapsed or not: the managed side can
-- renew it) or pending/approved and unexpired: the account_manager crate's
-- `pg_account_manager_repo` counts the same way. Both rules hold in the
-- database: grants and the setting change only under the agents' team_agents
-- row locks, so two approvals racing can't give a single-account manager two
-- accounts.
--
-- team_agents and account_manager_grants hold one row per agent teammate and
-- a handful per agent-person pair: the backfill and the trigger scans are
-- small.
SET LOCAL lock_timeout = '5s';

-- A constant default: catalog-only, and deployed writers still insert.
ALTER TABLE public.team_agents
    ADD COLUMN multiple_account_management boolean NOT NULL DEFAULT false;

-- Who changed an agent's account management setting, and when. Append-only
-- and without foreign keys, like account_manager_grant_events, so it outlives
-- the accounts; accounts are recorded by "User".macro_user_id, never the
-- Macro user id (an email).
CREATE TABLE public.account_manager_setting_events (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    agent_account_id uuid NOT NULL,
    kind text NOT NULL CHECK (
        kind IN ('multipleAccountManagementOn', 'multipleAccountManagementOff')
    ),
    -- NULL when nobody did (this migration keeping an agent's grants working).
    actor_account_id uuid,
    -- ActorCredential: 'session', 'user_api_key', ..., or 'system'.
    actor_credential text NOT NULL,
    occurred_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX account_manager_setting_events_agent
    ON public.account_manager_setting_events (agent_account_id, occurred_at, id);

-- Grants made before the rule keep working: an agent that already manages
-- more than one account, or whose own account is managed, gets the setting
-- on, recorded as the system's change.
WITH open_grants AS (
    SELECT managed_user_id, manager_user_id
    FROM account_manager_grants
    WHERE status = 'active'
       OR (status IN ('pending', 'approved') AND expires_at > now())
),
grandfathered AS (
    SELECT manager_user_id AS user_id
    FROM open_grants
    GROUP BY manager_user_id
    HAVING count(DISTINCT managed_user_id) > 1
    UNION
    SELECT managed_user_id
    FROM open_grants
),
enabled AS (
    UPDATE team_agents ta
    SET multiple_account_management = true
    FROM grandfathered g
    WHERE ta.user_id = g.user_id
    RETURNING ta.user_id
),
recorded AS (
    INSERT INTO account_manager_setting_events (agent_account_id, kind, actor_credential)
    SELECT u.macro_user_id, 'multipleAccountManagementOn', 'system'
    FROM enabled e
    JOIN "User" u ON u.id = e.user_id
    RETURNING 1
)
SELECT count(*) FROM recorded;

-- Refuses a grant becoming open (asked for, approved, accepted) that would
-- break either rule. Locks both agents' team_agents rows in a fixed order
-- first: a concurrent grant for the same manager, or a change of either
-- agent's setting, waits, and each statement below then reads what it
-- committed.
CREATE FUNCTION account_manager_grants_enforce_single_account() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
    manager_multiple boolean;
    managed_multiple boolean;
BEGIN
    -- A request or approval that is already lapsed holds no account.
    IF NEW.status <> 'active' AND NEW.expires_at <= now() THEN
        RETURN NEW;
    END IF;

    PERFORM 1
    FROM team_agents
    WHERE user_id IN (NEW.manager_user_id, NEW.managed_user_id)
    ORDER BY user_id
    FOR UPDATE;

    SELECT multiple_account_management INTO managed_multiple
    FROM team_agents WHERE user_id = NEW.managed_user_id;
    IF managed_multiple IS NOT NULL AND NOT managed_multiple THEN
        RAISE EXCEPTION 'a single-account manager''s account cannot be managed'
            USING ERRCODE = 'check_violation',
                  CONSTRAINT = 'account_manager_managed_single_account',
                  TABLE = 'account_manager_grants';
    END IF;

    SELECT multiple_account_management INTO manager_multiple
    FROM team_agents WHERE user_id = NEW.manager_user_id;
    IF NOT COALESCE(manager_multiple, false) AND EXISTS (
        SELECT 1
        FROM account_manager_grants g
        WHERE g.manager_user_id = NEW.manager_user_id
          AND g.managed_user_id <> NEW.managed_user_id
          AND g.id <> NEW.id
          AND (g.status = 'active'
               OR (g.status IN ('pending', 'approved') AND g.expires_at > now()))
    ) THEN
        RAISE EXCEPTION 'a single-account manager manages only one account'
            USING ERRCODE = 'check_violation',
                  CONSTRAINT = 'account_manager_single_account',
                  TABLE = 'account_manager_grants';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER account_manager_grants_single_account
    BEFORE INSERT OR UPDATE OF status, managed_user_id, manager_user_id
    ON account_manager_grants
    FOR EACH ROW
    WHEN (NEW.status IN ('pending', 'approved', 'active'))
    EXECUTE FUNCTION account_manager_grants_enforce_single_account();

-- Refuses turning the setting off while the agent manages more than one
-- account or its own account is managed. The UPDATE holds the agent's row, so
-- no grant for it can open meanwhile.
CREATE FUNCTION team_agents_enforce_single_account() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    IF (
        SELECT count(DISTINCT g.managed_user_id)
        FROM account_manager_grants g
        WHERE g.manager_user_id = NEW.user_id
          AND (g.status = 'active'
               OR (g.status IN ('pending', 'approved') AND g.expires_at > now()))
    ) > 1 OR EXISTS (
        SELECT 1
        FROM account_manager_grants g
        WHERE g.managed_user_id = NEW.user_id
          AND (g.status = 'active'
               OR (g.status IN ('pending', 'approved') AND g.expires_at > now()))
    ) THEN
        RAISE EXCEPTION 'multiple account management is in use'
            USING ERRCODE = 'check_violation',
                  CONSTRAINT = 'account_manager_multiple_in_use',
                  TABLE = 'team_agents';
    END IF;

    RETURN NEW;
END;
$$;

CREATE TRIGGER team_agents_single_account
    BEFORE UPDATE OF multiple_account_management
    ON team_agents
    FOR EACH ROW
    WHEN (OLD.multiple_account_management AND NOT NEW.multiple_account_management)
    EXECUTE FUNCTION team_agents_enforce_single_account();
