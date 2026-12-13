-- One keyset page of resolved directory names that a company with no custom
-- name shows: the directory row of the company's primary (earliest) domain.
-- Names an Apollo enrichment curated are not page titles and stay out. Both
-- domain columns are stored lower-cased, as the enrichment claim assumes, so
-- plain equality uses crm_domains_domain_idx.
SELECT dd.id, dd.domain, dd.name AS "name!"
FROM crm_domain_directory dd
WHERE dd.id > $1
  AND dd.enriched_at IS NOT NULL
  AND dd.name IS NOT NULL
  AND dd.apollo_organization_id IS NULL
  AND EXISTS (
      SELECT 1
      FROM crm_domains d
      JOIN crm_companies c ON c.id = d.company_id
      WHERE d.domain = dd.domain
        AND c.custom_name IS NULL
        AND NOT EXISTS (
            SELECT 1
            FROM crm_domains earlier
            WHERE earlier.company_id = d.company_id
              AND (earlier.created_at, earlier.id) < (d.created_at, d.id)
        )
  )
ORDER BY dd.id
LIMIT $2
