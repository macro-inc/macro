-- Flags a thread when a message in it names one of Macro's sign-in addresses
-- as a recipient (20261210235103_email_thread_hidden_reason.sql). Creating
-- the triggers blocks writes to email_message_recipients until this commits,
-- so it waits for no other table's lock. The update trigger runs only when
-- the recipient's contact or message really changed.
SET LOCAL lock_timeout = '5s';

CREATE TRIGGER trg_email_flag_sign_in_thread_for_recipient
    AFTER INSERT ON email_message_recipients
    FOR EACH ROW
    EXECUTE FUNCTION email_flag_sign_in_thread_for_recipient();

CREATE TRIGGER trg_email_flag_sign_in_thread_for_recipient_move
    AFTER UPDATE OF contact_id, message_id ON email_message_recipients
    FOR EACH ROW
    WHEN (OLD.contact_id IS DISTINCT FROM NEW.contact_id
          OR OLD.message_id IS DISTINCT FROM NEW.message_id)
    EXECUTE FUNCTION email_flag_sign_in_thread_for_recipient();
