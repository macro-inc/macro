-- Contracts: signing packets and what serves them. Every table is new, so
-- nothing here waits on rows; the only shared lock is the brief one each
-- foreign key takes on "User".
SET LOCAL lock_timeout = '5s';

-- A packet is one aggregate. `state` holds it whole (documents, recipients,
-- fields, audit log) in the shape the web app reads; every change replaces it
-- under a row lock. The columns beside it are what queries select by.
CREATE TABLE contract_packet_entities (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    name TEXT NOT NULL,
    state JSONB NOT NULL,
    -- When the worker must next look at the packet: its expiry or its next
    -- reminder, whichever is sooner. NULL while nothing is scheduled.
    due_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_contract_packet_entities_user ON contract_packet_entities(user_id, id);
-- What an open workspace polls: one sender's packets changed since it last looked.
CREATE INDEX idx_contract_packet_entities_user_updated
    ON contract_packet_entities(user_id, updated_at);
CREATE INDEX idx_contract_packet_entities_due ON contract_packet_entities(due_at)
    WHERE due_at IS NOT NULL;

-- A named collection of packets. A packet lists the databases it lives in.
CREATE TABLE contract_databases (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL REFERENCES "User"(id) ON DELETE CASCADE ON UPDATE CASCADE,
    name TEXT NOT NULL,
    color TEXT NOT NULL CHECK (color IN ('green', 'violet', 'amber', 'cyan', 'blue', 'pink')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_contract_databases_user ON contract_databases(user_id, id);

-- A PDF stored for a packet. Its bytes are a static file; this row is who may
-- read them and what was hashed. `packet_id` is NULL from import until a
-- packet takes the document, and again once the packet lets go of it; the
-- worker deletes rows that stay unattached, and their files. `user_id` has no
-- foreign key on purpose: when an account is deleted its packets cascade,
-- which detaches these rows, and the worker then deletes them with their
-- files. A cascade here would delete the rows and strand the files.
CREATE TABLE contract_documents (
    id UUID PRIMARY KEY,
    user_id TEXT NOT NULL,
    packet_id UUID REFERENCES contract_packet_entities(id) ON DELETE SET NULL,
    file_id TEXT NOT NULL,
    name TEXT NOT NULL,
    page_count INTEGER NOT NULL CHECK (page_count > 0),
    byte_size BIGINT NOT NULL CHECK (byte_size > 0),
    sha256 TEXT NOT NULL,
    source TEXT NOT NULL CHECK (source IN ('upload', 'drive')),
    converted_from TEXT CHECK (converted_from IN ('docx')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_contract_documents_packet ON contract_documents(packet_id);
CREATE INDEX idx_contract_documents_unattached ON contract_documents(created_at)
    WHERE packet_id IS NULL;

-- A secret that opens a packet for one recipient, stored only as its SHA-256.
-- A signing secret works while the packet still shows `access_id` as that
-- recipient's access, so voiding, replacing a document, or signing ends it
-- without touching this table. A view secret opens a completed packet.
CREATE TABLE contract_signing_tokens (
    token_hash BYTEA PRIMARY KEY,
    packet_id UUID NOT NULL REFERENCES contract_packet_entities(id) ON DELETE CASCADE,
    recipient_id UUID NOT NULL,
    purpose TEXT NOT NULL CHECK (purpose IN ('sign', 'view')),
    access_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ,
    CHECK ((purpose = 'sign') = (access_id IS NOT NULL))
);
CREATE INDEX idx_contract_signing_tokens_packet ON contract_signing_tokens(packet_id, recipient_id);

-- Mail a packet owes, written in the transaction that changed the packet and
-- sent by the worker afterwards. `message` holds a signing link until the row
-- is sent and deleted.
CREATE TABLE contract_outbox (
    id UUID PRIMARY KEY,
    packet_id UUID NOT NULL REFERENCES contract_packet_entities(id) ON DELETE CASCADE,
    message JSONB NOT NULL,
    attempts SMALLINT NOT NULL DEFAULT 0,
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_contract_outbox_due ON contract_outbox(next_attempt_at);
CREATE INDEX idx_contract_outbox_packet ON contract_outbox(packet_id);
