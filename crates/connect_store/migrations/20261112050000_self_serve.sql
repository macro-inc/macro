-- A customer that signed itself up. It brings its own OAuth client for any app
-- that would otherwise go through one of Connect's own apps, until Connect's
-- operator clears the flag.
ALTER TABLE customers ADD COLUMN self_serve boolean NOT NULL DEFAULT false;
