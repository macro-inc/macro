SET LOCAL lock_timeout = '5s';

-- A membership is written before billing and other fallible admission steps.
-- Existing members, owners and restored memberships are already admitted.
ALTER TABLE team_user ADD COLUMN pending_admission_id uuid;

CREATE TABLE comms_team_support_channels (
    channel_id uuid PRIMARY KEY REFERENCES comms_channels(id) ON DELETE CASCADE,
    team_id uuid UNIQUE REFERENCES team(id) ON DELETE SET NULL,
    support_team_id uuid REFERENCES team(id) ON DELETE SET NULL,
    CHECK (team_id <> support_team_id)
);
CREATE INDEX comms_team_support_channels_support_idx
    ON comms_team_support_channels (support_team_id);

-- Follow the actual membership write, including compensation after a failed
-- removal. Lock against channel creation before looking up the team's links.
CREATE FUNCTION sync_team_support_participant() RETURNS trigger LANGUAGE plpgsql
-- One support team owns many links, while a customer team has only one.
SET plan_cache_mode = force_custom_plan AS $$
DECLARE
    participant text;
    roster uuid;
    eligible boolean;
BEGIN
    -- SSO can identify an agent after its domain join. Serialize that change
    -- with membership writes, even when the other row is not yet visible.
    IF TG_TABLE_NAME = 'User' THEN
        participant := NEW.id;
    ELSIF TG_OP = 'DELETE' THEN
        -- Cascading deletes already revoked the roster before deleting the
        -- team. Do not wait on a status change that is waiting for that team.
        IF NOT EXISTS (SELECT 1 FROM team WHERE id = OLD.team_id) THEN
            RETURN NULL;
        END IF;
        participant := OLD.user_id;
    ELSE
        participant := NEW.user_id;
    END IF;
    PERFORM pg_advisory_xact_lock(hashtextextended('team-support:' || participant, 0));

    IF TG_OP = 'DELETE' THEN
        roster := OLD.team_id;
        eligible := false;
    ELSE
        SELECT m.team_id, m.pending_admission_id IS NULL AND NOT u."isAgent"
        INTO roster, eligible
        FROM team_user m JOIN "User" u ON u.id = m.user_id
        WHERE m.user_id = participant;
        IF NOT FOUND THEN
            RETURN NULL;
        END IF;
    END IF;

    PERFORM id FROM team WHERE id = roster FOR KEY SHARE;
    IF eligible THEN
        INSERT INTO comms_channel_participants (channel_id, user_id, role)
        SELECT channel_id, participant, 'member'::comms_participant_role
        FROM comms_team_support_channels
        WHERE team_id = roster OR support_team_id = roster
        ON CONFLICT (channel_id, user_id) DO UPDATE
            SET left_at = NULL, joined_at = now()
            WHERE comms_channel_participants.left_at IS NOT NULL;
    ELSE
        UPDATE comms_channel_participants p SET left_at = now()
        FROM comms_team_support_channels s
        WHERE (s.team_id = roster OR s.support_team_id = roster)
          AND p.channel_id = s.channel_id AND p.user_id = participant AND p.left_at IS NULL;
    END IF;
    RETURN NULL;
END
$$;

CREATE TRIGGER team_support_participant
AFTER INSERT OR DELETE OR UPDATE OF pending_admission_id ON team_user
FOR EACH ROW EXECUTE FUNCTION sync_team_support_participant();

CREATE TRIGGER team_support_agent_status
AFTER UPDATE OF "isAgent" ON "User"
FOR EACH ROW WHEN (OLD."isAgent" IS DISTINCT FROM NEW."isAgent")
EXECUTE FUNCTION sync_team_support_participant();

-- The team cascade can clear the link before the team_user delete trigger runs.
CREATE FUNCTION leave_deleted_team_support_channels() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE comms_channel_participants p SET left_at = now()
    FROM comms_team_support_channels s, team_user m
    WHERE (s.team_id = OLD.id OR s.support_team_id = OLD.id)
      AND m.team_id = OLD.id AND p.channel_id = s.channel_id
      AND p.user_id = m.user_id AND p.left_at IS NULL;
    RETURN OLD;
END
$$;

CREATE TRIGGER leave_deleted_team_support_channels
BEFORE DELETE ON team FOR EACH ROW EXECUTE FUNCTION leave_deleted_team_support_channels();
