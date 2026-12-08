-- no-transaction
-- The relay reads administrators without scanning the rest of a large team's roster.
CREATE INDEX CONCURRENTLY team_user_join_notification_admins_idx
    ON team_user (team_id, user_id)
    WHERE team_role IN ('owner', 'admin');
