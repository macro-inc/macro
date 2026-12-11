-- The account manager grant whose credential posted a message, beside
-- triggered_by_user_id (the manager). Nullable, no default: a catalog-only
-- change, and deployed writers keep working without it. No foreign key: the
-- grant row is deleted with either account, and the message keeps the id.
SET LOCAL lock_timeout = '5s';

ALTER TABLE comms_messages
    ADD COLUMN account_manager_grant_id uuid;
