SET LOCAL lock_timeout = '1s';

-- When the call's owner stopped its recording and transcription. The part
-- recorded before then is kept; nothing after it is recorded or transcribed.
ALTER TABLE calls
    ADD COLUMN recording_stopped_at timestamptz;

-- Carried from the call when it is archived, so its record can say where the
-- recording and transcript end.
ALTER TABLE call_records
    ADD COLUMN recording_stopped_at timestamptz;
