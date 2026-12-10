-- Sets email_attachments.import_deleted_at when the document imported from
-- an attachment is deleted for good (see the previous migration).
--
-- The trigger is statement-level, like document_email_release: a document is
-- deleted when it is gone by the end of the statement that removed its links.
-- A link removed with its attachment (a message or inbox deleted) leaves no
-- attachment to mark, and its document is still there, so nothing is marked.
-- The transition table has no statistics, so each released link is checked
-- with its own probe behind an OFFSET fence, and attachments are marked one
-- at a time in id order: a probe each, and the same lock order in every
-- transaction.

SET LOCAL lock_timeout = '5s';

CREATE FUNCTION remember_deleted_email_attachment_imports()
    RETURNS TRIGGER
    LANGUAGE plpgsql
    AS
$$
    DECLARE
        attachment_id uuid;
    BEGIN
        FOR attachment_id IN
            SELECT DISTINCT released.email_attachment_id
            FROM released_links released
            WHERE NOT EXISTS (
                    SELECT 1
                    FROM "Document" d
                    WHERE d.id = released.document_id
                    OFFSET 0
                )
            ORDER BY released.email_attachment_id
        LOOP
            UPDATE email_attachments
            SET import_deleted_at = now()
            WHERE id = attachment_id;
        END LOOP;

        RETURN NULL;
    END;
$$;

CREATE TRIGGER document_email_import_deleted
    AFTER DELETE ON document_email
    REFERENCING OLD TABLE AS released_links
    FOR EACH STATEMENT EXECUTE FUNCTION remember_deleted_email_attachment_imports();
