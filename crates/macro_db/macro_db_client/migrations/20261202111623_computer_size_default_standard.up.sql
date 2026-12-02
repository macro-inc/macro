-- Every computer is the one standard size now: new rows stop naming a size
-- and get the default. Changing a column default rewrites nothing. The
-- column and its type are dropped once no deployed code reads them.
SET LOCAL lock_timeout = '5s';
ALTER TABLE computer_reservation ALTER COLUMN size SET DEFAULT 'standard';
ALTER TABLE hosted_runtime ALTER COLUMN size SET DEFAULT 'standard';
