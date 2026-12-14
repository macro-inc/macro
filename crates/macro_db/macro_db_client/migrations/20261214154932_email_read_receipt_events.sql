SET LOCAL lock_timeout = '5s';

-- Old service versions may still add to open_count during a rolling deploy.
-- Their fetches remain historical because only new writers increment this count.
ALTER TABLE email_message_read_receipts
    ADD COLUMN recorded_open_count integer NOT NULL DEFAULT 0;

CREATE TABLE email_message_read_receipt_events (
    id uuid PRIMARY KEY,
    message_id uuid NOT NULL REFERENCES email_message_read_receipts(message_id) ON DELETE CASCADE,
    -- Scope and order live together so recent activity is a bounded inbox read.
    link_id uuid NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
    observed_at timestamptz NOT NULL,
    device text NOT NULL CHECK (device IN ('computer', 'phone', 'unknown')),
    source text NOT NULL CHECK (source IN ('image', 'proxy', 'macro')),
    -- Only authenticated message views fill this; anonymous fetches never do.
    user_id uuid REFERENCES macro_user(id) ON DELETE SET NULL
);

CREATE INDEX email_read_receipt_events_inbox
    ON email_message_read_receipt_events (link_id);
CREATE INDEX email_read_receipt_events_message_recent
    ON email_message_read_receipt_events (message_id, observed_at DESC, id DESC);
CREATE INDEX email_read_receipt_events_reader
    ON email_message_read_receipt_events (user_id) WHERE user_id IS NOT NULL;
CREATE INDEX email_read_receipt_events_reader_debounce
    ON email_message_read_receipt_events (message_id, user_id, observed_at DESC) WHERE user_id IS NOT NULL;

-- A thread occupies one row in the full view regardless of how often it opens.
CREATE TABLE email_thread_read_receipt_activity (
    thread_id uuid PRIMARY KEY REFERENCES email_threads(id) ON DELETE CASCADE,
    link_id uuid NOT NULL REFERENCES email_links(id) ON DELETE CASCADE,
    event_id uuid NOT NULL UNIQUE REFERENCES email_message_read_receipt_events(id) ON DELETE CASCADE,
    observed_at timestamptz NOT NULL
);
CREATE INDEX email_thread_read_receipt_activity_inbox_recent
    ON email_thread_read_receipt_activity (link_id, observed_at DESC, event_id DESC);
