-- The agent permission tables' foreign keys to "User" and agent_session.
-- The tables are new and empty, so NOT VALID skips nothing worth scanning;
-- it keeps this file to the one brief SHARE ROW EXCLUSIVE lock each FOREIGN
-- KEY takes on the referenced table (blocking its writes until the file
-- commits). The short lock_timeout stops a queued lock from stalling writers
-- behind a long query: the migration fails and is retried instead. The next
-- migration validates them.
SET LOCAL lock_timeout = '2s';

-- Policies die with their owner.
ALTER TABLE agent_permission_policy
    ADD CONSTRAINT agent_permission_policy_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES "User" (id) ON DELETE CASCADE NOT VALID;

ALTER TABLE agent_permission_agent_policy
    ADD CONSTRAINT agent_permission_agent_policy_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES "User" (id) ON DELETE CASCADE NOT VALID;

-- Session entries die with the session and with the person.
ALTER TABLE agent_permission_session_entry
    ADD CONSTRAINT agent_permission_session_entry_session_id_fkey
    FOREIGN KEY (session_id) REFERENCES agent_session (id) ON DELETE CASCADE NOT VALID;

ALTER TABLE agent_permission_session_entry
    ADD CONSTRAINT agent_permission_session_entry_user_id_fkey
    FOREIGN KEY (user_id) REFERENCES "User" (id) ON DELETE CASCADE NOT VALID;
