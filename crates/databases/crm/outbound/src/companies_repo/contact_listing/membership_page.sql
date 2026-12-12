) SELECT id, company_id, team_id, company_name, email, name, linkedin_url, role, hidden, private,
       first_interaction, last_interaction, created_at, updated_at, viewed_at,
       '{}'::text[] AS emails, '{}'::text[] AS phones, '{}'::text[] AS company_domain_emails
FROM candidates WHERE 