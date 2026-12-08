SET LOCAL lock_timeout = '5s';

-- Validation scans without holding the column addition's exclusive lock.
ALTER TABLE agent_session
    VALIDATE CONSTRAINT agent_session_initiative_id_fkey;
