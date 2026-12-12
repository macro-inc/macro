SET LOCAL lock_timeout = '5s';
ALTER TABLE password_team_lifecycle DROP COLUMN purged_at;
