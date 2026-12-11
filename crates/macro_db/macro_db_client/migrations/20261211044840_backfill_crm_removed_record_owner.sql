-- The owner of each private copy already in the Trash; Team copies keep NULL.
-- Its own file, so the column's lock is not held while this reads the Trash.
-- A person's company owner comes from the company's copy in the same removal,
-- else the live company (or the company it was merged into), else its copy in
-- another of the team's removals, else whoever removed them.
UPDATE crm_removed_records r
SET user_id = CASE
        WHEN r.record_type = 'company' THEN r.snapshot->'company'->>'user_id'
        WHEN r.snapshot->'contact'->>'visibility' = 'private' THEN r.snapshot->'contact'->>'user_id'
        ELSE COALESCE(
            (SELECT p.snapshot->'company'->>'user_id' FROM crm_removed_records p
             WHERE p.removal_id = r.removal_id AND p.record_type = 'company'
               AND p.record_id = r.company_id),
            (SELECT x.user_id FROM crm_companies x
             WHERE x.id = (r.snapshot->'contact'->>'company_id')::uuid
               AND x.visibility = 'private'),
            (SELECT x.user_id FROM crm_company_aliases a
             JOIN crm_companies x ON x.id = a.company_id AND x.visibility = 'private'
             WHERE a.retired_id = (r.snapshot->'contact'->>'company_id')::uuid),
            (SELECT p.snapshot->'company'->>'user_id'
             FROM crm_record_removals m
             JOIN crm_record_removals pm ON pm.team_id = m.team_id
             JOIN crm_removed_records p ON p.removal_id = pm.id AND p.record_type = 'company'
             WHERE m.id = r.removal_id
               AND p.record_id = (r.snapshot->'contact'->>'company_id')::uuid
               AND p.snapshot->'company'->>'visibility' = 'private'
             ORDER BY pm.removed_at DESC
             LIMIT 1),
            (SELECT m.removed_by FROM crm_record_removals m WHERE m.id = r.removal_id))
    END
WHERE r.user_id IS NULL
  AND ((r.record_type = 'company' AND r.snapshot->'company'->>'visibility' = 'private')
       OR (r.record_type = 'contact'
           AND (r.snapshot->'contact'->>'visibility' = 'private'
                OR r.snapshot->>'parent_visibility' = 'private')));
