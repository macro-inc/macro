-- The topic consumer persists changes before acknowledging offsets. Temporary
-- source certification failures are retried without holding a Kafka partition.
CREATE TABLE crm_calendar_activity_pending (
    event_id uuid PRIMARY KEY,
    owner_id text NOT NULL,
    traceparent text,
    ready_at timestamptz NOT NULL DEFAULT now(),
    attempts integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    team_cursor uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    kind_cursor text NOT NULL DEFAULT '',
    record_cursor uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    attendee_cursor uuid NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);
