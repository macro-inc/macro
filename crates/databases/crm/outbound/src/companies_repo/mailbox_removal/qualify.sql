-- What one mailbox alone added to a team's CRM and nobody has worked on.
-- $1 team, $2 mailbox (email_links.id), $3 whether archived companies may go
-- (only an admin or owner can lift their exclusion), $4 one person the
-- mailbox found, or NULL for all of them. Returns
-- ('company' | 'contact', id, archived). A removal moves this set to the
-- Trash; mailbox teardown deletes it, with $3 false, and so does the teardown
-- of one correspondent, with $4.
--
-- Private records and the people of private companies never qualify.
-- A person qualifies when the mailbox is their only source and nobody made,
-- edited, noted, favorited, set a reminder on, shared by rule or referenced
-- them. A company qualifies when it has people, every one qualifies, and
-- nobody made, renamed, edited, noted, favorited, listed or referenced it, or
-- turned its email sync off (the team's opt-out, which teardown keeps too). A
-- company kept because someone worked on it keeps its people. An archived
-- company's sync is off too, so it is the same opt-out: it qualifies only
-- with $3. Archived people qualify.
--
-- Every check is an indexed probe per record the mailbox found, starting from
-- crm_contact_sources_link_team_idx; the reference probes repeat the partial
-- GIN indexes' predicates so they can use them.
WITH sourced AS MATERIALIZED (
    -- Two arms rather than ($4 IS NULL OR contact_id = $4), each with its
    -- own join: a cached generic plan cannot tell the arms apart, and one
    -- join over both hashed every person in the team for one person.
    SELECT ct.id, ct.company_id
    FROM crm_contact_sources s
    JOIN crm_contacts ct ON ct.id = s.contact_id
    WHERE s.link_id = $2 AND $4::uuid IS NULL
      AND ct.team_id = $1
      AND NOT ct.manually_created
      AND ct.visibility = 'team'
    UNION ALL
    SELECT ct.id, ct.company_id
    FROM crm_contact_sources s
    JOIN crm_contacts ct ON ct.id = s.contact_id
    WHERE s.link_id = $2 AND s.contact_id = $4
      AND ct.team_id = $1
      AND NOT ct.manually_created
      AND ct.visibility = 'team'
),
people AS MATERIALIZED (
    SELECT p.id, p.company_id
    FROM sourced p
    WHERE NOT EXISTS (SELECT 1 FROM crm_contact_sources o
                      WHERE o.contact_id = p.id AND o.link_id <> $2)
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_id = p.id::text AND ep.entity_type = 'CONTACT'
                        AND ep."values" IS NOT NULL)
      AND NOT EXISTS (SELECT 1 FROM comms_messages m WHERE m.crm_contact_message_parent_id = p.id)
      AND NOT EXISTS (SELECT 1 FROM crm_contact_aliases a WHERE a.contact_id = p.id)
      AND NOT EXISTS (SELECT 1 FROM crm_contact_phones ph WHERE ph.contact_id = p.id)
      AND NOT EXISTS (SELECT 1 FROM favorite f
                      WHERE f.entity_type = 'crm_contact' AND f.entity_id = p.id::text)
      AND NOT EXISTS (SELECT 1 FROM reminder r
                      WHERE r.entity_type = 'crm_contact' AND r.entity_id = p.id)
      AND NOT EXISTS (SELECT 1 FROM crm_email_rule_contacts rc
                      JOIN crm_email_rule_revisions rr ON rr.team_id = rc.team_id
                       AND rr.user_id = rc.user_id AND rr.revision = rc.revision
                      JOIN crm_email_consent ec ON ec.team_id = rr.team_id
                       AND ec.link_id = rr.link_id AND ec.user_id = rr.user_id
                       AND ec.active_rule_revision = rr.revision
                      WHERE rc.contact_id = p.id AND rc.team_id = $1)
      -- Items whose Contacts property names the person.
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.property_definition_id = '00000001-0000-0000-0000-000000000013'
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_id', p.id::text)))
      -- Other properties referencing the person.
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_type <> 'DATABASE_ROW'
                        AND ep.property_definition_id <> '00000001-0000-0000-0000-00000000000c'
                        AND ep.property_definition_id <> '00000001-0000-0000-0000-000000000013'
                        AND (ep."values"->'value' @> '[{"entity_type": "COMPANY"}]'
                             OR ep."values"->'value' @> '[{"entity_type": "CONTACT"}]')
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_type', 'CONTACT', 'entity_id', p.id::text)))
      -- Pipeline and other database cells, trashed pipelines included.
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_type = 'DATABASE_ROW'
                        AND ep."values"->>'type' = 'EntityReference'
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_id', p.id::text)))
),
candidates AS MATERIALIZED (
    SELECT DISTINCT company_id AS id FROM people WHERE company_id IS NOT NULL
),
listed AS MATERIALIZED (
    -- Companies in the team's CRM lists, read from the members' lists
    -- (saved_view_crm_list_owner_idx, whose predicate this repeats).
    SELECT DISTINCT e.id
    FROM (SELECT config FROM saved_view
          WHERE user_id = ANY(ARRAY(SELECT user_id FROM team_user WHERE team_id = $1))
            AND config->>'kind' = 'crm-list' OFFSET 0) v
    CROSS JOIN LATERAL jsonb_array_elements_text(
        CASE WHEN jsonb_typeof(v.config->'companyIds') = 'array'
             THEN v.config->'companyIds' ELSE '[]'::jsonb END) AS e(id)
    WHERE v.config->>'teamId' = $1::text
),
-- Every company check is an AND NOT EXISTS, so each becomes an anti-join on
-- its index. Written as an OR of EXISTS, the Companies property check ran as
-- a filter subplan on the btree over property_definition_id and read every
-- Companies property row once per company.
untouched AS MATERIALIZED (
    SELECT c.id, c.hidden
    FROM candidates cc
    JOIN crm_companies c ON c.id = cc.id
    WHERE NOT c.manually_created
      AND c.visibility = 'team'
      AND c.custom_name IS NULL
      AND c.custom_logo_file_id IS NULL
      AND ((NOT c.hidden AND c.email_sync) OR (c.hidden AND $3::boolean))
      AND NOT EXISTS (SELECT 1 FROM listed l WHERE l.id = c.id::text)
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_id = c.id::text AND ep.entity_type = 'COMPANY'
                        AND ep."values" IS NOT NULL)
      AND NOT EXISTS (SELECT 1 FROM comms_messages m WHERE m.crm_company_message_parent_id = c.id)
      AND NOT EXISTS (SELECT 1 FROM crm_company_aliases a WHERE a.company_id = c.id)
      AND NOT EXISTS (SELECT 1 FROM favorite f
                      WHERE f.entity_type = 'crm_company' AND f.entity_id = c.id::text)
      AND NOT EXISTS (SELECT 1 FROM reminder r
                      WHERE r.entity_type = 'crm_company' AND r.entity_id = c.id)
      AND NOT EXISTS (SELECT 1 FROM crm_email_rule_companies rc
                      JOIN crm_email_rule_revisions rr ON rr.team_id = rc.team_id
                       AND rr.user_id = rc.user_id AND rr.revision = rc.revision
                      JOIN crm_email_consent ec ON ec.team_id = rr.team_id
                       AND ec.link_id = rr.link_id AND ec.user_id = rr.user_id
                       AND ec.active_rule_revision = rr.revision
                      WHERE rc.company_id = c.id AND rc.team_id = $1)
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.property_definition_id = '00000001-0000-0000-0000-00000000000c'
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_id', c.id::text)))
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_type <> 'DATABASE_ROW'
                        AND ep.property_definition_id <> '00000001-0000-0000-0000-00000000000c'
                        AND ep.property_definition_id <> '00000001-0000-0000-0000-000000000013'
                        AND (ep."values"->'value' @> '[{"entity_type": "COMPANY"}]'
                             OR ep."values"->'value' @> '[{"entity_type": "CONTACT"}]')
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_type', 'COMPANY', 'entity_id', c.id::text)))
      AND NOT EXISTS (SELECT 1 FROM entity_properties ep
                      WHERE ep.entity_type = 'DATABASE_ROW'
                        AND ep."values"->>'type' = 'EntityReference'
                        AND ep."values"->'value' @> jsonb_build_array(jsonb_build_object('entity_id', c.id::text)))
),
companies AS MATERIALIZED (
    SELECT u.id, u.hidden
    FROM untouched u
    WHERE NOT EXISTS (SELECT 1 FROM crm_contacts o
                      WHERE o.company_id = u.id AND o.id NOT IN (SELECT id FROM people))
)
SELECT 'company' AS "record_type!", id AS "id!", hidden AS "archived!" FROM companies
UNION ALL
SELECT 'contact', p.id, FALSE
FROM people p
WHERE p.company_id IS NULL OR p.company_id IN (SELECT id FROM untouched)
