-- Store each planned name, or clear the name where the plan holds none, only
-- where the directory row still holds the planned domain and old name, so a
-- name that moved since the dry run stays as it is.
UPDATE crm_domain_directory dd
SET name = plan.new_name
FROM unnest($1::uuid[], $2::text[], $3::text[], $4::text[]) AS plan(id, domain, old_name, new_name)
WHERE dd.id = plan.id
  AND dd.domain = plan.domain
  AND dd.name = plan.old_name
RETURNING plan.new_name IS NULL AS "cleared!"
