-- Its own file: the next migration uses 'IMAP', which must be committed first.
ALTER TYPE email_user_provider_enum ADD VALUE IF NOT EXISTS 'IMAP';
