SET LOCAL lock_timeout = '5s';

-- The project (initiative) a coding-agent session works on, at most one, beside
-- its task. Relinking replaces it; deleting the project unlinks it rather than
-- deleting the session. The foreign key is added NOT VALID so this file holds
-- its locks only briefly; the next migration validates it.
ALTER TABLE agent_session
    ADD COLUMN initiative_id UUID,
    ADD CONSTRAINT agent_session_initiative_id_fkey
        FOREIGN KEY (initiative_id) REFERENCES initiative (id) ON DELETE SET NULL NOT VALID;
