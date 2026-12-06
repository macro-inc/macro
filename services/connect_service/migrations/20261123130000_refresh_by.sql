-- When Connect refreshes a grant even if nobody uses it: a while before its
-- refresh token ends, for a vendor whose refresh tokens last a known time and
-- are replaced on every refresh (Netlify's last seven days). Without it an
-- idle grant died with its refresh token. NULL: no known lifetime, or the
-- refresh token doesn't roll; such grants refresh only when used.
ALTER TABLE grants ADD COLUMN refresh_by timestamptz;
CREATE INDEX grants_refresh_by ON grants (refresh_by) WHERE refresh_by IS NOT NULL;
