-- Validate the previous migration's foreign keys. VALIDATE CONSTRAINT takes
-- SHARE UPDATE EXCLUSIVE on the (new) referencing table and ROW SHARE on
-- "User" and agent_session, so their reads and writes continue.
SET LOCAL lock_timeout = '2s';

ALTER TABLE agent_permission_policy
    VALIDATE CONSTRAINT agent_permission_policy_user_id_fkey;

ALTER TABLE agent_permission_agent_policy
    VALIDATE CONSTRAINT agent_permission_agent_policy_user_id_fkey;

ALTER TABLE agent_permission_session_entry
    VALIDATE CONSTRAINT agent_permission_session_entry_session_id_fkey;

ALTER TABLE agent_permission_session_entry
    VALIDATE CONSTRAINT agent_permission_session_entry_user_id_fkey;
