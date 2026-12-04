-- A scheduled meeting that empties and is rejoined before its scheduled end
-- stays one call. The record's own columns describe its first RTC session;
-- each later session is one row here. A later session's recording is a
-- `call_recording_parts` row of the call, like a stopped recording's resume.
SET LOCAL lock_timeout = '1s';

CREATE TABLE call_record_sessions (
    -- The session's RTC room: a UUID that is not the call id.
    room_name TEXT PRIMARY KEY,
    call_record_id UUID NOT NULL REFERENCES call_records(id) ON DELETE CASCADE,
    started_at TIMESTAMPTZ NOT NULL,
    ended_at TIMESTAMPTZ NOT NULL,
    CHECK (ended_at >= started_at)
);

-- The cascade from call_records and the count of a record's sessions.
CREATE INDEX call_record_sessions_call_record_id
    ON call_record_sessions (call_record_id, started_at);
