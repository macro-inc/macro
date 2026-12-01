-- Time a teammate's runtime recorded: measured by the server, never typed and
-- never changed afterwards. Its own migration: a value added to an enum can't
-- be used in the transaction that adds it.
ALTER TYPE time_entry_source ADD VALUE IF NOT EXISTS 'runtime';
