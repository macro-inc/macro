-- A creation identity keeps its original plan even when a retry races admission.
SET LOCAL lock_timeout = '5s';
CREATE TABLE project_template_application (
    creation_id uuid PRIMARY KEY,
    user_id text NOT NULL REFERENCES "User"(id) ON DELETE CASCADE,
    snapshot jsonb NOT NULL CHECK (jsonb_typeof(snapshot) = 'object'
        AND jsonb_typeof(snapshot->'tasks') = 'array'
        AND jsonb_array_length(snapshot->'tasks') <= 100),
    project_created boolean NOT NULL DEFAULT false,
    completed_tasks uuid[] NOT NULL DEFAULT '{}'::uuid[] CHECK (cardinality(completed_tasks) <= 100)
);
CREATE INDEX project_template_application_user_idx ON project_template_application (user_id);
