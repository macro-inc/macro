-- What each import create request made in a team's CRM. Another CRM's import
-- (HubSpot, Attio) sends every create with a request id derived from the team,
-- the source and the object's ledger key, so the same object in the same team
-- always asks with the same request. A request is reserved first, naming the
-- record id it will make; the record's own transaction stamps `made_at`, and
-- `completed_at` follows once everything the create does is done (a contact's
-- further addresses). A retry after a lost answer, or a teammate taking over a
-- stopped write, gets back the record the first create made: its merge
-- survivor if it was merged away, and unavailable (never made again) if it was
-- deleted after it was made.
--
-- Receipts never expire. A team's receipts go with the team, as its CRM
-- records do.
SET LOCAL lock_timeout = '5s';

CREATE TABLE crm_import_requests (
    team_id      UUID        NOT NULL REFERENCES team (id) ON DELETE CASCADE,
    request_id   UUID        NOT NULL,
    kind         TEXT        NOT NULL
        CHECK (kind IN ('company', 'contact', 'pipeline', 'deal_entry')),
    -- The CRM record the request makes: a company, contact or pipeline id, or
    -- a deal entry's row id. Chosen when the request is reserved.
    record_id    UUID        NOT NULL,
    -- Set in the transaction that made the record; NULL while it was never
    -- made, so a retry makes it.
    made_at      TIMESTAMPTZ,
    -- Set once the create is finished; NULL while a contact's further
    -- addresses are still being added.
    completed_at TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (team_id, request_id)
);
