-- The planned session a running timer was started from. Stopping the timer
-- replaces that session with the entry; removing the session first leaves the
-- timer running unlinked. time_timer holds one row per running timer, so the
-- column and its foreign key are added in place.
SET LOCAL lock_timeout = '3s';

ALTER TABLE time_timer
ADD COLUMN planned_session_id UUID REFERENCES time_planned_session (id) ON DELETE SET NULL;

-- Serves the foreign key when a session is deleted.
CREATE INDEX time_timer_planned_session
ON time_timer (planned_session_id) WHERE planned_session_id IS NOT NULL;
