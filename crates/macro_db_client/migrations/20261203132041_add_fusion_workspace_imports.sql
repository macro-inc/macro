-- Expand the ledger to Autodesk Fusion without rewriting existing rows,
-- keeping every source and kind main allows (through Attio's). Older
-- binaries keep writing exactly the same source/kind pairs. Builds with the
-- tolerant readers skip Fusion rows and runs they do not know (see
-- crates/import/AGENTS.md); the Fusion import has no rollout flag, so its
-- rows can exist as soon as a build that writes them is deployed.
SET LOCAL lock_timeout = '5s';

ALTER TABLE import_entity DROP CONSTRAINT import_entity_source_check;
ALTER TABLE import_entity ADD CONSTRAINT import_entity_source_check
    CHECK (source IN (
        'linear', 'notion', 'slack', 'jira', 'hubspot', 'clickup', 'asana', 'attio', 'fusion'
    )) NOT VALID;
ALTER TABLE import_run DROP CONSTRAINT import_run_source_check;
ALTER TABLE import_run ADD CONSTRAINT import_run_source_check
    CHECK (source IN (
        'linear', 'notion', 'slack', 'jira', 'hubspot', 'clickup', 'asana', 'attio', 'fusion'
    )) NOT VALID;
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
    OR (source = 'fusion' AND kind IN ('fusion_folder', 'fusion_file'))
) NOT VALID;
