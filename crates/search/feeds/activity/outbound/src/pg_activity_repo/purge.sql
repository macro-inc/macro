-- Remove the purged entities' activity and return who may still show it:
-- each removed row's subject with its entity (`entity_type` set), then
-- everyone who shares a team with a subject (`entity_type` NULL), whose team
-- feed may show the rows. The entities' grants are already gone, so the
-- removed rows are the only record of who held them.
--
-- $1/$2 the purged entities' types and ids, pairwise.
WITH purged AS (
    DELETE FROM activity_events
    WHERE (entity_type, entity_id) IN (SELECT * FROM UNNEST($1::text[], $2::text[]))
    RETURNING subject_id, entity_type, entity_id
),
subject AS (
    SELECT DISTINCT subject_id, entity_type, entity_id FROM purged
),
-- Each subject team once, however many of its members were subjects, so a
-- team's roster is read once.
subject_team AS (
    SELECT DISTINCT team_id
    FROM team_user
    WHERE user_id IN (SELECT subject_id FROM subject)
)
SELECT subject_id AS "user_id!", entity_type AS "entity_type?", entity_id AS "entity_id?"
FROM subject
UNION ALL
SELECT member.user_id, NULL, NULL
FROM subject_team
JOIN team_user member ON member.team_id = subject_team.team_id
