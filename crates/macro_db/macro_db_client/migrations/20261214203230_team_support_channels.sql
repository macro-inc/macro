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
BEGIN
    IF TG_OP = 'DELETE' THEN
        PERFORM id FROM team WHERE id = OLD.team_id FOR KEY SHARE;
        UPDATE comms_channel_participants p SET left_at = now()
        FROM comms_team_support_channels s
        WHERE (s.team_id = OLD.team_id OR s.support_team_id = OLD.team_id)
          AND p.channel_id = s.channel_id AND p.user_id = OLD.user_id AND p.left_at IS NULL;
    ELSIF NEW.pending_admission_id IS NULL AND EXISTS (
        SELECT 1 FROM "User" WHERE id = NEW.user_id AND NOT "isAgent"
    ) THEN
        PERFORM id FROM team WHERE id = NEW.team_id FOR KEY SHARE;
        INSERT INTO comms_channel_participants (channel_id, user_id, role)
        SELECT channel_id, NEW.user_id, 'member'::comms_participant_role
        FROM comms_team_support_channels
        WHERE team_id = NEW.team_id OR support_team_id = NEW.team_id
        ON CONFLICT (channel_id, user_id) DO UPDATE
            SET left_at = NULL, joined_at = now()
            WHERE comms_channel_participants.left_at IS NOT NULL;
    END IF;
    RETURN NULL;
END
$$;

CREATE TRIGGER team_support_participant
AFTER INSERT OR DELETE OR UPDATE OF pending_admission_id ON team_user
FOR EACH ROW EXECUTE FUNCTION sync_team_support_participant();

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
