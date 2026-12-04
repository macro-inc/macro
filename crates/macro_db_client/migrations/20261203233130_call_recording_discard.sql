SET LOCAL lock_timeout = '1s';

-- When the call's owner last discarded its recording: everything recorded or
-- transcribed before then is deleted, and transcript ingest refuses a segment
-- that began before it. Only live calls are discarded, so the record needs no
-- copy.
ALTER TABLE calls
    ADD COLUMN recording_discarded_at timestamptz;

-- When the owner discarded this stretch. Its row stays, so its recorder is
-- still known when it finishes (its file is then deleted, never attached) and
-- a later resume numbers its part after it; readers of the record skip it.
ALTER TABLE call_recording_parts
    ADD COLUMN discarded_at timestamptz;
