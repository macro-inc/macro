-- One page of a company's Team people, archived or not, in id order after $3
-- (NULL on the first page), for telling who lost them. The nil uuid keeps the
-- cursor an index condition on crm_contacts_company_id_id_idx.
SELECT id
FROM crm_contacts
WHERE company_id = $1
  AND id > COALESCE($3::uuid, '00000000-0000-0000-0000-000000000000'::uuid)
  AND team_id = $2
  AND visibility = 'team'
ORDER BY id
LIMIT $4
