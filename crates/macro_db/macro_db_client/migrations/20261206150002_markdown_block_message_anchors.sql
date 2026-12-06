SET LOCAL lock_timeout = '5s';

-- Markdown block discussions point to a durable node ID.
ALTER TABLE comms_message_threads
    DROP CONSTRAINT comms_message_threads_anchor_check,
    ADD CONSTRAINT comms_message_threads_anchor_check CHECK (
        anchor IS NULL OR (
            jsonb_typeof(anchor) = 'object'
            AND anchor->>'type' IN ('markdown', 'pdf_highlight', 'pdf_placeable', 'spreadsheet', 'fig', 'video', 'markdown_block')
        )
    ) NOT VALID;
