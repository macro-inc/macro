            SELECT DISTINCT ce.email
            FROM team_user reader
            CROSS JOIN LATERAL (
                SELECT ct.id
                FROM crm_companies c
                JOIN crm_contacts ct ON ct.company_id = c.id AND ct.team_id = c.team_id
                WHERE c.team_id = reader.team_id AND NOT c.email_sync
                UNION ALL
                SELECT ct.id
                FROM crm_companies c
                JOIN crm_contacts ct ON ct.company_id = c.id AND ct.team_id = c.team_id
                WHERE reader.team_role = 'member' AND c.team_id = reader.team_id AND c.hidden
                UNION ALL
                SELECT ct.id
                FROM crm_contacts ct
                WHERE reader.team_role = 'member' AND ct.team_id = reader.team_id AND ct.hidden
            ) vetoed
            JOIN crm_contact_emails ce ON ce.contact_id = vetoed.id
            WHERE split_part(ce.email, '@', 2) <> split_part(lower(reader.user_id), '@', 2)
