-- The icon and colour a generation session picks for a suggestion, as an EntityAppearance
-- (`{icon?: {kind: 'macro', name}, color?}`). Null when it picked none: the app shows the
-- suggestion's kind. Nullable with no default, so adding it rewrites nothing.
SET LOCAL lock_timeout = '5s';
ALTER TABLE suggestion ADD COLUMN appearance JSONB;
