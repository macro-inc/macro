-- The domains this owner's mail must not reach CRM through: the team and
-- personal block lists and domains of companies with email sharing off, as
-- crm_email_domain_blocked reads them. The core matches parent domains.
SELECT lower(domain) AS "domain!" FROM crm_blocked_domains WHERE team_id = $1
UNION
SELECT lower(domain) FROM crm_personal_email_blocklist WHERE team_id = $1 AND user_id = $2
UNION
SELECT lower(d.domain)
FROM (
    SELECT id FROM crm_companies WHERE team_id = $1 AND NOT email_sync OFFSET 0
) c
JOIN LATERAL (
    SELECT domain, team_id FROM crm_domains WHERE company_id = c.id OFFSET 0
) d ON d.team_id = $1
