SET LOCAL lock_timeout = '1s';

-- Puts back each removed page whose owner has not started a new one since.
WITH restored AS (
    INSERT INTO scheduling_profile (id, user_id, team_id, revision, configuration)
    SELECT r.id, r.user_id, NULL, r.revision, r.configuration
    FROM scheduling_profile_calendarless_removal r
    WHERE NOT EXISTS (
        SELECT 1 FROM scheduling_profile p WHERE p.id = r.id OR p.user_id = r.user_id
    )
    RETURNING id
)
DELETE FROM scheduling_profile_calendarless_removal r
USING restored
WHERE r.id = restored.id;
