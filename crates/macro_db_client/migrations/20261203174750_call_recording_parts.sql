SET LOCAL lock_timeout = '1s';

-- The stretches of a call that were recorded, once its owner has stopped the
-- recording at least once; a call never stopped has no rows and keeps its one
-- recording on its `calls` / `call_records` row. Part 0 starts when the call
-- did and also stays on that row. Each resume adds the next part with its own
-- recorder and file. Keyed by call id, not tied to `calls` or `call_records`,
-- so the parts stay with the call when it is archived (which deletes its
-- `calls` row); deleting the record, however it happens, deletes them.
CREATE TABLE call_recording_parts (
    call_id uuid NOT NULL,
    part_index smallint NOT NULL CHECK (part_index >= 0),
    -- When this stretch started: the call's start for part 0, else the resume.
    started_at timestamptz NOT NULL,
    -- When the owner stopped it, or the call ended; NULL while it records.
    stopped_at timestamptz,
    -- The recorder of this stretch, once it started.
    egress_id text,
    -- Its file, once the recorder finished.
    recording_key text,
    -- The file's preview image, once the preview handler made it.
    preview_key text,
    -- When the recorder began capturing, for transcript sync.
    recording_started_at timestamptz,
    PRIMARY KEY (call_id, part_index),
    CHECK (stopped_at IS NULL OR stopped_at >= started_at)
);

-- Recorder webhooks find their part by egress id.
CREATE UNIQUE INDEX call_recording_parts_egress_id_key
    ON call_recording_parts (egress_id);

-- The preview handler finds a file's part by its key.
CREATE INDEX call_recording_parts_recording_key_idx
    ON call_recording_parts (recording_key)
    WHERE recording_key IS NOT NULL;

-- While the owner stops or resumes the recording, until when the change holds
-- the call's recording: a second change is refused until the first lets go
-- (or this time passes), so a stop can't take out the transcription agent or
-- overwrite the announcement of a resume starting at the same time. A crashed
-- change frees it when it expires.
ALTER TABLE calls
    ADD COLUMN recording_change_until timestamptz;

-- A record deleted any way (its own delete, its call entity's, a cascade)
-- takes its parts with it. `calls` has no such trigger: archival deletes the
-- live row, and the parts move on with the call.
CREATE FUNCTION delete_call_recording_parts() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    DELETE FROM call_recording_parts WHERE call_id = OLD.id;
    RETURN OLD;
END;
$$;

CREATE TRIGGER call_records_delete_recording_parts
    AFTER DELETE ON call_records
    FOR EACH ROW EXECUTE FUNCTION delete_call_recording_parts();
