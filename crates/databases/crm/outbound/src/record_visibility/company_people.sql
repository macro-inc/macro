-- One page of a company's Team people in id order after $3 (NULL on the first
-- page), for telling who lost or gained them. A person archived on their own
-- at a company that isn't archived is left out: only admins saw them, and
-- the company's viewers stand for theirs. The nil uuid keeps the cursor an
-- index condition on crm_contacts_company_id_id_idx.
SELECT id
FROM crm_contacts
WHERE company_id = $1
  AND id > COALESCE($3::uuid, '00000000-0000-0000-0000-000000000000'::uuid)
  AND team_id = $2
  AND visibility = 'team'
  AND (NOT hidden OR (SELECT co.hidden FROM crm_companies co WHERE co.id = $1))
ORDER BY id
LIMIT $4
