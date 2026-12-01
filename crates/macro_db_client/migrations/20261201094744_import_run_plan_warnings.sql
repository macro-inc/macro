-- What an issue tracker's inventory warned about while planning, kept on the
-- run so the report shows it however many rows the plan has and whatever an
-- earlier import left on them. A nullable column with no default is added
-- without rewriting the table; older binaries never read or write it.
SET LOCAL lock_timeout = '5s';
ALTER TABLE import_run ADD COLUMN plan_warnings jsonb;
