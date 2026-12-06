SET LOCAL lock_timeout = '2s';

CREATE TABLE document_block_reactions (
    document_id text NOT NULL REFERENCES "Document"(id) ON DELETE CASCADE,
    block_id text NOT NULL CHECK (block_id ~ '^[A-Za-z0-9_-]{1,64}$'),
    emoji text NOT NULL CHECK (char_length(emoji) BETWEEN 1 AND 32),
    user_id text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (document_id, block_id, emoji, user_id)
);
