-- recording_stopped_at: when the live call's recording was last asked to stop.
-- A participant sets it; it is set again when a recorder or transcriber is
-- found running after the stop and won't stop. Once it is set, transcript
-- segments that arrive are dropped and nothing starts recording the call again.
-- recording_stop_confirmed_at: when the latest stop was carried out, so
-- clients may say the recording has stopped. Until then the stale call sweeper
-- retries it. Only active calls carry either.
-- Nullable columns without defaults change only the catalog, so the brief
-- exclusive lock gives up instead of queueing behind a long transaction.
SET LOCAL lock_timeout = '3s';

ALTER TABLE calls
    ADD COLUMN recording_stopped_at TIMESTAMPTZ,
    ADD COLUMN recording_stop_confirmed_at TIMESTAMPTZ;
