-- A provider callback that finishes an inbox connect hands the consenting
-- browser a completion token and stores only its SHA-256 here, with the
-- linked email. `/email/init` adopts the attempt's mailbox only for a caller
-- that presents the token. Attempts completed before this column have none and
-- cannot be finished.
SET LOCAL lock_timeout = '5s';

ALTER TABLE in_progress_user_link
    ADD COLUMN completion_digest BYTEA;
