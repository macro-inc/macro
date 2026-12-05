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
