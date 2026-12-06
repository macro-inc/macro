-- Teammate runtime release channels: which runtime release each group of
-- agent teammates' computers should run, and how the operator rolls it out.
-- Each environment writes its own rows with the release-channel CLI; none
-- are seeded, so with no rows nothing rolls. Versions are SemVer without
-- build metadata, of the channel's major.
CREATE TABLE release_channel (
    channel TEXT PRIMARY KEY CHECK (channel ~ '^[a-z0-9][a-z0-9-]{0,62}$'),
    major SMALLINT NOT NULL CHECK (major >= 0),
    runtime_version TEXT CHECK (
        runtime_version ~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(\.(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*)?$'
        AND split_part(runtime_version, '.', 1) = major::text
    ),
    candidate_runtime_version TEXT CHECK (
        candidate_runtime_version ~ '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*)(\.(0|[1-9][0-9]*|[0-9]*[a-zA-Z-][0-9a-zA-Z-]*))*)?$'
        AND split_part(candidate_runtime_version, '.', 1) = major::text
    ),
    follow_newest BOOLEAN NOT NULL DEFAULT false,
    -- Cumulative percents of the channel's computers per batch. Strictly
    -- increasing is checked by the domain; a CHECK cannot compare elements.
    batch_percents SMALLINT[] NOT NULL DEFAULT '{100}' CHECK (
        cardinality(batch_percents) >= 1
        AND array_ndims(batch_percents) = 1
        AND array_position(batch_percents, NULL) IS NULL
        AND 1 <= ALL (batch_percents)
        AND 100 >= ALL (batch_percents)
        AND batch_percents[array_upper(batch_percents, 1)] = 100
    ),
    pause_on_rollback BOOLEAN NOT NULL DEFAULT true,
    max_unavailable_ms INTEGER CHECK (max_unavailable_ms > 0),
    is_default BOOLEAN NOT NULL DEFAULT false,
    paused_at TIMESTAMPTZ,
    pause_reason TEXT CHECK (length(pause_reason) BETWEEN 1 AND 500),
    paused_notified_at TIMESTAMPTZ,
    set_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK ((paused_at IS NULL) = (pause_reason IS NULL)),
    CHECK (paused_notified_at IS NULL OR paused_at IS NOT NULL)
);

-- Computers without a channel of their own follow the default.
CREATE UNIQUE INDEX release_channel_one_default ON release_channel (is_default) WHERE is_default;
