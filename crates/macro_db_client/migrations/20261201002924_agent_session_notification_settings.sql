-- The foreign keys briefly lock their referenced tables; fail fast rather than
-- queue writers behind a long transaction.
SET LOCAL lock_timeout = '3s';

-- A user's own notification settings for one agent session: the event types
-- they turned off for it. Only sessions with something off keep a row; a
-- write that turns everything back on deletes it, so code that never reads
-- this table behaves the same. A type that is off for the whole account
-- (user_notification_type_preference) stays off whatever this says, and mute
-- (user_notification_item_unsubscribe) still silences everything.
CREATE TABLE user_agent_session_notification_setting (
    user_id TEXT NOT NULL REFERENCES "User" (id) ON DELETE CASCADE,
    session_id UUID NOT NULL REFERENCES agent_session (id) ON DELETE CASCADE,
    disabled_event_types TEXT[] NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, session_id)
);

-- Ingress looks up a session's recipients by (session_id, user_id), and
-- deleting a session cascades through the leading column.
CREATE INDEX user_agent_session_notification_setting_session_idx
    ON user_agent_session_notification_setting (session_id, user_id);

COMMENT ON COLUMN user_agent_session_notification_setting.disabled_event_types IS
    'Notification event types the user turned off for this session; every other is on.';
