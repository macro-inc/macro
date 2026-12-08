INSERT INTO crm_contacts (id,team_id,email)
SELECT lpad(to_hex(n),32,'0')::uuid,
       CASE WHEN n <= 1250 THEN '11111111-1111-1111-1111-111111111111'::uuid
            ELSE '22222222-2222-2222-2222-222222222222'::uuid END,
       'person-'||n||'@example.com'
FROM generate_series(1,2501) n;
UPDATE crm_contact_emails SET created_at='2020-01-01T00:00:00Z';
