-- no-transaction

CREATE INDEX CONCURRENTLY email_links_removal_cursor
    ON email_links (disconnect_requested_at, id)
    WHERE disconnect_requested_at IS NOT NULL AND NOT is_sync_active;
