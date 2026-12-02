-- When a participant stopped a live call's recording. The recorder keeps what
-- it captured before then; transcript segments spoken afterwards are dropped,
-- and nothing starts recording the call again. Only active calls carry it.
-- A nullable column without a default changes only the catalog, so the brief
-- exclusive lock gives up instead of queueing behind a long transaction.
SET LOCAL lock_timeout = '3s';

ALTER TABLE calls ADD COLUMN recording_stopped_at TIMESTAMPTZ;
