INSERT INTO crm_contacts (id,team_id,email)
VALUES ('00000000-0000-0000-0000-000000001388',
        '11111111-1111-1111-1111-111111111111','new@example.com');
UPDATE crm_contact_emails
SET contact_id='00000000-0000-0000-0000-000000001388'
WHERE email='person-2501@example.com';
DO $$ BEGIN
  IF (SELECT count(*) FROM crm_contact_emails
      WHERE contact_id='00000000-0000-0000-0000-000000001388'
        AND team_id='11111111-1111-1111-1111-111111111111') <> 2 THEN
    RAISE EXCEPTION 'legacy insert or alias reassignment lost its team';
  END IF;
END $$;
