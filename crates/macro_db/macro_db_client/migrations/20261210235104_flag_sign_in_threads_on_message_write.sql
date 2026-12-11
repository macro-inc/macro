-- Flags a thread when a message from one of Macro's sign-in addresses lands
-- in it (20261210235103_email_thread_hidden_reason.sql). Creating the
-- triggers blocks writes to email_messages until this commits, so it waits
-- for no other table's lock.
--
-- Sync's upsert rewrites from_contact_id whenever any column of a message
-- changes, such as its read state, so the update trigger runs only when the
-- sender or the thread really changed.
SET LOCAL lock_timeout = '5s';

CREATE TRIGGER trg_email_flag_sign_in_thread_for_message
    AFTER INSERT ON email_messages
    FOR EACH ROW
    EXECUTE FUNCTION email_flag_sign_in_thread_for_message();

CREATE TRIGGER trg_email_flag_sign_in_thread_for_message_move
    AFTER UPDATE OF from_contact_id, thread_id ON email_messages
    FOR EACH ROW
    WHEN (OLD.from_contact_id IS DISTINCT FROM NEW.from_contact_id
          OR OLD.thread_id IS DISTINCT FROM NEW.thread_id)
    EXECUTE FUNCTION email_flag_sign_in_thread_for_message();
