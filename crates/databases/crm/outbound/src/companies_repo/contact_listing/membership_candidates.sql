WITH candidates AS (
    SELECT ct.id, ct.company_id, ct.email, ct.name, ct.linkedin_url, ct.role,
           (ct.hidden OR co.hidden IS TRUE) AS hidden,
           (ct.visibility = 'private' OR co.visibility = 'private') IS TRUE AS private,
           ct.first_interaction, ct.last_interaction, ct.created_at, ct.updated_at,
           ct.team_id,
           NULL::text AS company_name,
           uh."updatedAt"::timestamptz AS viewed_at,
           ROW_NUMBER() OVER (
               -- Email-less contacts never collapse into each other.
               PARTITION BY COALESCE(LOWER(BTRIM(ct.email)), ct.id::text)
               ORDER BY ct.last_interaction DESC, ct.id DESC
           ) AS email_rank
    FROM crm_contacts ct
    LEFT JOIN crm_companies co ON co.id = ct.company_id
    LEFT JOIN "UserHistory" uh
        ON uh."itemId" = ct.id::text AND uh."itemType" = 'crm_contact'
       AND uh."userId" =
