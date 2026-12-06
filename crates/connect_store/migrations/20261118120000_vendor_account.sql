-- The vendor user behind a connection's grant, as a SHA-256 hex digest of the
-- vendor's own user id: Google's OpenID `sub`, Slack's `team:user`. Only ever
-- compared for equality, so a disconnect can tell whether another live
-- connection holds the same vendor grant before revoking it. NULL: unknown.
ALTER TABLE connections ADD COLUMN vendor_account text;

UPDATE connections c
SET vendor_account = encode(sha256(convert_to(b.team_id || ':' || b.slack_user_id, 'UTF8')), 'hex')
FROM slack_bots b
WHERE b.connection_id = c.id;
