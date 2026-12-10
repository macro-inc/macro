    LEFT JOIN LATERAL (
        SELECT dd.name
        FROM crm_domain_directory dd
        WHERE LOWER(dd.domain) = LOWER(primary_domain.domain)
          AND dd.domain = LOWER(primary_domain.domain)
        LIMIT 1
    ) dd ON TRUE
    LEFT JOIN "UserHistory" uh
        ON uh."itemId" = ct.id::text AND uh."itemType" = 'crm_contact'
       AND uh."userId" =
