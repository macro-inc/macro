-- The default stages a team's new pipelines start with, apart from the "Deal
-- Stage" property definition whose options customized teams' companies hold as
-- their own Stage. NULL is Macro's defaults. A list of {"id", "label"} in order.
SET LOCAL lock_timeout = '5s';
ALTER TABLE team_crm_settings ADD COLUMN default_stages JSONB;

-- Each customized team's list, once: from here on only CRM settings write it,
-- so Reset and stage edits never reach the definition or the companies' values.
-- The definition stays, unchanged, until those values are deleted.
INSERT INTO team_crm_settings (team_id, default_stages)
SELECT d.team_id, jsonb_agg(jsonb_build_object('id', o.id, 'label', o.string_value)
    ORDER BY o.display_order, o.id)
FROM property_definitions d
JOIN property_options o ON o.property_definition_id = d.id AND o.string_value IS NOT NULL
WHERE d.team_id IS NOT NULL AND d.display_name = 'Deal Stage' AND NOT d.is_system
    AND d.data_type = 'SELECT_STRING' AND NOT d.is_multi_select
GROUP BY d.team_id
ON CONFLICT (team_id) DO UPDATE SET default_stages = EXCLUDED.default_stages;

-- One row per company whose own Stage, Owner and Revenue the copy into
-- pipelines (the next file) dealt with: `copied` when it wrote the entry
-- `row_id` of `pipeline_id`, otherwise an entry that already held the same
-- values. `source_values` are the company's values it read, by property
-- definition id: the release that deletes company values deletes one only
-- while it still equals its value here. A company with a row is never copied
-- again, so a rerun leaves entries the team has since edited, moved or deleted
-- as they are. Kept until the company values themselves are deleted. No
-- foreign key to the pipeline or its row: neither may gain an ON DELETE action.
CREATE TABLE crm_company_deal_copies (
    company_id UUID PRIMARY KEY REFERENCES crm_companies(id) ON DELETE CASCADE,
    pipeline_id UUID NOT NULL,
    row_id UUID NOT NULL,
    copied BOOLEAN NOT NULL,
    source_values JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
