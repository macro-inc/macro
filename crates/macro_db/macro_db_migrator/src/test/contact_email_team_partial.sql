DO $$ BEGIN
  IF (SELECT count(*) FROM crm_contact_emails
      WHERE team_id IS NOT NULL
        AND contact_id < '00000000-0000-0000-0000-000000001388') <> 1000 THEN
    RAISE EXCEPTION 'the first page did not commit independently';
  END IF;
END $$;
