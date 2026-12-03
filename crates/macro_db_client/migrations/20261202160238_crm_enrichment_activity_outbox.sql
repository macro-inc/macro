-- A directory resolution is global. The worker advances per-company and per-contact
-- keysets so that one resolution never holds locks across every recipient.
CREATE TABLE crm_enrichment_activity_outbox (
    id UUID PRIMARY KEY,
    domain TEXT NOT NULL UNIQUE,
    occurred_at TIMESTAMPTZ NOT NULL,
    traceparent TEXT,
    company_cursor UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    current_company UUID,
    contact_cursor UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    ready_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
