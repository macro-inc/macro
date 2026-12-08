UPDATE crm_contact_emails SET team_id=NULL WHERE email='new@example.com';
INSERT INTO crm_contact_emails (contact_id,email,team_id)
VALUES ('00000000-0000-0000-0000-000000001388','new@example.com',
        '22222222-2222-2222-2222-222222222222')
ON CONFLICT (contact_id,email) DO UPDATE SET created_at=EXCLUDED.created_at;
UPDATE crm_contacts SET email='renamed@example.com'
WHERE id='00000000-0000-0000-0000-000000001388';
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crm_contact_emails e
             JOIN crm_contacts c ON c.id=e.contact_id
             WHERE e.team_id IS DISTINCT FROM c.team_id) THEN
    RAISE EXCEPTION 'an alias has missing or incorrect team scope';
  END IF;
  IF EXISTS (SELECT 1 FROM crm_contact_emails
             WHERE contact_id < '00000000-0000-0000-0000-000000001388'
               AND created_at <> '2020-01-01T00:00:00Z') THEN
    RAISE EXCEPTION 'backfill changed alias history';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_constraint
                 WHERE conrelid='crm_contact_emails'::regclass
                   AND conname='crm_contact_emails_team_id_not_null'
                   AND convalidated) THEN
    RAISE EXCEPTION 'alias completeness was not validated';
  END IF;
  IF NOT EXISTS (SELECT 1 FROM pg_index
                 WHERE indexrelid='crm_contact_emails_team_address_idx'::regclass
                   AND indisvalid AND indisready) THEN
    RAISE EXCEPTION 'scoped index is not ready';
  END IF;
END $$;
DELETE FROM crm_contacts WHERE id='00000000-0000-0000-0000-000000001388';
DO $$ BEGIN
  IF EXISTS (SELECT 1 FROM crm_contact_emails
             WHERE contact_id='00000000-0000-0000-0000-000000001388') THEN
    RAISE EXCEPTION 'contact deletion did not cascade';
  END IF;
END $$;
