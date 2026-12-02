-- Emergency broadcasts from Macro staff to agent teammates: a notice every
-- matching teammate must read now, a stop (no work, no model calls, no wake)
-- or a resume. `seq` orders them and is the teammate's fence: it applies a
-- broadcast only if its seq is newer than the last one it applied.
CREATE TABLE teammate_broadcast (
    id UUID PRIMARY KEY,
    seq BIGINT GENERATED ALWAYS AS IDENTITY UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('notice', 'stop', 'resume')),
    text TEXT NOT NULL CHECK (length(text) <= 4000),
    -- Targets. NULL means every value; an empty list is refused, since it
    -- would match nobody.
    team_ids UUID[] CHECK (cardinality(team_ids) > 0),
    channels TEXT[] CHECK (cardinality(channels) > 0),
    runtime_versions TEXT[] CHECK (cardinality(runtime_versions) > 0),
    -- The staff member who sent it. Not a foreign key: the audit outlives
    -- the accounts that wrote it.
    sent_by TEXT NOT NULL,
    -- SHA-256 of the kind, text and targets as sent, for the audit.
    content_sha256 BYTEA NOT NULL CHECK (octet_length(content_sha256) = 32),
    -- The span that sent it, so each teammate's handling joins its trace.
    traceparent TEXT,
    sent_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (kind <> 'notice' OR length(btrim(text)) > 0)
);

-- The standing stop or resume of a teammate is the newest that matches it.
CREATE INDEX teammate_broadcast_standing_idx ON teammate_broadcast (seq DESC)
    WHERE kind IN ('stop', 'resume');

-- One row per teammate a broadcast reached: written for every matching
-- teammate when it is sent, and for a teammate a standing stop or resume
-- matched later, when it next pulls. `delivered_at` is the first pull that
-- returned it; `acked_at` is when the teammate said it handled it.
CREATE TABLE teammate_broadcast_delivery (
    broadcast_id UUID NOT NULL REFERENCES teammate_broadcast (id),
    -- Not a foreign key, as `sent_by`.
    agent_user_id TEXT NOT NULL,
    seq BIGINT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    delivered_at TIMESTAMPTZ,
    acked_at TIMESTAMPTZ,
    PRIMARY KEY (broadcast_id, agent_user_id),
    CHECK (acked_at IS NULL OR delivered_at IS NOT NULL)
);

-- A teammate's pull: its unacknowledged deliveries in order.
CREATE INDEX teammate_broadcast_delivery_pending_idx
    ON teammate_broadcast_delivery (agent_user_id, seq)
    WHERE acked_at IS NULL;

-- Which teammates each broadcast matches now: every agent's computer that is
-- not being destroyed, by team, release channel (none: the default channel)
-- and runtime version (none: its image's baked runtime, which no version
-- filter matches).
CREATE VIEW teammate_broadcast_target AS
SELECT b.id AS broadcast_id, r.agent_user_id
FROM teammate_broadcast b
JOIN hosted_runtime r
    ON r.agent_user_id IS NOT NULL
    AND (r.state -> 'phase' ->> 'phase') IS DISTINCT FROM 'destroying'
    AND (b.team_ids IS NULL OR r.team_id = ANY (b.team_ids))
    AND (
        b.channels IS NULL
        OR COALESCE(
            r.runtime_channel,
            (SELECT channel FROM release_channel WHERE is_default)
        ) = ANY (b.channels)
    )
    AND (b.runtime_versions IS NULL OR r.runtime_version = ANY (b.runtime_versions));

-- Each teammate's standing stop or resume: the newest one that matches it
-- now. A stop is a standing rule, so a teammate created or woken while it
-- stands is stopped too, until a newer resume matches it.
CREATE VIEW teammate_broadcast_standing AS
SELECT DISTINCT ON (t.agent_user_id)
    t.agent_user_id, b.id AS broadcast_id, b.seq, b.kind
FROM teammate_broadcast_target t
JOIN teammate_broadcast b ON b.id = t.broadcast_id
WHERE b.kind IN ('stop', 'resume')
ORDER BY t.agent_user_id, b.seq DESC;
