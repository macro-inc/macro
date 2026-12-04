-- artifacts is new in this release and small: the added columns take no
-- rewrite, and the partial index builds over listed rows only.
SET LOCAL lock_timeout = '3s';

-- An artifact listed in its team's gallery. `gallery_team_id` is the owner's
-- team when it was listed, which the gallery reads by; reads still check the
-- owner is on that team. Listing shares the artifact with that team at View
-- when the team had no share of it, and `gallery_team_share` records that the
-- listing made that share, so unlisting removes it and never a share the
-- owner set.
ALTER TABLE artifacts ADD COLUMN gallery_team_id uuid;
ALTER TABLE artifacts ADD COLUMN gallery_team_share boolean NOT NULL DEFAULT false;
ALTER TABLE artifacts
    ADD CONSTRAINT artifacts_gallery_listing CHECK (
        (gallery AND gallery_team_id IS NOT NULL)
        OR (NOT gallery AND gallery_team_id IS NULL AND NOT gallery_team_share)
    );

-- A team's gallery.
CREATE INDEX artifacts_gallery_team_idx ON artifacts (gallery_team_id) WHERE gallery;
