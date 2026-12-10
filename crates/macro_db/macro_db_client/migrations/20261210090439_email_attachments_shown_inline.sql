-- Whether the message body shows the attachment inline through a cid: image,
-- as the email thread decides when it leaves an attachment out of its list.
-- NULL means not computed yet. Written when a message is stored and when an
-- attachment is imported as a document; existing rows linked to a document
-- are filled by the email_service backfill_shown_inline CLI. A nullable column
-- without a default changes only the catalog, so the table is not rewritten.
SET LOCAL lock_timeout = '5s';

ALTER TABLE email_attachments ADD COLUMN IF NOT EXISTS shown_inline boolean;
