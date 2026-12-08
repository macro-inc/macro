-- Whether FusionAuth confirmed creating this account (`user.create.complete`
-- or a JWT populate). Existing rows default to true so they are never treated
-- as aborted signups; `create_user` inserts false until FusionAuth commits the
-- user. Constant-default NOT NULL ADD COLUMN is metadata-only in Postgres 14+
-- (no table rewrite, rolling-deploy safe).
SET LOCAL lock_timeout = '3s';

ALTER TABLE macro_user
    ADD COLUMN signup_confirmed BOOLEAN NOT NULL DEFAULT TRUE;
