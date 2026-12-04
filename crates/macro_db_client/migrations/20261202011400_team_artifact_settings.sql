-- A team's policy for artifacts. Public links are off until a team admin
-- turns them on; a team without a row has every default. The artifact domain
-- enforces it: a public link is refused, and stops serving, while it is off.
-- The foreign key briefly locks team against writes; keep this file short.
SET LOCAL lock_timeout = '3s';

CREATE TABLE team_artifact_settings (
    team_id uuid PRIMARY KEY REFERENCES team (id) ON DELETE CASCADE,
    public_links_enabled boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);
