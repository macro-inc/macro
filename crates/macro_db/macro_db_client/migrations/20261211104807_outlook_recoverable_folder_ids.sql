-- The Graph ids of the folders Exchange keeps an Outlook mailbox's mail
-- deleted for good in (the folders under Recoverable Items), on the mailbox's
-- folder_catalog stream, as its last discovery read them; NULL until one has.
-- No folder listing shows them, while Graph still reads their mail by id: a
-- message read in one is settled as gone, and stored copies naming one can be
-- found with plain SQL. Nullable without a default, so no row is rewritten;
-- the short lock timeout keeps claims from queueing behind it.
SET LOCAL lock_timeout = '1s';

ALTER TABLE email_sync_streams ADD COLUMN recoverable_folder_ids text[];
