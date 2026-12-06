-- The foreign key to agent_mailboxes briefly locks it; don't queue behind a
-- long transaction.
SET LOCAL lock_timeout = '5s';

-- Mail an agent teammate expects: while `until` is ahead, automated mail
-- (a no-reply sender, list or auto-submitted headers) from `from_domain` or
-- a subdomain of it wakes the agent instead of being screened out, so a
-- sign-up's verification code reaches it. The agent registers one before it
-- waits; registering the domain again extends `until`. A handful per agent
-- at most; expired rows are cleared as the agent registers new ones, and all
-- go with the mailbox.
CREATE TABLE agent_mailbox_expectations (
    user_id TEXT NOT NULL REFERENCES agent_mailboxes(user_id) ON DELETE CASCADE,
    -- Lowercase, without a leading 'www.'.
    from_domain TEXT NOT NULL,
    until TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, from_domain)
);

-- The expectation's domain on received mail that woke the agent only because
-- it was expected (the screen alone would have held it back as automated);
-- null on all other mail. Carried on mail.received and the arrivals listing.
-- A nullable column without a default only changes the catalog.
ALTER TABLE agent_mailbox_messages ADD COLUMN expected_from_domain TEXT;
