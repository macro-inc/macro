-- Why an operator ran a destructive admin command, on its `requested` row:
-- a closed set of kinds, never free text (the log is append-only forever,
-- and free text can carry names). Null for commands that take none.

-- The control plane inserts rows here; never queue behind one.
SET LOCAL lock_timeout = '3s';

ALTER TABLE teammates_admin_audit
    ADD COLUMN reason TEXT CHECK (reason IN ('seatEnded', 'misbehaving', 'recreate', 'other')),
    ADD CONSTRAINT teammates_admin_audit_reason_requested
        CHECK (reason IS NULL OR phase = 'requested');
