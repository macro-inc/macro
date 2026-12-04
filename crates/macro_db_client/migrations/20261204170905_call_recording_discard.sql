SET LOCAL lock_timeout = '1s';

-- When the call's owner last discarded its recording, and who did: everything
-- recorded or transcribed before then is deleted, and transcript ingest
-- refuses a segment that began before it. `recording_discarded_by` is the
-- discarding user's id, like `created_by`.
ALTER TABLE calls
    ADD COLUMN recording_discarded_at timestamptz,
    ADD COLUMN recording_discarded_by text;

-- The same, kept on the record when the session that was discarded is
-- archived, so the record says who deleted its recording and when.
ALTER TABLE call_records
    ADD COLUMN recording_discarded_at timestamptz,
    ADD COLUMN recording_discarded_by text;

-- When the owner discarded this stretch. Its row stays, so its recorder is
-- still known when it finishes (its file is then deleted, never attached) and
-- a later resume numbers its part after it; readers of the record skip it.
ALTER TABLE call_recording_parts
    ADD COLUMN discarded_at timestamptz;

-- When a discarded stretch's stored files (recording and preview) were last
-- deleted from storage. A file stored on the part later (a recorder or a
-- preview that finishes after the discard) clears it, so the part is pending
-- again.
ALTER TABLE call_recording_parts
    ADD COLUMN files_deleted_at timestamptz;

-- The call sweeper deletes the files of discarded stretches whose delete has
-- not succeeded yet, oldest discard first. Few rows match at any time; the
-- table is new and small, so a plain build is fine.
CREATE INDEX call_recording_parts_discarded_files_pending_idx
    ON call_recording_parts (discarded_at)
    WHERE discarded_at IS NOT NULL AND files_deleted_at IS NULL;

-- The call and the moment of speech a voice's embedding was made from, when
-- transcript ingest made it: discarding a call's recording deletes the voices
-- made from what it discarded. Voices enrolled from a user's own sample, and
-- those made before this column, have none. No foreign key: a call's `calls`
-- row is deleted when it is archived.
ALTER TABLE voice
    ADD COLUMN source_call_id uuid,
    ADD COLUMN source_spoken_at timestamptz;
