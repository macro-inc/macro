SET LOCAL lock_timeout = '2s';

-- NOTIFY publishes at commit. The payload is only the attempt's user_id, so
-- distinct changes for one sender in a transaction collapse into one notification.
CREATE FUNCTION notify_pending_email_send_attempt() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'DELETE' THEN
        IF NOT OLD.cancelled AND NOT OLD.sent THEN
            PERFORM pg_notify('pending_email_sends_changed', OLD.user_id);
        END IF;
    ELSIF TG_OP = 'INSERT' THEN
        IF NOT NEW.cancelled AND NOT NEW.sent THEN
            PERFORM pg_notify('pending_email_sends_changed', NEW.user_id);
        END IF;
    ELSIF (NOT OLD.cancelled AND NOT OLD.sent) OR (NOT NEW.cancelled AND NOT NEW.sent) THEN
        PERFORM pg_notify('pending_email_sends_changed', NEW.user_id);
    END IF;
    RETURN NULL;
END;
$$;

CREATE TRIGGER notify_pending_email_send_attempt_insert_delete
AFTER INSERT OR DELETE ON email_send_attempts
FOR EACH ROW EXECUTE FUNCTION notify_pending_email_send_attempt();

CREATE TRIGGER notify_pending_email_send_attempt_update
AFTER UPDATE OF cancelled, sent, delivery_unconfirmed, send_time, message_id, thread_id ON email_send_attempts
FOR EACH ROW WHEN (
    (OLD.cancelled, OLD.sent, OLD.delivery_unconfirmed, OLD.send_time, OLD.message_id, OLD.thread_id)
    IS DISTINCT FROM
    (NEW.cancelled, NEW.sent, NEW.delivery_unconfirmed, NEW.send_time, NEW.message_id, NEW.thread_id)
)
EXECUTE FUNCTION notify_pending_email_send_attempt();

-- Gmail schedules and Outlook draft work share the live attempt's message key.
-- Look up the attempt owner even when another user operates the mailbox.
CREATE FUNCTION notify_pending_email_send_delivery() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    changed_message uuid;
    changed_link uuid;
BEGIN
    IF TG_OP = 'DELETE' THEN
        changed_message := OLD.message_id;
        changed_link := OLD.link_id;
    ELSE
        changed_message := NEW.message_id;
        changed_link := NEW.link_id;
    END IF;
    PERFORM pg_notify('pending_email_sends_changed', user_id)
        FROM email_send_attempts
        WHERE message_id = changed_message AND link_id = changed_link AND NOT cancelled AND NOT sent;
    RETURN NULL;
END;
$$;

CREATE TRIGGER notify_pending_email_send_schedule_insert_delete
AFTER INSERT OR DELETE ON email_scheduled_messages
FOR EACH ROW EXECUTE FUNCTION notify_pending_email_send_delivery();

CREATE TRIGGER notify_pending_email_send_schedule_update
AFTER UPDATE OF processing, delivery_status, delivery_started_at, delivery_claim_id ON email_scheduled_messages
FOR EACH ROW WHEN (
    (OLD.processing, OLD.delivery_status, OLD.delivery_started_at IS NULL, OLD.delivery_claim_id IS NULL)
    IS DISTINCT FROM
    (NEW.processing, NEW.delivery_status, NEW.delivery_started_at IS NULL, NEW.delivery_claim_id IS NULL)
)
EXECUTE FUNCTION notify_pending_email_send_delivery();

CREATE TRIGGER notify_pending_email_send_draft_insert_delete
AFTER INSERT OR DELETE ON email_mailbox_drafts
FOR EACH ROW EXECUTE FUNCTION notify_pending_email_send_delivery();

CREATE TRIGGER notify_pending_email_send_draft_update
AFTER UPDATE OF state, error_code, checkpoint ON email_mailbox_drafts
FOR EACH ROW WHEN (
    (OLD.state, OLD.error_code, OLD.checkpoint ->> 'stage')
    IS DISTINCT FROM
    (NEW.state, NEW.error_code, NEW.checkpoint ->> 'stage')
)
EXECUTE FUNCTION notify_pending_email_send_delivery();
