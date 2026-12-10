-- Deleting a document Macro imported from an email attachment deletes its
-- document_email row with it, and that row was the only record that the
-- attachment had been imported. Its upload claim, kept after a finished
-- import, then looked like one a terminated worker left behind: the next
-- change to the message made the Outlook and IMAP projection release the
-- claim, and the attachment was imported again as a new document.
--
-- import_deleted_at records that the attachment's imported document was
-- deleted, so no automatic import takes the attachment again. Opening the
-- attachment from its email still makes a document on demand. A document in
-- the Trash keeps its link, so this is set when the document is deleted for
-- good, by its owner or when the Trash is emptied.
--
-- The column is nullable without a default, so adding it rewrites no rows.
-- The trigger that sets it is the next migration, so this transaction locks
-- only email_attachments: an import inserting a document_email row locks
-- that table before checking its attachment, and holding both here could
-- deadlock with it.

SET LOCAL lock_timeout = '5s';

ALTER TABLE email_attachments ADD COLUMN import_deleted_at TIMESTAMPTZ;
