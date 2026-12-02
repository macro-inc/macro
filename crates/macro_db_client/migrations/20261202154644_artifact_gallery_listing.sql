-- artifacts is new in this release and small: the constant default adds the
-- column without a rewrite, and the partial index builds over listed rows only.
SET LOCAL lock_timeout = '3s';

-- Listing an artifact in its team's gallery shares it with the owner's team
-- at View when the team had no share of it. This records that the listing
-- made that share, so unlisting removes it and never a share the owner set.
ALTER TABLE artifacts ADD COLUMN gallery_team_share boolean NOT NULL DEFAULT false;
ALTER TABLE artifacts
    ADD CONSTRAINT artifacts_gallery_team_share_listed CHECK (gallery OR NOT gallery_team_share);

-- The gallery lists a team's listed artifacts.
CREATE INDEX artifacts_gallery_idx ON artifacts (document_id) WHERE gallery;
