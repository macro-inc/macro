-- A routine suggestion drawn from what its person did to a month of their
-- mail keeps that month's replay: how often it would have acted, how often
-- that was what they did, and the newest examples. Null on every other
-- suggestion. Adding a nullable column without a default is a catalog-only
-- change.
SET LOCAL lock_timeout = '5s';

ALTER TABLE routine_suggestion ADD COLUMN evidence jsonb;
