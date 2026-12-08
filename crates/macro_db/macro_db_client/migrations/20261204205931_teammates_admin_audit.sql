-- The teammates control plane's audit log: one row when an admin command
-- (`POST /internal/admin`) is about to run, one when it ends, sharing its
-- `command_id`. Append-only: rows are only ever inserted. Small (operator
-- commands), so no index beyond the key; never deleted by the service.
CREATE TABLE teammates_admin_audit (
    id UUID PRIMARY KEY,
    command_id UUID NOT NULL,
    phase TEXT NOT NULL CHECK (phase IN ('requested', 'finished')),
    -- `githubRun` or `operator`; never a person's name.
    actor TEXT CHECK (actor IN ('githubRun', 'operator')),
    github_run_id BIGINT,
    area TEXT,
    command TEXT,
    target TEXT,
    -- `ok` or the `AdminError` kind, on `finished` rows.
    outcome TEXT,
    at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (
        (phase = 'requested' AND actor IS NOT NULL AND area IS NOT NULL
            AND command IS NOT NULL AND outcome IS NULL)
        OR (phase = 'finished' AND outcome IS NOT NULL)
    ),
    CHECK ((actor = 'githubRun') = (github_run_id IS NOT NULL))
);
