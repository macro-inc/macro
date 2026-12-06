-- Whether an admin command only checked and answered what it would do, on
-- its `requested` row, so a dry run is never read as a change. Null on rows
-- written before this column and on `finished` rows.

-- The control plane inserts rows here; never queue behind one.
SET LOCAL lock_timeout = '3s';

ALTER TABLE teammates_admin_audit
    ADD COLUMN dry_run BOOLEAN,
    ADD CONSTRAINT teammates_admin_audit_dry_run_requested
        CHECK (dry_run IS NULL OR phase = 'requested');
