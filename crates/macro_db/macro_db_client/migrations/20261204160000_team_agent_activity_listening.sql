-- Until when an agent teammate listens to its computer's sound
-- (packages/teammate capabilities/listening), reported with its status line;
-- NULL when no listening session runs. A nullable column with no default is
-- a catalog-only change; the lock wait is bounded.
SET LOCAL lock_timeout = '5s';

ALTER TABLE team_agent_activity ADD COLUMN listening_until TIMESTAMPTZ;
