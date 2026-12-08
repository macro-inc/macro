SET LOCAL lock_timeout = '5s';

-- One row per company whose own Stage, Owner and Revenue the copy into
-- pipelines (20261203180632_copy_company_deal_fields.sql) dealt with: `copied` when it wrote the entry
-- `row_id` of `pipeline_id`, otherwise an entry that already held the same
-- values. `source_values` are the company's values it read, by property
-- definition id: the release that deletes company values deletes one only
-- while it still equals its value here, and a Stage only while its option's
-- label is still `stage_label`, the label the copy resolved (NULL without a
-- Stage): renaming a stage keeps its option id. A company with a row is never copied
-- again, so a rerun leaves entries the team has since edited, moved or deleted
-- as they are. Kept until the company values themselves are deleted. No
-- foreign key to the pipeline or its row: neither may gain an ON DELETE action.
CREATE TABLE crm_company_deal_copies (
    company_id UUID PRIMARY KEY REFERENCES crm_companies(id) ON DELETE CASCADE,
    pipeline_id UUID NOT NULL,
    row_id UUID NOT NULL,
    copied BOOLEAN NOT NULL,
    source_values JSONB NOT NULL,
    stage_label TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
