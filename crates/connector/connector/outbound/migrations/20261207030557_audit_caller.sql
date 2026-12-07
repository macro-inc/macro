-- What the caller's connector token says about who made a proxied call
-- besides the user: the agent and routine acting for them, and the token's
-- own ID (jti). NULL when the token names none. Nullable columns with no
-- default: a metadata-only change, no table rewrite.
ALTER TABLE audit_log
    ADD COLUMN agent_id uuid,
    ADD COLUMN routine_id uuid,
    ADD COLUMN token_id uuid;
