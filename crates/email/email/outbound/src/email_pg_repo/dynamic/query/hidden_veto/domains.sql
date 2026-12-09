            SELECT DISTINCT lower(d.domain) AS suffix
            FROM team_user reader
            CROSS JOIN LATERAL (
                -- Keep partial-index predicates (`NOT c.email_sync` and `c.hidden`)
                -- identical to `crm_companies_disabled_email_team_idx` and
                -- `crm_companies_hidden_team_idx`.
                SELECT c.id
                FROM crm_companies c
                WHERE c.team_id = reader.team_id AND NOT c.email_sync
                UNION ALL
                SELECT c.id
                FROM crm_companies c
                WHERE reader.team_role = 'member' AND c.team_id = reader.team_id AND c.hidden
            ) vetoed
            JOIN crm_domains d ON d.company_id = vetoed.id AND d.team_id = reader.team_id
            WHERE TRUE
