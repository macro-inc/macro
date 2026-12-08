-- Keep the compatibility bit: direct thread access also vetoes contacts whose
-- addresses do not match a company domain. Clearing it would expose mail.
-- Archived companies retain their derived exclusions and restore behavior.
SET LOCAL lock_timeout = '5s';

CREATE PROCEDURE crm_materialize_legacy_domain_blocks()
LANGUAGE plpgsql AS $$
DECLARE
    after_company UUID := '00000000-0000-0000-0000-000000000000';
    company UUID;
    company_team UUID;
    after_domain TEXT;
    domains TEXT[];
    matching_domains TEXT[];
BEGIN
    LOOP
        SELECT id, team_id INTO company, company_team
        FROM crm_companies
        WHERE NOT email_sync AND id > after_company
        ORDER BY id LIMIT 1;
        EXIT WHEN NOT FOUND;
        after_domain := '';
        LOOP
            PERFORM set_config('lock_timeout', '5s', true);
            -- Take the same lock as privacy writes BEFORE reading eligibility.
            -- A preceding unblock must not be copied back from an old snapshot.
            PERFORM pg_advisory_xact_lock(hashtextextended('crm-email:' || company_team::text, 0));
            SELECT array_agg(d.domain ORDER BY d.domain),
                   array_agg(d.domain) FILTER (WHERE d.team_id = company_team)
            INTO domains, matching_domains
            FROM (
                SELECT domain, team_id FROM crm_domains
                WHERE company_id = company AND domain > after_domain
                  AND EXISTS (
                      SELECT 1 FROM (
                          SELECT team_id, hidden, email_sync FROM crm_companies
                          WHERE id = company OFFSET 0
                      ) c
                      WHERE c.team_id = company_team
                        AND NOT c.hidden AND NOT c.email_sync
                  )
                ORDER BY domain LIMIT 500
            ) d;
            IF domains IS NULL THEN
                COMMIT;
                EXIT;
            END IF;
            INSERT INTO crm_blocked_domains (team_id, domain)
            SELECT company_team, lower(domain) FROM unnest(matching_domains) AS d(domain)
            ON CONFLICT (team_id, domain) DO NOTHING;
            after_domain := domains[array_length(domains, 1)];
            COMMIT;
        END LOOP;
        after_company := company;
    END LOOP;
END;
$$;
