-- Expand the ledger to Google Drive without rewriting existing rows, keeping
-- every source and kind main allows (through Attio's). Older binaries keep
-- writing exactly the same source/kind pairs. Drive imports are
-- personal, so they need no team object index.
SET LOCAL lock_timeout = '5s';

ALTER TABLE import_entity DROP CONSTRAINT import_entity_source_check;
ALTER TABLE import_entity ADD CONSTRAINT import_entity_source_check
    CHECK (source IN ('linear', 'notion', 'slack', 'jira', 'hubspot', 'clickup', 'asana', 'attio', 'google_drive')) NOT VALID;
ALTER TABLE import_run DROP CONSTRAINT import_run_source_check;
ALTER TABLE import_run ADD CONSTRAINT import_run_source_check
    CHECK (source IN ('linear', 'notion', 'slack', 'jira', 'hubspot', 'clickup', 'asana', 'attio', 'google_drive')) NOT VALID;
ALTER TABLE import_entity DROP CONSTRAINT import_entity_kind_check;
ALTER TABLE import_entity ADD CONSTRAINT import_entity_kind_check CHECK (
    kind IS NULL
    OR (source = 'linear' AND kind IN ('issue', 'project', 'document'))
    OR (source = 'notion' AND kind IN ('page', 'database', 'data_source', 'row'))
    OR (source = 'slack' AND kind = 'channel')
    OR (source = 'jira' AND kind IN ('jira_issue', 'jira_project', 'jira_epic'))
    OR (source = 'hubspot' AND kind IN (
        'hubspot_pipeline', 'hubspot_company', 'hubspot_contact', 'hubspot_deal'
    ))
    OR (source = 'clickup' AND kind IN (
        'clickup_workspace', 'clickup_space', 'clickup_folder', 'clickup_list', 'clickup_task'
    ))
    OR (source = 'asana' AND kind IN ('asana_task', 'asana_project'))
    OR (source = 'attio' AND kind IN (
        'attio_pipeline', 'attio_company', 'attio_person', 'attio_deal'
    ))
    OR (source = 'google_drive' AND kind IN ('drive_folder', 'drive_document', 'drive_file'))
) NOT VALID;
-- A run can fail because Macro's daily Google quota ran out: its own kind,
-- so the card says to try tomorrow rather than in a few minutes. Older
-- binaries read an unknown kind as 'internal'.
ALTER TABLE import_run DROP CONSTRAINT import_run_error_kind_check;
ALTER TABLE import_run ADD CONSTRAINT import_run_error_kind_check
    CHECK (error_kind IN (
        'not_found', 'forbidden', 'access_lost', 'connection_unavailable',
        'not_connected', 'rate_limited', 'project_quota', 'unreachable',
        'usage_refused', 'interrupted', 'internal'
    )) NOT VALID;
-- The totals of the inventory a run planned (Drive's outside My Drive and
-- already imported counts), kept with that run and cleared when a new plan
-- starts. A nullable column without a default is a catalog-only change.
ALTER TABLE import_run ADD COLUMN plan_summary JSONB;
-- The attempt holding a run: a new id each time a process takes, adopts or
-- is admitted to retry it, so a writer that lost the run can tell, however
-- the run came back. Nullable, no default: a catalog-only change.
ALTER TABLE import_run ADD COLUMN attempt_id UUID;
-- What a Drive copy was created as (its name, its folder and, for a file,
-- the digest of its bytes), recorded with its generation's reservation: a
-- stale file is trashed only while it still is; a Doc never is. Nullable,
-- no default: a catalog-only change.
ALTER TABLE import_entity_written ADD COLUMN fingerprint JSONB;
-- Whether the owner's Drive run may have stale copies left to resolve: set
-- when a copy is reserved or carried over, cleared once none is left, so
-- the reaper visits only those owners. Nullable, no default: catalog-only.
ALTER TABLE import_run ADD COLUMN stale_sweep BOOLEAN;
