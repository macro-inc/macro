-- The owner's live mailbox addresses, as population's own-address check reads them.
SELECT lower(email_address) AS "address!"
FROM email_links
WHERE macro_id = $1
  AND deleting_at IS NULL AND disconnect_requested_at IS NULL
  AND (is_primary OR NOT needs_reauth)
